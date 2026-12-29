//! Putting one change of a run into the real folder.

use super::ReviewSessionStore;
use crate::db::MetadataStore;
use crate::files::find::{find_file, FoundFile};
use crate::files::respell::respell;
use crate::workspace::WorkspaceRegistry;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedChange {
    pub workspace_id: String,
    pub relative_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Accepted {
    Applied,
    /// Nothing was done: the file is not the one the change was shown to replace.
    /// Accepting again replaces it as it is now.
    ChangedSince,
}

/// Writes the run's version of a file, recording history, or moves one the run
/// deleted to the trash.
pub fn apply_review_change(
    store: &ReviewSessionStore,
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    run_id: &str,
    AcceptedChange { workspace_id, relative_path }: &AcceptedChange,
) -> Result<Accepted, String> {
    if !is_safe_relative(relative_path) {
        return Err("invalid file path".to_owned());
    }
    let folder = store
        .folders(run_id)?
        .into_iter()
        .find(|folder| &folder.workspace_id == workspace_id)
        .ok_or_else(|| "the run was not over that folder".to_owned())?;
    let find = |root| find_file(root, relative_path).map_err(|error| error.to_string());
    let made = find(&folder.copy)?.filter(|file| &file.path == relative_path);
    let there = find(&folder.real_root)?;
    let is_there = there.as_ref().is_some_and(|file| &file.path == relative_path);
    if made.is_none() && !is_there {
        return Ok(Accepted::Applied);
    }
    let shown = match store.shown(run_id, workspace_id, relative_path)? {
        Some(shown) => shown,
        None => find(&folder.start)?,
    };
    if is_another(relative_path, shown.as_ref(), made.as_ref(), there.as_ref()) {
        store.show(run_id, workspace_id, relative_path, there)?;
        return Ok(Accepted::ChangedSince);
    }
    let Some(_) = made else {
        crate::files::soft_delete(registry, metadata, workspace_id, relative_path).map_err(|error| error.to_string())?;
        return Ok(Accepted::Applied);
    };
    if let Some(there) = there.filter(|_| !is_there) {
        respell(registry, metadata, workspace_id, &there.path, relative_path).map_err(|error| error.to_string())?;
    }
    let bytes = std::fs::read(folder.copy.join(relative_path)).map_err(|error| error.to_string())?;
    write(registry, metadata, workspace_id, relative_path, bytes)?;
    Ok(Accepted::Applied)
}

/// Whether the file `there` is not the one `shown`, nor what the run `made`.
fn is_another(path: &str, shown: Option<&FoundFile>, made: Option<&FoundFile>, there: Option<&FoundFile>) -> bool {
    match there {
        Some(there) => ![shown, made].into_iter().flatten().any(|file| file.hash == there.hash),
        // One shown under another spelling is a change of its own, and may have
        // been accepted before this one.
        None => shown.is_some_and(|file| file.path == path),
    }
}

fn write(registry: &WorkspaceRegistry, metadata: &MetadataStore, workspace_id: &str, path: &str, bytes: Vec<u8>) -> Result<(), String> {
    match String::from_utf8(bytes) {
        Ok(text) => {
            crate::files::write_and_record(registry, metadata, workspace_id, path, &text).map_err(|error| error.to_string())?;
        }
        // The history holds text only.
        Err(error) => {
            let destination = registry.resolve_workspace_path(workspace_id, path).map_err(|error| error.to_string())?;
            crate::files::write_file_atomic(&destination, error.into_bytes()).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

/// Reject path traversal / absolute / empty segments before joining a
/// caller-supplied relative path onto the clone root.
fn is_safe_relative(path: &str) -> bool {
    !path.starts_with('/')
        && !path.is_empty()
        && path.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}
