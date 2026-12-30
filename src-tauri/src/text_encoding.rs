//! Opening a file that is text but not UTF-8: showing it converted, and
//! saving it as UTF-8 when the writer asks. Nothing else writes to the file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::MetadataStore;
use crate::external::{require_registered, ExternalFilesRegistry};
use crate::files::other_encodings::{self, Decoded};
use crate::files::{ensure_vault_metadata, mtime_ms, too_large_to_hold, write_at, FileError, WorkspaceWriteResult};
use crate::live_notes::LiveNotes;
use crate::workspace::WorkspaceRegistry;

/// A file by the container that lists it.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TextFile {
    Workspace { workspace_id: String, relative_path: String },
    External { path: String },
}

impl TextFile {
    pub(crate) fn resolve(&self, workspaces: &WorkspaceRegistry, external: &ExternalFilesRegistry) -> Result<PathBuf, FileError> {
        match self {
            Self::Workspace { workspace_id, relative_path } => Ok(workspaces.resolve_workspace_path(workspace_id, relative_path)?),
            Self::External { path } => {
                require_registered(external, path)?;
                Ok(PathBuf::from(path))
            }
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedText {
    pub content: String,
    pub encoding: &'static str,
    /// Some characters could not be read and are `�`.
    pub damaged: bool,
    pub last_modified_ms: i64,
}

/// The file's text, read as `encoding`, or as the likeliest one.
#[tauri::command(async)]
pub fn text_read_other_encoding(
    file: TextFile,
    encoding: Option<String>,
    workspaces: State<'_, WorkspaceRegistry>,
    external: State<'_, ExternalFilesRegistry>,
) -> Result<ConvertedText, FileError> {
    read_converted(&file.resolve(&workspaces, &external)?, encoding.as_deref())
}

/// Save the file as UTF-8, its bytes read as `encoding`. Refused when the file
/// has changed since `expected_last_modified_ms`.
#[tauri::command(async)]
pub fn text_convert_to_utf8(
    file: TextFile,
    encoding: String,
    expected_last_modified_ms: i64,
    workspaces: State<'_, WorkspaceRegistry>,
    external: State<'_, ExternalFilesRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<WorkspaceWriteResult, FileError> {
    let absolute = file.resolve(&workspaces, &external)?;
    let (content, written) = live.changing(&absolute, || convert(&absolute, &encoding, expected_last_modified_ms))?;
    if let TextFile::Workspace { workspace_id, relative_path } = &file {
        ensure_vault_metadata(&metadata, workspace_id, &workspaces.workspace_root(workspace_id)?)?;
        metadata.record_document_written(workspace_id, relative_path, &content, written.last_modified_ms, content.len() as u64)?;
    }
    Ok(written)
}

fn read_converted(absolute: &Path, encoding: Option<&str>) -> Result<ConvertedText, FileError> {
    if let Some(size_bytes) = too_large_to_hold(absolute) {
        return Err(FileError::TooLarge { size_bytes });
    }
    // The time is taken first: a change during the read then counts as one after it.
    let last_modified_ms = mtime_ms(&std::fs::metadata(absolute)?)?;
    let bytes = std::fs::read(absolute)?;
    let decoded = match encoding {
        Some(name) => other_encodings::decode_as(name, &bytes),
        None => other_encodings::decode(&bytes),
    };
    let Decoded { text, encoding, damaged } = decoded.ok_or(FileError::NotUtf8)?;
    Ok(ConvertedText { content: text, encoding, damaged, last_modified_ms })
}

fn convert(absolute: &Path, encoding: &str, expected_last_modified_ms: i64) -> Result<(String, WorkspaceWriteResult), FileError> {
    // Before decoding: a changed file may not be text in the encoding shown.
    let latest_last_modified_ms = mtime_ms(&std::fs::metadata(absolute)?)?;
    if latest_last_modified_ms != expected_last_modified_ms {
        return Err(FileError::Conflict { latest_last_modified_ms });
    }
    let read = read_converted(absolute, Some(encoding))?;
    let written = write_at(absolute, &read.content, Some(expected_last_modified_ms))?;
    Ok((read.content, written))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATIN1: &[u8] = b"Le caf\xe9 pr\xe9f\xe9r\xe9";

    fn file(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.md");
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn reading_shows_the_text_and_leaves_the_file_alone() {
        let (_dir, path) = file(LATIN1);
        let read = read_converted(&path, None).unwrap();
        assert_eq!((read.content.as_str(), read.encoding, read.damaged), ("Le café préféré", "windows-1252", false));
        assert_eq!(read_converted(&path, Some("windows-1251")).unwrap().content, "Le cafй prйfйrй");
        assert_eq!(std::fs::read(&path).unwrap(), LATIN1);
    }

    #[test]
    fn converting_saves_what_was_shown() {
        let (_dir, path) = file(LATIN1);
        let shown = read_converted(&path, None).unwrap();
        let (content, _) = convert(&path, shown.encoding, shown.last_modified_ms).unwrap();
        assert_eq!(content, shown.content);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), shown.content);
    }

    #[test]
    fn a_file_changed_since_it_was_shown_is_not_converted() {
        let (_dir, path) = file(LATIN1);
        let shown = read_converted(&path, None).unwrap();
        for off_by in [-1000, 1000] {
            let refused = convert(&path, shown.encoding, shown.last_modified_ms + off_by);
            assert!(matches!(refused, Err(FileError::Conflict { .. })), "{refused:?}");
        }
        assert_eq!(std::fs::read(&path).unwrap(), LATIN1);
        std::fs::write(&path, b"\xff\xfea\0").unwrap();
        let refused = convert(&path, shown.encoding, shown.last_modified_ms - 1);
        assert!(matches!(refused, Err(FileError::Conflict { .. })), "{refused:?}");
    }

    #[test]
    fn a_file_that_is_not_text_is_refused_whatever_the_encoding() {
        let (_dir, path) = file(b"\x89PNG\0\0");
        assert_eq!(read_converted(&path, None), Err(FileError::NotUtf8));
        assert_eq!(read_converted(&path, Some("windows-1252")), Err(FileError::NotUtf8));
        assert_eq!(read_converted(&path, Some("no-such-encoding")), Err(FileError::NotUtf8));
    }

    #[test]
    fn the_front_end_names_a_file_by_its_container() {
        let workspace: TextFile = serde_json::from_str(r#"{"kind":"workspace","workspaceId":"w","relativePath":"a.md"}"#).unwrap();
        assert!(matches!(workspace, TextFile::Workspace { .. }));
        let shown = ConvertedText { content: "x".into(), encoding: "Big5", damaged: true, last_modified_ms: 3 };
        assert_eq!(serde_json::to_string(&shown).unwrap(), r#"{"content":"x","encoding":"Big5","damaged":true,"lastModifiedMs":3}"#);
    }
}
