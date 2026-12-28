//! The one live copy of each open note, in the app: which windows show it, and
//! what its saves leave in the history of the workspaces it is in.

pub mod commands;
mod keeping;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};

use open_notes::{Format, Host, News, NoteId, NoteState, OpenNotes, Opened, Timing, ViewId};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

use crate::document_kind::DocumentKind;
use crate::files::{read_at, unsaved_copy, FileError};
use keeping::Keeping;

/// Tells a window what happened to a note it shows.
pub const LIVE_NOTE_EVENT: &str = "live-note";

#[derive(Clone, Serialize)]
pub struct NoteEvent {
    note: NoteId,
    #[serde(flatten)]
    happened: Happened,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Happened {
    Edited { news: News },
    State { state: NoteState },
}

/// The windows' views, by the label of their window.
type Views = BTreeMap<String, Vec<(NoteId, ViewId)>>;

pub struct LiveNotes {
    notes: OpenNotes<InApp>,
    views: Arc<Mutex<Views>>,
    /// Folders looked through for what a crash left there.
    cleared: Mutex<HashSet<PathBuf>>,
    keeping: Arc<Keeping>,
    quitting: Once,
}

/// Sends an event to the window with this label.
type Tell = dyn Fn(&str, NoteEvent) + Send + Sync;

struct InApp {
    views: Arc<Mutex<Views>>,
    keeping: Arc<Keeping>,
    tell: Box<Tell>,
}

impl LiveNotes {
    pub fn new<R: Runtime>(app: &AppHandle<R>) -> Self {
        Self::with(app, Timing::default())
    }

    fn with<R: Runtime>(app: &AppHandle<R>, timing: Timing) -> Self {
        let views = Arc::<Mutex<Views>>::default();
        let keeping = Arc::new(Keeping::new(app));
        let app = app.clone();
        let tell = Box::new(move |label: &str, event: NoteEvent| {
            if let Err(error) = app.emit_to(label, LIVE_NOTE_EVENT, event) {
                eprintln!("live note: could not tell {label}: {error}");
            }
        });
        let host = InApp { views: Arc::clone(&views), keeping: Arc::clone(&keeping), tell };
        Self { notes: OpenNotes::new(host, timing), views, cleared: Mutex::default(), keeping, quitting: Once::new() }
    }

    fn open(&self, label: &str, path: &Path) -> Result<Opened, FileError> {
        self.clear_leftovers(path);
        let opened = self.notes.open(path, |path| read_at(path).map(|file| file.content))?;
        locked(&self.views).entry(label.to_owned()).or_default().push((opened.note, opened.view));
        Ok(opened)
    }

    fn close(&self, label: &str, note: NoteId, view: ViewId) {
        self.view_left(label, note, view);
        self.notes.close(note, view);
    }

    fn discard(&self, label: &str, note: NoteId, view: ViewId) {
        self.view_left(label, note, view);
        self.notes.discard(note, view);
    }

    fn view_left(&self, label: &str, note: NoteId, view: ViewId) {
        if let Some(views) = locked(&self.views).get_mut(label) {
            views.retain(|shown| *shown != (note, view));
        }
    }

    /// The window closed, or its page starts anew.
    pub fn window_left(&self, label: &str) {
        let views = locked(&self.views).remove(label).unwrap_or_default();
        for (note, view) in views {
            self.notes.close(note, view);
        }
    }

    /// Something happened to the file at `path`.
    pub fn file_changed(&self, path: &Path) {
        self.notes.file_changed(path);
    }

    /// Files changed, or may have.
    pub fn look_at_files(&self) {
        self.notes.look_at_files();
    }

    /// Runs `work`, which writes the file at `path` itself.
    pub fn writing<T, E>(&self, path: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let done = work()?;
        self.notes.file_changed(&real(path));
        Ok(done)
    }

    /// Runs `work`, which deletes the file or folder at `path`.
    pub fn removing<T, E>(&self, path: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        self.notes.removing(&real(path), work)
    }

    /// Runs `work`, which moves the file or folder `from` to `to`.
    pub fn moving<T, E>(&self, from: &Path, to: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        self.notes.moving(&real(from), &real(to), work)
    }

    /// Saves every note before Compose ends. What cannot be saved goes in a new
    /// file beside its note, once.
    pub fn save_for_quit(&self) {
        self.quitting.call_once(|| {
            for (path, text) in self.notes.save_all() {
                if let Err(error) = unsaved_copy::keep_unsaved(&path, &text) {
                    eprintln!("live note: could not keep what was typed in {}: {error}", path.display());
                }
            }
        });
    }

    /// Once for each folder: a save under way has a file there too.
    fn clear_leftovers(&self, note: &Path) {
        let Some(folder) = note.parent().map(real) else { return };
        if !locked(&self.cleared).insert(folder.clone()) {
            return;
        }
        let keep = |note: &Path, text: &[u8]| self.keeping.replaced(note, text).map_err(|error| std::io::Error::other(error.to_string()));
        if let Err(error) = open_notes::take_leftovers(&folder, keep) {
            eprintln!("live note: could not clear {}: {error}", folder.display());
        }
    }
}

impl InApp {
    fn tell_windows(&self, note: NoteId, happened: &Happened) {
        let shows = |views: &[(NoteId, ViewId)]| views.iter().any(|(shown, _)| *shown == note);
        let labels: Vec<String> =
            locked(&self.views).iter().filter(|(_, views)| shows(views)).map(|(label, _)| label.clone()).collect();
        for label in labels {
            (self.tell)(&label, NoteEvent { note, happened: happened.clone() });
        }
    }
}

impl Host for InApp {
    fn format(&self, path: &Path) -> Format {
        match DocumentKind::of(path) {
            Some(DocumentKind::PlainText) => Format::PlainText,
            _ => Format::Markdown,
        }
    }

    fn edited(&self, note: NoteId, news: News) {
        self.tell_windows(note, &Happened::Edited { news });
    }

    fn state_changed(&self, note: NoteId, state: NoteState) {
        self.tell_windows(note, &Happened::State { state });
    }

    fn saved(&self, path: &Path, text: &str) {
        self.keeping.saved(path, text);
    }

    fn replaced(&self, path: &Path, text: &[u8]) {
        if let Err(error) = self.keeping.replaced(path, text) {
            eprintln!("live note: could not keep what {} had: {error}", path.display());
        }
    }
}

/// The path an open note is known by. One that is to be made has a real folder.
fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) if !folder.as_os_str().is_empty() => real(folder).join(name),
        _ => path.to_owned(),
    })
}

fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
