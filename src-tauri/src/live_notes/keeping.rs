//! Where the texts of a note go: the version history of each workspace it is in,
//! or a new file beside it when no history can hold them.

use std::path::Path;

use tauri::{AppHandle, Manager, Runtime};

use crate::db::MetadataStore;
use crate::files::{ensure_vault_metadata, is_ignored_segment, mtime_ms, unsaved_copy, FileError, LARGEST_WHOLE_FILE};
use crate::workspace::WorkspaceRegistry;

type Record = dyn Fn(&Path, &str) -> Result<usize, FileError> + Send + Sync;

pub(super) struct Keeping {
    /// Puts the text in the histories. Gives how many there are.
    record: Box<Record>,
}

impl Keeping {
    pub(super) fn new<R: Runtime>(app: &AppHandle<R>) -> Self {
        let app = app.clone();
        Self { record: Box::new(move |note, text| record(&app.state(), &app.state(), note, text)) }
    }

    /// `text` is in the file at `note`.
    pub(super) fn saved(&self, note: &Path, text: &str) {
        unsaved_copy::saved(note, text);
        if let Err(error) = (self.record)(note, text) {
            eprintln!("live note: could not record {}: {error}", note.display());
        }
    }

    /// The file at `note` had `text`, and may have it no more.
    pub(super) fn replaced(&self, note: &Path, text: &[u8]) -> Result<(), FileError> {
        let in_histories = match std::str::from_utf8(text) {
            Ok(text) if text.len() as u64 <= LARGEST_WHOLE_FILE => (self.record)(note, text)?,
            _ => 0,
        };
        if in_histories == 0 {
            unsaved_copy::keep_replaced_text(note, text)?;
        }
        Ok(())
    }
}

fn record(registry: &WorkspaceRegistry, metadata: &MetadataStore, note: &Path, text: &str) -> Result<usize, FileError> {
    // A note that is gone still has a history.
    let modified = match std::fs::metadata(note) {
        Ok(file) => mtime_ms(&file)?,
        Err(_) => crate::db::now_ms(),
    };
    let mut histories = 0;
    for workspace in registry.list()?.workspaces {
        let root = Path::new(&workspace.path);
        let Ok(real_root) = root.canonicalize() else { continue };
        let Some(relative) = note.strip_prefix(&real_root).ok().and_then(Path::to_str) else { continue };
        if relative.split(std::path::MAIN_SEPARATOR).any(is_ignored_segment) || !workspace_index::is_markdown_path(relative) {
            continue;
        }
        let relative = relative.replace(std::path::MAIN_SEPARATOR, "/");
        ensure_vault_metadata(metadata, &workspace.id, root)?;
        metadata.record_document_written(&workspace.id, &relative, text, modified, text.len() as u64)?;
        histories += 1;
    }
    Ok(histories)
}
