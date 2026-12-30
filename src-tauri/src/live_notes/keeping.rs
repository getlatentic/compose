//! Where the texts of a note go: the version history of each workspace it is in,
//! or a new file beside it when no history can hold them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::{AppHandle, Manager, Runtime};

use super::locked;
use crate::db::MetadataStore;
use crate::files::{ensure_vault_metadata, is_ignored_segment, mtime_ms, unsaved_copy, FileError, LARGEST_WHOLE_FILE};
use crate::workspace::WorkspaceRegistry;

/// The first path is the note's own, the others lead to it.
type Record = dyn Fn(&[PathBuf], &str) -> Result<usize, FileError> + Send + Sync;

pub(super) struct Keeping {
    /// Puts the text in the histories. Gives how many there are.
    record: Box<Record>,
    /// The other paths a note was opened by, such as a link in a workspace to a
    /// file outside it. The workspace knows the note by that one.
    names: Mutex<BTreeMap<PathBuf, BTreeSet<PathBuf>>>,
}

impl Keeping {
    pub(super) fn new<R: Runtime>(app: &AppHandle<R>) -> Self {
        let app = app.clone();
        Self { record: Box::new(move |names, text| record(&app.state(), &app.state(), names, text)), names: Mutex::default() }
    }

    #[cfg(test)]
    pub(super) fn failing() -> Self {
        Self { record: Box::new(|_, _| Err("the database is locked".to_owned().into())), names: Mutex::default() }
    }

    /// The user opened a note by this path, or gave it this one.
    pub(super) fn known_as(&self, path: &Path) {
        if let Some(note) = path.canonicalize().ok().filter(|note| note != path) {
            locked(&self.names).entry(note).or_default().insert(path.to_owned());
        }
    }

    /// `note`, then the links that still lead to it.
    fn names_of(&self, note: &Path) -> Vec<PathBuf> {
        let others = locked(&self.names).get(note).cloned().unwrap_or_default();
        let leads_here = |path: &PathBuf| path.canonicalize().is_ok_and(|real| real == note);
        std::iter::once(note.to_owned()).chain(others.into_iter().filter(leads_here)).collect()
    }

    /// `text` is in the file at `note`.
    pub(super) fn saved(&self, note: &Path, text: &str) {
        unsaved_copy::saved(note, text);
        if let Err(error) = (self.record)(&self.names_of(note), text) {
            eprintln!("live note: could not record {}: {error}", note.display());
        }
    }

    /// The file at `note` had `text`, and may have it no more.
    pub(super) fn replaced(&self, note: &Path, text: &[u8]) -> Result<(), FileError> {
        let in_histories = match std::str::from_utf8(text) {
            Ok(text) if text.len() as u64 <= LARGEST_WHOLE_FILE => (self.record)(&self.names_of(note), text).unwrap_or_else(|error| {
                eprintln!("live note: {} goes in no history: {error}", note.display());
                0
            }),
            _ => 0,
        };
        if in_histories == 0 {
            unsaved_copy::keep_replaced_text(note, text)?;
        }
        Ok(())
    }

    /// A crash left `text` beside `note`.
    pub(super) fn left(&self, note: &Path, text: &[u8]) -> Result<(), FileError> {
        match std::str::from_utf8(text) {
            // Nobody finds a text in the history of a note that is gone.
            Ok(text) if !note.exists() => unsaved_copy::keep_unsaved(note, text),
            _ => self.replaced(note, text),
        }
    }
}

fn record(registry: &WorkspaceRegistry, metadata: &MetadataStore, names: &[PathBuf], text: &str) -> Result<usize, FileError> {
    // A note that is gone still has a history.
    let modified = match std::fs::metadata(&names[0]) {
        Ok(file) => mtime_ms(&file)?,
        Err(_) => crate::db::now_ms(),
    };
    let mut histories = 0;
    for workspace in registry.list()?.workspaces {
        let root = Path::new(&workspace.path);
        let Ok(real_root) = root.canonicalize() else { continue };
        let inside = names.iter().find_map(|name| name.strip_prefix(&real_root).or_else(|_| name.strip_prefix(root)).ok());
        let Some(relative) = inside.and_then(Path::to_str) else { continue };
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
