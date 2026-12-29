//! The edit-review gate for write-capable harnesses.
//!
//! bob proposes previewable edits and never writes to disk on its own, so it
//! needs nothing here. Claude / Codex edit files directly through their own
//! tools — which, for a non-technical user, means changes land with no review
//! and no undo. This module closes that gap:
//!
//! - **Clone gate** (review mode on): before the run, snapshot a baseline and
//!   clone the workspace into a temp sandbox; the harness runs with its working
//!   directory pointed at the clone (of each folder the chat covers, see
//!   [`RunFolder`]), so the user's real files stay untouched
//!   mid-run. Afterward, [`review_diff`] reports what changed, the user
//!   approves per file, and [`apply_review_change`] writes the approved version
//!   back atomically (recording history) — deletes go to the recoverable trash.
//! - **Baseline only** (review mode off): the harness edits real files
//!   directly (today's behavior), but a baseline snapshot is recorded first so
//!   every edit stays undoable via "restore previous version".
//!
//! The frontend picks the mode per harness (capability + the user's toggle)
//! and sends it as [`EditGuard`]; the backend just acts on it. Cloning is
//! copy-on-write where the platform allows (see [`crate::files::clone`]).

mod folders;
mod overlay;
mod session;
mod snapshot;
mod strays;
#[cfg(test)]
mod tests;

pub use folders::RunFolder;
pub use overlay::{apply_sandbox_overlay, SandboxFile};
pub use session::ReviewSessionStore;
pub use snapshot::snapshot_diff;

use crate::live_notes::LiveNotes;
use crate::db::MetadataStore;
use crate::files::clone::clone_workspace;
use crate::files::diff::{diff_run, FileChange};
use crate::workspace::WorkspaceRegistry;
use serde::{Deserialize, Serialize};
use session::{ReviewSession, ReviewedFolder, SnapshotBaseline};
use snapshot::{capture_baseline_manifest, snapshot_baseline};
use std::path::PathBuf;
use tauri::State;

/// How a run's edits should be guarded. Chosen by the frontend per harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EditGuard {
    /// Harness handles its own review (bob) — do nothing.
    #[default]
    None,
    /// Direct edits, but snapshot a baseline first so they stay undoable.
    Snapshot,
    /// Run against a clone and review the diff before anything touches disk.
    Clone,
}

/// Where a run works, and where each of its folders is there.
#[derive(Debug)]
pub struct RunPlace {
    pub cwd: PathBuf,
    /// In the order of the run's folders.
    pub views: Vec<PathBuf>,
}

impl RunPlace {
    fn only(root: PathBuf) -> Self {
        Self { cwd: root.clone(), views: vec![root] }
    }
}

/// Prepare where a run works according to its [`EditGuard`]. For `Clone`, this
/// records a baseline, builds the sandbox and registers the session; for
/// `Snapshot`, it records a baseline and the run works in the folder itself; for
/// `None`, it works there untouched. `folders` comes from [`RunFolder::of_run`].
/// A run over several folders has nowhere to work but a sandbox.
pub fn prepare_edit_guard(
    guard: EditGuard,
    run_id: &str,
    folders: &[RunFolder],
    sandbox_files: &[SandboxFile],
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    store: &ReviewSessionStore,
) -> Result<RunPlace, String> {
    if guard == EditGuard::Clone {
        return prepare_sandbox(run_id, folders, sandbox_files, registry, metadata, store);
    }
    let [RunFolder { workspace_id, .. }] = folders else {
        return Err("a run over several folders works on copies of them".to_owned());
    };
    let real_root = registry.workspace_root(workspace_id)?;
    if guard == EditGuard::Snapshot {
        snapshot_baseline(&real_root, workspace_id, metadata)?;
        // Capture the pre-run content reference so the post-run diff can
        // show what the agent changed directly on disk (it leaves no
        // suggestion previews of its own — see the module doc).
        let files = capture_baseline_manifest(&real_root, workspace_id, metadata)?;
        let baseline = SnapshotBaseline { workspace_id: workspace_id.clone(), real_root: real_root.clone(), files };
        store.open_baseline(run_id, baseline)?;
    }
    Ok(RunPlace::only(real_root))
}

fn prepare_sandbox(
    run_id: &str,
    folders: &[RunFolder],
    sandbox_files: &[SandboxFile],
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    store: &ReviewSessionStore,
) -> Result<RunPlace, String> {
    let sandbox = tempfile::TempDir::new().map_err(|error| format!("could not create review sandbox: {error}"))?;
    let (cwd, starts) = (sandbox.path().join("work"), sandbox.path().join("start"));
    let mut reviewed = Vec::with_capacity(folders.len());
    for (index, folder) in folders.iter().enumerate() {
        let workspace_id = folder.workspace_id.clone();
        let real_root = registry.workspace_root(&workspace_id)?;
        // The undo point of what the run changes.
        snapshot_baseline(&real_root, &workspace_id, metadata)?;
        let (copy, start) = (folder.in_sandbox(&cwd), starts.join(index.to_string()));
        clone_workspace(&real_root, &copy).map_err(|error| error.to_string())?;
        clone_workspace(&copy, &start).map_err(|error| error.to_string())?;
        let files: Vec<SandboxFile> = sandbox_files.iter().filter(|file| file.workspace_id == workspace_id).cloned().collect();
        apply_sandbox_overlay(&copy, &files)?;
        reviewed.push(ReviewedFolder { workspace_id, real_root, copy, start });
    }
    let place = RunPlace {
        cwd: cwd.clone(),
        views: reviewed.iter().map(|folder| folder.copy.clone()).collect(),
    };
    store.open(run_id, ReviewSession { cwd, folders: reviewed, _sandbox: sandbox })?;
    Ok(place)
}

/// A file a run changed, and the folder it is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunChange {
    pub workspace_id: String,
    #[serde(flatten)]
    pub change: FileChange,
}

/// What a run changed in its copies, with `stale` set on any file somebody else
/// changed in the folder during the run.
pub fn review_diff(store: &ReviewSessionStore, run_id: &str) -> Result<Vec<RunChange>, String> {
    let (cwd, folders) = store.place(run_id)?;
    strays::take_in(&cwd, &folders)?;
    let mut all = Vec::new();
    for ReviewedFolder { workspace_id, real_root, copy, start } in &folders {
        let changes = diff_run(copy, start, real_root).map_err(|error| error.to_string())?;
        all.extend(changes.into_iter().map(|change| RunChange { workspace_id: workspace_id.clone(), change }));
    }
    Ok(all)
}

/// A change of a run that is to go into the real folder.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedChange {
    pub workspace_id: String,
    pub relative_path: String,
    /// It was shown as an edit of a file that is there. Where the file has moved
    /// or gone since, writing it would bring back a second one at the old place.
    pub is_edit: bool,
}

/// Apply one reviewed change to the real workspace: write the clone's version
/// of a created/modified file (recording history), or soft-delete a file the
/// run removed. The action is re-derived from the clone's current state, so a
/// stale request can't apply the wrong operation.
pub fn apply_review_change(
    store: &ReviewSessionStore,
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    run_id: &str,
    AcceptedChange { workspace_id, relative_path, is_edit }: &AcceptedChange,
) -> Result<(), String> {
    if !is_safe_relative(relative_path) {
        return Err("invalid file path".to_owned());
    }
    let folder = store
        .folders(run_id)?
        .into_iter()
        .find(|folder| &folder.workspace_id == workspace_id)
        .ok_or_else(|| "the run was not over that folder".to_owned())?;
    let clone_path = folder.copy.join(relative_path);

    if clone_path.is_file() {
        if *is_edit && !folder.real_root.join(relative_path).is_file() {
            return Err(format!("{relative_path} was moved or deleted since, so this change was not made."));
        }
        // Created or modified — copy the clone's content to the real file.
        let bytes = std::fs::read(&clone_path).map_err(|error| error.to_string())?;
        match String::from_utf8(bytes) {
            Ok(text) => {
                crate::files::write_and_record(
                    registry,
                    metadata,
                    workspace_id,
                    relative_path,
                    &text,
                )
                .map_err(|error| error.to_string())?;
            }
            Err(error) => {
                // Binary file — copy bytes atomically; not stored in text history.
                let destination = registry
                    .resolve_workspace_path(workspace_id, relative_path)
                    .map_err(|error| error.to_string())?;
                crate::files::write_file_atomic(&destination, error.into_bytes())
                    .map_err(|error| error.to_string())?;
            }
        }
    } else {
        // Gone from the clone — the run deleted it; soft-delete the real file.
        crate::files::soft_delete(registry, metadata, workspace_id, relative_path)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Reject path traversal / absolute / empty segments before joining a
/// caller-supplied relative path onto the clone root.
fn is_safe_relative(path: &str) -> bool {
    !path.starts_with('/')
        && !path.is_empty()
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

#[tauri::command(async)]
pub fn workspace_review_diff(
    run_id: String,
    review: State<'_, ReviewSessionStore>,
) -> Result<Vec<RunChange>, String> {
    review_diff(&review, &run_id)
}

/// What a `Snapshot`-mode run changed on disk, vs its pre-run baseline. Unlike
/// [`workspace_review_diff`] these edits are already applied; the frontend
/// shows them as an informational diff (undo via version history).
#[tauri::command(async)]
pub fn workspace_snapshot_diff(
    run_id: String,
    metadata: State<'_, MetadataStore>,
    review: State<'_, ReviewSessionStore>,
) -> Result<Vec<FileChange>, String> {
    snapshot_diff(&review, &metadata, &run_id)
}

#[tauri::command(async)]
pub fn workspace_apply_review_change(
    run_id: String,
    change: AcceptedChange,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    review: State<'_, ReviewSessionStore>,
    live: State<'_, LiveNotes>,
) -> Result<(), String> {
    apply_review_change(&review, &registry, &metadata, &run_id, &change)?;
    live.look_at_files();
    Ok(())
}

#[tauri::command(async)]
pub fn workspace_review_cleanup(
    run_id: String,
    review: State<'_, ReviewSessionStore>,
) -> Result<(), String> {
    review.close(&run_id);
    Ok(())
}
