//! One open note: its live copy, and where its file is.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use live_note::{Format, LiveNote, Update};
use serde::{Deserialize, Serialize};

use crate::saver::Saver;

/// Names an open note to the windows. It stays the same when the note moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NoteId(pub(crate) u64);

/// Edits every view of a note is to hear of. The first was made to version `from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct News {
    pub from: u64,
    pub updates: Vec<Update>,
}

/// How a note stands with its file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteState {
    /// It has text the file does not.
    pub is_unsaved: bool,
    /// Another program changed the same lines, and the user is to choose.
    pub is_asking: bool,
    /// The file was deleted. Only the user brings it back.
    pub is_gone: bool,
    /// Why the last save failed.
    pub error: Option<String>,
}

/// Locks are taken in this order: `file_turn`, `place`, `live`.
#[derive(Debug)]
pub(crate) struct Note {
    pub(crate) id: NoteId,
    /// Held while the file is read, written or moved, and for nothing else: one
    /// at a time may do that. The windows never wait for it to type.
    pub(crate) file_turn: Mutex<()>,
    pub(crate) place: Mutex<Place>,
    pub(crate) live: Mutex<LiveNote>,
    pub(crate) saver: Saver,
}

#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub(crate) path: PathBuf,
    pub(crate) is_gone: bool,
    pub(crate) error: Option<String>,
    /// Has the text while it cannot go in the file, in case Compose stops.
    pub(crate) draft: Option<PathBuf>,
    /// The user wants none of its text: nothing more is saved.
    pub(crate) is_dropped: bool,
}

impl Note {
    pub(crate) fn new(id: NoteId, path: PathBuf, format: Format, text: String) -> Self {
        Self {
            id,
            file_turn: Mutex::default(),
            place: Mutex::new(Place { path, is_gone: false, error: None, draft: None, is_dropped: false }),
            live: Mutex::new(LiveNote::open(format, text)),
            saver: Saver::default(),
        }
    }

    pub(crate) fn place(&self) -> Place {
        locked(&self.place).clone()
    }

    pub(crate) fn state(&self) -> NoteState {
        let Place { is_gone, error, .. } = self.place();
        let live = locked(&self.live);
        NoteState { is_unsaved: live.is_unsaved(), is_asking: live.is_asking(), is_gone, error }
    }
}

/// A thread that panicked with the lock left nothing half done: each change to
/// what these locks guard is made whole, or not at all.
pub(crate) fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
