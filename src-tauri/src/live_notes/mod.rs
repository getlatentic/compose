//! The one live copy of each open note, in the app: which windows show it, and
//! what its saves leave in the history of the workspaces it is in.

pub mod commands;
mod keeping;
mod watching;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};

use open_notes::{Format, Host, News, NoteId, NoteState, OpenNotes, Opened, Timing, ViewId};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::document_kind::DocumentKind;
use crate::files::{icloud, read_at, too_large_to_hold, unsaved_copy, FileError};
use keeping::Keeping;
use watching::Watching;

/// Tells a window what happened to a note it shows.
pub const LIVE_NOTE_EVENT: &str = "live-note";

/// Where the text that cannot be saved yet is, among the app's own files.
const DRAFTS: &str = "unsaved";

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
    watching: Watching,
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
        // The app has no place of its own only where it has no home either.
        let data = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir());
        Self::with(app, Timing::default(), data.join(DRAFTS))
    }

    pub(crate) fn with<R: Runtime>(app: &AppHandle<R>, timing: Timing, drafts: PathBuf) -> Self {
        put_back_drafts(&drafts);
        let views = Arc::<Mutex<Views>>::default();
        let keeping = Arc::new(Keeping::new(app));
        let (app, notes_app) = (app.clone(), app.clone());
        let tell = Box::new(move |label: &str, event: NoteEvent| {
            if let Err(error) = app.emit_to(label, LIVE_NOTE_EVENT, event) {
                eprintln!("live note: could not tell {label}: {error}");
            }
        });
        let host = InApp { views: Arc::clone(&views), keeping: Arc::clone(&keeping), tell };
        let watching = Watching::new(move |file| {
            if let Some(live) = notes_app.try_state::<Self>() {
                live.file_changed(file);
            }
        });
        Self { notes: OpenNotes::new(host, timing, drafts), views, cleared: Mutex::default(), keeping, watching, quitting: Once::new() }
    }

    fn open(&self, label: &str, path: &Path) -> Result<Opened, FileError> {
        // Their history may be known by the path of a link.
        self.keeping.known_as(path);
        self.clear_leftovers(&real(path));
        let opened = self.notes.open(path, |path| read_at(path).map(|file| file.content))?;
        locked(&self.views).entry(label.to_owned()).or_default().push((opened.note, opened.view));
        Ok(opened)
    }

    /// Opens a file that is in no workspace.
    fn open_outside(&self, label: &str, path: &Path) -> Result<Opened, FileError> {
        let opened = self.open(label, path)?;
        self.watching.shows((opened.note, opened.view), &real(path));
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
        self.watching.left((note, view));
        if let Some(views) = locked(&self.views).get_mut(label) {
            views.retain(|shown| *shown != (note, view));
        }
    }

    /// The window closed, or its page starts anew.
    pub fn window_left(&self, label: &str) {
        let views = locked(&self.views).remove(label).unwrap_or_default();
        for (note, view) in views {
            self.watching.left((note, view));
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
        // Not what a link leads to: the link itself moves. And on a disk that takes
        // them for one name, `Plan.md` is not to be found as the `plan.md` it was.
        let done = self.notes.moving(&in_real_folder(from), &in_real_folder(to), work)?;
        self.keeping.known_as(to);
        Ok(done)
    }

    /// Saves every note before Compose ends. What cannot be saved goes in a new
    /// file beside its note, once.
    pub fn save_for_quit(&self) {
        self.quitting.call_once(|| {
            for (path, text) in self.notes.save_all() {
                match keep_unsaved(&path, &text) {
                    Ok(()) => self.notes.is_kept(&path),
                    Err(error) => eprintln!("live note: could not keep what was typed in {}: {error}", path.display()),
                }
            }
        });
    }

    /// Until a folder has none left: one of a crash a moment ago is taken later.
    fn clear_leftovers(&self, note: &Path) {
        let Some(folder) = note.parent().map(real) else { return };
        if locked(&self.cleared).contains(&folder) {
            return;
        }
        let keep = |note: &Path, text: &[u8]| self.keeping.left(note, text).map_err(|error| std::io::Error::other(error.to_string()));
        match open_notes::take_leftovers(&folder, keep) {
            Ok(true) => _ = locked(&self.cleared).insert(folder),
            Ok(false) => {}
            Err(error) => eprintln!("live note: could not clear {}: {error}", folder.display()),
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

    fn left(&self, path: &Path, text: &str) -> std::io::Result<()> {
        keep_unsaved(path, text)
    }

    /// Reading one that is only in iCloud would wait for the download, and so
    /// would every save of the note.
    fn may_read(&self, path: &Path) -> bool {
        too_large_to_hold(path).is_none() && !icloud::is_dataless(path)
    }
}

/// Puts what a crash left of unsaved typing in new files beside the notes. The
/// folders may be on a slow drive, so the launch does not wait.
fn put_back_drafts(folder: &Path) {
    // Listed here, before this run has any of its own.
    let drafts = open_notes::drafts_left(folder).unwrap_or_else(|error| {
        eprintln!("live note: could not look for unsaved text: {error}");
        Vec::new()
    });
    if drafts.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for draft in drafts {
            if let Err(error) = open_notes::take_draft(&draft, keep_unsaved) {
                eprintln!("live note: {} stays for the next launch: {error}", draft.display());
            }
        }
    });
}

fn keep_unsaved(note: &Path, text: &str) -> std::io::Result<()> {
    unsaved_copy::keep_unsaved(note, text).map_err(|error| std::io::Error::other(error.to_string()))
}

/// The path an open note is known by. One that is to be made has a real folder.
fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| in_real_folder(path))
}

/// `path` by its own name, whatever is there, in the folder's real place.
fn in_real_folder(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) if !folder.as_os_str().is_empty() => real(folder).join(name),
        _ => path.to_owned(),
    }
}

fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
