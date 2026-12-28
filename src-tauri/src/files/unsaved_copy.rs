//! A text that would otherwise be lost, kept in a new file beside its note:
//! what the user typed and Compose could not save before closing, in `Plan
//! (unsaved changes).md`, then `Plan (unsaved changes) 2.md`; and a file they
//! chose to replace that the history cannot hold, in `Plan (replaced).md`.

use std::io::Read;
use std::path::{Path, PathBuf};

use tauri::State;

use super::clone::already_exists_or;
use super::duplicate::{split_extension, within_name_limit};
use super::new_note::MAX_NAME_ATTEMPTS;
use super::FileError;
use crate::external::{require_registered, ExternalFilesRegistry};
use crate::workspace::WorkspaceRegistry;

const UNSAVED: &str = "unsaved changes";
const REPLACED: &str = "replaced";

fn copy_name(name: &str, label: &str, attempt: usize) -> String {
    let (stem, extension) = split_extension(name);
    let number = if attempt <= 1 { String::new() } else { format!(" {attempt}") };
    let end = format!(" ({label}){number}{extension}");
    within_name_limit(stem, &end).to_owned() + &end
}

/// Writes `content` to a new file beside `note`, open to the same people. No
/// file already there is touched. The note, and its folder, may be gone.
fn keep_beside(note: &Path, label: &str, mut content: impl Read) -> Result<PathBuf, FileError> {
    let name = note
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| FileError::from(format!("{} has no file name", note.display())))?;
    if let Some(folder) = note.parent() {
        std::fs::create_dir_all(folder)?;
    }
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let copy = note.with_file_name(copy_name(name, label, attempt));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(mut file) => {
                if let Ok(metadata) = note.metadata() {
                    file.set_permissions(metadata.permissions())?;
                }
                std::io::copy(&mut content, &mut file)?;
                file.sync_all()?;
                return Ok(copy);
            }
            Err(error) => match already_exists_or(error, &copy) {
                FileError::AlreadyExists { .. } => continue,
                error => return Err(error),
            },
        }
    }
    Err(FileError::from(format!("no free name beside {}", note.display())))
}

/// Keeps the file at `note` as it is, for a write about to replace it.
pub(super) fn keep_replaced(note: &Path) -> Result<PathBuf, FileError> {
    keep_beside(note, REPLACED, std::fs::File::open(note)?)
}

/// The same for a file no history has, unless `content` is what it holds.
pub(crate) fn keep_replaced_external(file: &Path, content: &str) -> Result<(), FileError> {
    let Ok(metadata) = file.metadata() else { return Ok(()) };
    if metadata.len() == content.len() as u64 && std::fs::read(file)? == content.as_bytes() {
        return Ok(());
    }
    keep_replaced(file).map(drop)
}

#[tauri::command(async)]
pub fn workspace_keep_unsaved(
    workspace_id: String,
    relative_path: String,
    content: String,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<(), FileError> {
    let note = registry.resolve_workspace_path(&workspace_id, &relative_path)?;
    keep_beside(&note, UNSAVED, content.as_bytes()).map(drop)
}

#[tauri::command(async)]
pub fn external_keep_unsaved(
    path: String,
    content: String,
    registry: State<'_, ExternalFilesRegistry>,
) -> Result<(), FileError> {
    require_registered(&registry, &path)?;
    keep_beside(Path::new(&path), UNSAVED, content.as_bytes()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_text_beside_the_note_and_leaves_the_note_alone() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.v2.md");
        std::fs::write(&note, "theirs").expect("note");

        let first = keep_beside(&note, UNSAVED, "mine".as_bytes()).expect("first");
        let second = keep_beside(&note, UNSAVED, "mine again".as_bytes()).expect("second");

        assert_eq!(first.file_name().unwrap(), "Plan.v2 (unsaved changes).md");
        assert_eq!(second.file_name().unwrap(), "Plan.v2 (unsaved changes) 2.md");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "mine again");
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "theirs");
    }

    #[test]
    fn keeps_the_text_of_a_note_deleted_with_its_folder() {
        let dir = tempfile::tempdir().expect("dir");
        let copy = keep_beside(&dir.path().join("Trips/Plan.md"), UNSAVED, "mine".as_bytes()).expect("copy");
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "mine");
    }

    #[test]
    fn keeps_a_replaced_file_byte_for_byte() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.md");
        std::fs::write(&note, b"caf\xe9").expect("note");
        let copy = keep_replaced(&note).expect("copy");
        assert_eq!(copy.file_name().unwrap(), "Plan (replaced).md");
        assert_eq!(std::fs::read(copy).unwrap(), b"caf\xe9");
    }

    #[test]
    fn keeps_a_replaced_external_file_only_when_it_differs() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("Plan.md");
        keep_replaced_external(&file, "mine").expect("no file yet");
        std::fs::write(&file, "mine").expect("same");
        keep_replaced_external(&file, "mine").expect("same");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        std::fs::write(&file, "them").expect("theirs");
        keep_replaced_external(&file, "mine").expect("kept");
        assert_eq!(std::fs::read_to_string(dir.path().join("Plan (replaced).md")).unwrap(), "them");
    }

    #[test]
    fn a_note_with_the_longest_name_is_saved_and_has_a_copy() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("é".repeat(126) + ".md");
        crate::files::write_file_atomic(&note, "theirs").expect("saved");
        let copy = keep_beside(&note, UNSAVED, "mine".as_bytes()).expect("copy");
        assert!(copy.to_string_lossy().ends_with("é (unsaved changes).md"));
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "theirs");
    }

    #[cfg(unix)]
    #[test]
    fn a_private_note_has_a_private_copy() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Diary.md");
        std::fs::write(&note, "theirs").expect("note");
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).expect("mode");

        let copy = keep_beside(&note, UNSAVED, "mine".as_bytes()).expect("copy");

        assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
}
