//! What the app remembers of each run until its changes are decided.

use crate::files::find::FoundFile;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// Per-run review state, keyed by run id. Holds two independent things:
/// `Clone`-mode sandboxes (a session owns its temp directory; dropping it via
/// [`ReviewSessionStore::close`] removes the clone from disk) and `Snapshot`-mode
/// baselines (the pre-run content reference used to diff what a direct-edit run
/// changed). A run uses exactly one of the two.
#[derive(Default)]
pub struct ReviewSessionStore {
    sessions: Mutex<HashMap<String, ReviewSession>>,
    baselines: Mutex<HashMap<String, SnapshotBaseline>>,
}

pub(super) struct ReviewSession {
    /// Where the run works.
    pub cwd: PathBuf,
    /// The folder of the run's chat first.
    pub folders: Vec<ReviewedFolder>,
    /// The file each change was shown to replace, by its folder and path.
    pub shown: HashMap<(String, String), Option<FoundFile>>,
    /// The copies live here; the `TempDir` deletes them on drop.
    pub _sandbox: tempfile::TempDir,
}

/// One folder of a `Clone`-mode run.
#[derive(Debug, Clone)]
pub(super) struct ReviewedFolder {
    pub workspace_id: String,
    pub real_root: PathBuf,
    /// Where the run works on it.
    pub copy: PathBuf,
    /// A second copy that nothing changes: the folder as the run found it. What
    /// differs from it in `copy` is the run's doing, and in the folder itself
    /// somebody else's.
    pub start: PathBuf,
}

/// The pre-run state of a `Snapshot`-mode run: where it ran, and which stored
/// revision holds each markdown file's content as of run start. The run edits
/// the real files directly (recording no snapshot of its own), so right after
/// the baseline pass the latest snapshot per file *is* the pre-run content —
/// which is what [`super::snapshot_diff`] compares the post-run files against.
#[derive(Clone)]
pub(super) struct SnapshotBaseline {
    pub workspace_id: String,
    pub real_root: PathBuf,
    /// Relative path → the revision id whose snapshot is the pre-run content.
    pub files: HashMap<String, String>,
}

impl ReviewSessionStore {
    pub(super) fn open(&self, run_id: &str, session: ReviewSession) -> Result<(), String> {
        self.sessions
            .lock()
            .map_err(|_| "review session lock was poisoned".to_owned())?
            .insert(run_id.to_owned(), session);
        Ok(())
    }

    pub(super) fn folders(&self, run_id: &str) -> Result<Vec<ReviewedFolder>, String> {
        self.place(run_id).map(|(_, folders)| folders)
    }

    /// Where a run works and the folders it is over, cloned so callers do file
    /// I/O without holding the lock.
    pub(super) fn place(&self, run_id: &str) -> Result<(PathBuf, Vec<ReviewedFolder>), String> {
        self.sessions
            .lock()
            .map_err(|_| "review session lock was poisoned".to_owned())?
            .get(run_id)
            .map(|session| (session.cwd.clone(), session.folders.clone()))
            .ok_or_else(|| "no review is in progress for this run".to_owned())
    }

    /// The user is shown a change to replace `file`, or to be put where there is none.
    pub(super) fn show(&self, run_id: &str, workspace_id: &str, path: &str, file: Option<FoundFile>) -> Result<(), String> {
        let mut sessions = self.sessions.lock().map_err(|_| "review session lock was poisoned".to_owned())?;
        if let Some(session) = sessions.get_mut(run_id) {
            session.shown.insert((workspace_id.to_owned(), path.to_owned()), file);
        }
        Ok(())
    }

    /// What [`Self::show`] was told last, or none where it never was.
    pub(super) fn shown(&self, run_id: &str, workspace_id: &str, path: &str) -> Result<Option<Option<FoundFile>>, String> {
        let sessions = self.sessions.lock().map_err(|_| "review session lock was poisoned".to_owned())?;
        let key = (workspace_id.to_owned(), path.to_owned());
        Ok(sessions.get(run_id).and_then(|session| session.shown.get(&key).cloned()))
    }

    pub(super) fn open_baseline(&self, run_id: &str, baseline: SnapshotBaseline) -> Result<(), String> {
        self.baselines
            .lock()
            .map_err(|_| "review baseline lock was poisoned".to_owned())?
            .insert(run_id.to_owned(), baseline);
        Ok(())
    }

    /// A run's snapshot baseline, cloned so the diff reads history + disk
    /// without holding the lock.
    pub(super) fn baseline(&self, run_id: &str) -> Option<SnapshotBaseline> {
        self.baselines.lock().ok()?.get(run_id).cloned()
    }

    /// Drop a run's review state — the clone sandbox (removing it from disk)
    /// and the snapshot baseline. Idempotent; a run only ever set one.
    pub fn close(&self, run_id: &str) {
        if let Ok(mut guard) = self.sessions.lock() {
            guard.remove(run_id);
        }
        if let Ok(mut guard) = self.baselines.lock() {
            guard.remove(run_id);
        }
    }
}
