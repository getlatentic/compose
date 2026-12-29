//! Putting one change of a run into the real folder.

use super::ReviewSessionStore;
use crate::db::MetadataStore;
use crate::files::find::{find_file, find_live, place_for_new, FoundFile};
use crate::files::respell::{respellings, Renamed};
use crate::workspace::WorkspaceRegistry;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedChange {
    pub workspace_id: String,
    pub relative_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum Accepted {
    /// With the notes and folders it renamed on the way, in order.
    Applied { renamed: Vec<Renamed> },
    /// Nothing was done: the file is not the one the change was shown to replace.
    /// Accepting again replaces it as it is now.
    ChangedSince,
}

/// What it takes to change the real folders.
pub struct RealFolders<'a> {
    pub registry: &'a WorkspaceRegistry,
    pub metadata: &'a MetadataStore,
    /// Renames a note or folder in the workspace of that id, for all who have it open.
    pub rename: &'a dyn Fn(&str, &Renamed) -> Result<(), String>,
}

/// Writes the run's version of a file, recording history, or moves one the run
/// deleted to the trash. The file is the one the path leads to, however its name
/// is spelled now, and is respelled only where the run did that.
pub fn apply_review_change(
    store: &ReviewSessionStore,
    real: &RealFolders<'_>,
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
    let (made, before) = (find(&folder.copy)?, find(&folder.start)?);
    let there = find_live(&folder.real_root, relative_path, before.as_ref()).map_err(|error| error.to_string())?;
    let shown = store.shown(run_id, workspace_id, relative_path)?.unwrap_or_else(|| before.clone());
    if is_another(shown.as_ref(), made.as_ref(), there.as_ref()) {
        store.show(run_id, workspace_id, relative_path, there)?;
        return Ok(Accepted::ChangedSince);
    }
    let is_respelled = before.is_some_and(|file| &file.path != relative_path);
    let at = there.as_ref().map_or_else(|| place_for_new(&folder.real_root, relative_path), |file| file.path.clone());
    if made.is_none() {
        if there.is_some() {
            crate::files::soft_delete(real.registry, real.metadata, workspace_id, &at).map_err(|error| error.to_string())?;
        }
        return Ok(Accepted::Applied { renamed: Vec::new() });
    }
    // Read first: nothing is renamed for a text that cannot be had.
    let bytes = std::fs::read(folder.copy.join(relative_path)).map_err(|error| error.to_string())?;
    let renamed = if is_respelled { respellings(&at, relative_path) } else { Vec::new() };
    for rename in &renamed {
        (real.rename)(workspace_id, rename)?;
    }
    write(real, workspace_id, if is_respelled { relative_path } else { &at }, bytes)?;
    Ok(Accepted::Applied { renamed })
}

/// Whether the file `there` is not the one `shown`, nor what the run `made`.
fn is_another(shown: Option<&FoundFile>, made: Option<&FoundFile>, there: Option<&FoundFile>) -> bool {
    match there {
        Some(there) => ![shown, made].into_iter().flatten().any(|file| file.hash == there.hash),
        // One to delete that is gone is as it should be.
        None => shown.is_some() && made.is_some(),
    }
}

fn write(real: &RealFolders<'_>, workspace_id: &str, path: &str, bytes: Vec<u8>) -> Result<(), String> {
    let RealFolders { registry, metadata, .. } = real;
    match String::from_utf8(bytes) {
        Ok(text) => {
            // What it replaces may be of another program, and in no history yet.
            crate::files::snapshot_before_delete(registry, metadata, workspace_id, path).map_err(|error| error.to_string())?;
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
