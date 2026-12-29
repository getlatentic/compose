//! Files read and edited a window at a time, for the interface.
//!
//! A file too large to hold is opened here and never read whole: the
//! interface asks for the text around a place and is given a window of it,
//! and sends back each edit made in one. The reading and the edits are
//! `paged_document`; this is the open files and the commands.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use paged_document::{EditError, Edited, PagedDocument, SaveError, Saved, Window};
use serde::Serialize;
use tauri::{Emitter, Manager, Runtime, State, WebviewWindow};

use crate::external::{allow_images_beside, ExternalFilesRegistry};
use crate::files::{unsaved_copy, FileError};
use crate::text_encoding::TextFile;
use crate::workspace::WorkspaceRegistry;

/// Tells a window that a large file it shows was changed in another.
pub const PAGED_CHANGED_EVENT: &str = "paged-changed";

/// The most files open this way at once. Each holds a file handle and a
/// thread.
const MOST_OPEN: usize = 16;
/// The most text one window may be asked for.
const LARGEST_WINDOW: usize = 4 * 1024 * 1024;

/// A file open a window at a time.
struct Open {
    path: PathBuf,
    document: Arc<PagedDocument>,
    /// The window of each screen showing it. With none, it stays open only
    /// while it has edits that could not be saved, so opening it again finds
    /// them.
    holders: Vec<String>,
}

/// The files open a window at a time, by the id the interface holds.
#[derive(Default)]
pub struct PagedDocuments {
    open: Mutex<HashMap<u64, Open>>,
    last_id: AtomicU64,
}

impl PagedDocuments {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Open>> {
        self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The id of the file at `path`, opening it if no screen has it open.
    fn hold(&self, label: &str, path: &Path) -> Result<(u64, Arc<PagedDocument>), FileError> {
        let mut open = self.lock();
        if let Some((id, held)) = open.iter_mut().find(|(_, held)| held.path == path) {
            held.holders.push(label.to_owned());
            return Ok((*id, Arc::clone(&held.document)));
        }
        if open.len() >= MOST_OPEN {
            return Err(format!("{MOST_OPEN} large files are open already; close one first").into());
        }
        // Opening reads nothing of the file, so the lock is held for no I/O
        // to speak of, and two screens cannot open one file twice.
        let document = Arc::new(PagedDocument::open(path)?);
        let id = self.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        open.insert(id, Open { path: path.to_owned(), document: Arc::clone(&document), holders: vec![label.to_owned()] });
        Ok((id, document))
    }

    /// The document, held outside the lock: a read of the file does not
    /// keep the other open files waiting.
    fn get(&self, id: u64) -> Result<Arc<PagedDocument>, FileError> {
        self.lock().get(&id).map(|held| Arc::clone(&held.document)).ok_or_else(|| FileError::NotFound { message: format!("no large file is open as {id}") })
    }

    /// One screen of this window let go of the file. The file, when that was
    /// the last.
    fn release(&self, label: &str, id: u64) -> Option<Leaving> {
        let mut open = self.lock();
        let held = open.get_mut(&id)?;
        if let Some(at) = held.holders.iter().position(|holder| holder == label) {
            held.holders.remove(at);
        }
        held.holders.is_empty().then(|| Leaving::of(held))
    }

    /// The windows with a screen on the file, but for this one.
    fn others(&self, label: &str, id: u64) -> BTreeSet<String> {
        let open = self.lock();
        let holders = open.get(&id).into_iter().flat_map(|held| &held.holders);
        holders.filter(|holder| *holder != label).cloned().collect()
    }

    /// One screen of this window lets go of the file: `paged_close`.
    fn close(&self, label: &str, id: u64) -> Result<(), FileError> {
        let Some(leaving) = self.release(label, id) else { return Ok(()) };
        leaving.keep_text()?;
        // Dropped here, off the lock: dropping waits for the indexing thread.
        drop(self.forget(id));
        Ok(())
    }

    /// The window closed with files on its screens.
    pub fn window_left(&self, label: &str) {
        let shown: Vec<u64> = self.lock().iter().flat_map(|(id, held)| held.holders.iter().filter(|holder| *holder == label).map(|_| *id)).collect();
        for id in shown {
            if let Err(error) = self.close(label, id) {
                eprintln!("a large file was not saved as its window closed: {error}");
            }
        }
    }

    /// Runs `work`, which moves the file or folder `from` to `to`. The large
    /// files in it go on under their new names, edits and all.
    pub fn moving<T, E>(&self, from: &Path, to: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let mut moved: Vec<(u64, Arc<PagedDocument>, PathBuf)> = self
            .lock()
            .iter()
            .filter_map(|(id, held)| {
                let inside = held.path.strip_prefix(from).ok()?;
                let path = if inside.as_os_str().is_empty() { to.to_owned() } else { to.join(inside) };
                Some((*id, Arc::clone(&held.document), path))
            })
            .collect();
        // Two moves at once hold the files in one order.
        moved.sort_by_key(|(id, ..)| *id);
        self.move_each(&moved, Box::new(work))
    }

    fn move_each<'work, T, E>(&self, moved: &[(u64, Arc<PagedDocument>, PathBuf)], work: Box<dyn FnOnce() -> Result<T, E> + 'work>) -> Result<T, E> {
        let Some(((id, document, to), rest)) = moved.split_first() else { return work() };
        document.moving(to, || {
            let done = self.move_each(rest, work)?;
            if let Some(held) = self.lock().get_mut(id) {
                held.path = to.clone();
            }
            Ok(done)
        })
    }

    /// Runs `work`, which writes or deletes the file or folder at `path`. The edits
    /// are saved first, so that `work` finds them, and a write under way ends
    /// first, so none brings a deleted file back.
    pub fn changing<T, E>(&self, path: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        for leaving in self.inside(path, |_| true).into_values() {
            if let Err(error) = leaving.keep_text() {
                eprintln!("a large file was not saved before it was changed: {error}");
            }
        }
        let done = self.moving(path, path, work)?;
        // One left open for its unsaved text would be taken for a new file of
        // this name.
        for (id, leaving) in self.inside(path, |held| held.holders.is_empty()) {
            match leaving.keep_text() {
                Ok(()) => drop(self.forget(id)),
                Err(error) => eprintln!("a changed large file: its unsaved text was not kept: {error}"),
            }
        }
        Ok(done)
    }

    /// The files at `path` or in it, of those `wanted`.
    fn inside(&self, path: &Path, wanted: impl Fn(&Open) -> bool) -> HashMap<u64, Leaving> {
        let open = self.lock();
        open.iter().filter(|(_, held)| held.path.starts_with(path) && wanted(held)).map(|(id, held)| (*id, Leaving::of(held))).collect()
    }

    /// Forgets the file if no screen took it up again meanwhile.
    fn forget(&self, id: u64) -> Option<Open> {
        let mut open = self.lock();
        if open.get(&id).is_some_and(|held| held.holders.is_empty()) { open.remove(&id) } else { None }
    }

    /// Saves every file with edits, as the app quits. The text of one that
    /// cannot be saved, as another program changed it, goes in a copy beside it.
    pub fn save_all(&self) {
        let all: Vec<Leaving> = self.lock().values().map(Leaving::of).collect();
        for leaving in all {
            let Err(error) = leaving.keep_text() else { continue };
            eprintln!("a large file was not saved on quit: {error}");
            if let Err(error) = unsaved_copy::keep_unsaved_document(&leaving.path, &leaving.document) {
                eprintln!("a large file: its unsaved text was not kept: {error}");
            }
        }
    }
}

/// A file no screen shows any more, or the app is about to close.
struct Leaving {
    path: PathBuf,
    document: Arc<PagedDocument>,
}

impl Leaving {
    fn of(held: &Open) -> Self {
        Self { path: held.path.clone(), document: Arc::clone(&held.document) }
    }

    /// Saves the edits. A file that another program deleted or moved is not
    /// written back into being: its text goes in a copy beside where it was.
    fn keep_text(&self) -> Result<(), FileError> {
        if !self.document.is_edited() {
            return Ok(());
        }
        if self.document.modified_on_disk().is_some() {
            return saved(&self.document, false).map(drop);
        }
        unsaved_copy::keep_unsaved_document(&self.path, &self.document)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedOpened {
    id: u64,
    #[serde(flatten)]
    now: PagedNow,
}

/// The text as a screen starts from it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedNow {
    /// Bytes in the file.
    size: u64,
    /// The version the next edit is made to.
    version: u64,
    /// The file on disk has every edit, whichever window made it.
    is_saved: bool,
}

impl PagedNow {
    fn of(document: &PagedDocument) -> Self {
        // The version first: an edit in between is then refused, not misplaced.
        let version = document.version();
        Self { size: document.size(), version, is_saved: !document.is_edited() }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedWindow {
    from: u64,
    to: u64,
    first_line: Option<u64>,
    text: String,
    exact: bool,
}

impl From<Window> for PagedWindow {
    fn from(window: Window) -> Self {
        Self { from: window.from, to: window.to, first_line: window.first_line, text: window.text, exact: window.exact }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedProgress {
    indexed_bytes: u64,
    total_bytes: u64,
    lines: u64,
    complete: bool,
}

#[tauri::command(async)]
pub fn paged_open<R: Runtime>(
    file: TextFile,
    window: WebviewWindow<R>,
    workspaces: State<'_, WorkspaceRegistry>,
    external: State<'_, ExternalFilesRegistry>,
    documents: State<'_, PagedDocuments>,
) -> Result<PagedOpened, FileError> {
    let path = file.resolve(&workspaces, &external)?;
    if matches!(file, TextFile::External { .. }) {
        allow_images_beside(window.app_handle(), &path);
    }
    let (id, document) = documents.hold(window.label(), &path)?;
    Ok(PagedOpened { id, now: PagedNow::of(&document) })
}

/// The text as the other windows left it, to go on from.
#[tauri::command(async)]
pub fn paged_now(id: u64, documents: State<'_, PagedDocuments>) -> Result<PagedNow, FileError> {
    Ok(PagedNow::of(&*documents.get(id)?))
}

#[tauri::command(async)]
pub fn paged_window(id: u64, around: u64, target: usize, documents: State<'_, PagedDocuments>) -> Result<PagedWindow, FileError> {
    Ok(documents.get(id)?.window(around, target.min(LARGEST_WINDOW))?.into())
}

#[tauri::command(async)]
pub fn paged_window_from(id: u64, from: u64, target: usize, documents: State<'_, PagedDocuments>) -> Result<PagedWindow, FileError> {
    Ok(documents.get(id)?.window_from(from, target.min(LARGEST_WINDOW))?.into())
}

#[tauri::command(async)]
pub fn paged_window_before(id: u64, end: u64, target: usize, documents: State<'_, PagedDocuments>) -> Result<PagedWindow, FileError> {
    Ok(documents.get(id)?.window_before(end, target.min(LARGEST_WINDOW))?.into())
}

#[tauri::command(async)]
pub fn paged_progress(id: u64, documents: State<'_, PagedDocuments>) -> Result<PagedProgress, FileError> {
    let progress = documents.get(id)?.progress();
    Ok(PagedProgress { indexed_bytes: progress.indexed_bytes, total_bytes: progress.total_bytes, lines: progress.lines, complete: progress.complete })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedSaved {
    size: u64,
    last_modified_ms: i64,
}

fn millis(time: std::time::SystemTime) -> i64 {
    time.duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

fn saved(document: &PagedDocument, over_changes: bool) -> Result<PagedSaved, FileError> {
    let written = if over_changes { document.save_over_changes() } else { document.save() };
    match written {
        Ok(Saved { size, modified }) => Ok(PagedSaved { size, last_modified_ms: millis(modified) }),
        Err(SaveError::ChangedOnDisk) => Err(FileError::Conflict { latest_last_modified_ms: document.modified_on_disk().map_or(0, millis) }),
        Err(error @ SaveError::TextLost) => Err(error.to_string().into()),
        Err(SaveError::Io(error)) => Err(error.into()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedEdited {
    /// Bytes in the file now.
    size: u64,
    version: u64,
}

/// Tells the other windows that show the file to read it again.
fn tell_others<R: Runtime>(window: &WebviewWindow<R>, documents: &PagedDocuments, id: u64) {
    for label in documents.others(window.label(), id) {
        if let Err(error) = window.app_handle().emit_to(label.as_str(), PAGED_CHANGED_EVENT, id) {
            eprintln!("a large file: could not tell {label}: {error}");
        }
    }
}

/// Replaces the bytes `[from, to)` of the file's text as it was at `version`.
#[tauri::command(async)]
pub fn paged_edit<R: Runtime>(
    id: u64,
    version: u64,
    from: u64,
    to: u64,
    text: String,
    window: WebviewWindow<R>,
    documents: State<'_, PagedDocuments>,
) -> Result<PagedEdited, FileError> {
    let Edited { size, version } = documents.get(id)?.edit(version, from, to, &text).map_err(|error| match error {
        EditError::Outdated => FileError::Outdated,
        EditError::Io(error) => error.into(),
    })?;
    tell_others(&window, &documents, id);
    Ok(PagedEdited { size, version })
}

/// Takes the text on disk. Edits not saved, from any window, are dropped only
/// when `discard` says so. Whether it did.
#[tauri::command(async)]
pub fn paged_reload<R: Runtime>(id: u64, discard: bool, window: WebviewWindow<R>, documents: State<'_, PagedDocuments>) -> Result<bool, FileError> {
    let is_taken = documents.get(id)?.reload(discard)?;
    if is_taken {
        tell_others(&window, &documents, id);
    }
    Ok(is_taken)
}

/// Another program changed the file since it was read or saved here.
#[tauri::command(async)]
pub fn paged_changed_on_disk(id: u64, documents: State<'_, PagedDocuments>) -> Result<bool, FileError> {
    Ok(documents.get(id)?.changed_on_disk())
}

/// Writes the file. `over_changes` writes over what another program wrote
/// there since it was read; without it that is a conflict.
#[tauri::command(async)]
pub fn paged_save<R: Runtime>(
    id: u64,
    over_changes: bool,
    window: WebviewWindow<R>,
    documents: State<'_, PagedDocuments>,
) -> Result<PagedSaved, FileError> {
    let written = saved(&*documents.get(id)?, over_changes)?;
    if over_changes {
        // They may be asking which text to keep: that is settled.
        tell_others(&window, &documents, id);
    }
    Ok(written)
}

/// One screen lets go of the file. When it was the last, the file is saved
/// if it has edits, and closed; the edits of one that another program deleted
/// or moved go in a copy. A file whose save fails stays open with its edits,
/// so the screen that opens it next finds them. Closing
/// a file that is not open is not an error: the interface closes on unmount,
/// and may do so twice.
#[tauri::command(async)]
pub fn paged_close<R: Runtime>(id: u64, window: WebviewWindow<R>, documents: State<'_, PagedDocuments>) -> Result<(), FileError> {
    documents.close(window.label(), id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn document(text: &str) -> (tempfile::NamedTempFile, PagedDocument) {
        let mut file = tempfile::NamedTempFile::new().expect("temp file");
        file.write_all(text.as_bytes()).expect("write");
        let document = PagedDocument::open(file.path()).expect("open");
        (file, document)
    }

    #[test]
    fn an_open_file_is_found_by_its_id_until_it_is_closed() {
        let documents = PagedDocuments::default();
        let (file, _) = document("# Title\n\ntext\n");
        let (id, _) = documents.hold("main", file.path()).expect("hold");
        assert_eq!(documents.get(id).expect("get").size(), 14);
        assert!(documents.release("main", id).is_some());
        assert!(documents.forget(id).is_some());
        assert!(matches!(documents.get(id), Err(FileError::NotFound { .. })));
        assert!(documents.release("main", id).is_none());
    }

    #[test]
    fn two_screens_on_one_file_share_it_until_both_let_go() {
        let documents = PagedDocuments::default();
        let (file, _) = document("text\n");
        let (first, _) = documents.hold("main", file.path()).expect("hold");
        let (second, shared) = documents.hold("main", file.path()).expect("hold");
        assert_eq!(first, second);
        shared.edit(0, 0, 0, "more ").expect("edit");
        assert!(documents.release("main", first).is_none());
        assert_eq!(documents.get(first).expect("get").size(), 10);
        assert!(documents.release("main", first).is_some());
    }

    #[test]
    fn a_file_taken_up_again_before_it_is_forgotten_stays_open() {
        let documents = PagedDocuments::default();
        let (file, _) = document("text\n");
        let (id, _) = documents.hold("main", file.path()).expect("hold");
        assert!(documents.release("main", id).is_some());
        let (again, _) = documents.hold("main", file.path()).expect("hold");
        assert_eq!(id, again);
        assert!(documents.forget(id).is_none());
        assert!(documents.get(id).is_ok());
    }

    #[test]
    fn every_edited_file_is_saved_as_the_app_quits() {
        let documents = PagedDocuments::default();
        let (file, _) = document("text\n");
        let (_, held) = documents.hold("main", file.path()).expect("hold");
        held.edit(0, 0, 0, "more ").expect("edit");
        documents.save_all();
        assert_eq!(std::fs::read_to_string(file.path()).expect("read"), "more text\n");
    }

    #[test]
    fn text_that_cannot_be_saved_as_the_app_quits_is_kept_beside_the_file() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("Big.md");
        std::fs::write(&path, "mine\n").expect("write");
        let documents = PagedDocuments::default();
        let (_, held) = documents.hold("main", &path).expect("hold");
        held.edit(0, 0, 0, "more ").expect("edit");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let theirs = dir.path().join("theirs");
        std::fs::write(&theirs, "theirs\n").expect("write");
        std::fs::rename(&theirs, &path).expect("rename");
        documents.save_all();
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "theirs\n");
        assert_eq!(std::fs::read_to_string(dir.path().join("Big (unsaved changes).md")).expect("copy"), "more mine\n");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).expect("dir").map(|entry| entry.expect("entry").file_name().into_string().expect("name")).collect();
        names.sort();
        names
    }

    #[test]
    fn the_unsaved_text_of_a_file_moved_by_another_program_is_kept() {
        for quits in [false, true] {
            let dir = tempfile::tempdir().expect("dir");
            let path = dir.path().join("Big.md");
            std::fs::write(&path, "text\n").expect("write");
            let documents = PagedDocuments::default();
            let (id, held) = documents.hold("main", &path).expect("hold");
            held.edit(0, 0, 0, "more ").expect("edit");
            std::fs::rename(&path, dir.path().join("Moved.md")).expect("rename");
            if quits {
                documents.save_all();
            } else {
                documents.close("main", id).expect("close");
            }
            assert_eq!(names(dir.path()), ["Big (unsaved changes).md", "Moved.md"]);
            assert_eq!(std::fs::read_to_string(dir.path().join("Big (unsaved changes).md")).expect("copy"), "more text\n");
        }
    }

    #[test]
    fn a_file_deleted_in_compose_leaves_nothing_behind() {
        for quits in [false, true] {
            let dir = tempfile::tempdir().expect("dir");
            let path = dir.path().join("Big.md");
            std::fs::write(&path, "text\n").expect("write");
            let documents = PagedDocuments::default();
            let (id, held) = documents.hold("main", &path).expect("hold");
            held.edit(0, 0, 0, "more ").expect("edit");
            let trash = tempfile::tempdir().expect("trash");
            let trashed = trash.path().join("Big.md");
            documents.changing(&path, || std::fs::rename(&path, &trashed)).expect("delete");
            assert_eq!(std::fs::read_to_string(&trashed).expect("trashed"), "more text\n");
            if quits {
                documents.save_all();
            } else {
                documents.close("main", id).expect("close");
            }
            assert!(names(dir.path()).is_empty());
        }
    }

    #[test]
    fn a_new_file_does_not_open_with_the_text_of_a_deleted_one() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("Big.md");
        std::fs::write(&path, "text\n").expect("write");
        let documents = PagedDocuments::default();
        let (id, held) = documents.hold("main", &path).expect("hold");
        held.edit(0, 0, 0, "more ").expect("edit");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let theirs = dir.path().join("theirs");
        std::fs::write(&theirs, "theirs\n").expect("write");
        std::fs::rename(&theirs, &path).expect("rename");
        assert!(documents.close("main", id).is_err());
        documents.changing(&path, || std::fs::remove_file(&path)).expect("delete");
        assert_eq!(std::fs::read_to_string(dir.path().join("Big (unsaved changes).md")).expect("copy"), "more text\n");

        std::fs::write(&path, "new\n").expect("write");
        let (_, new) = documents.hold("main", &path).expect("hold");
        assert_eq!(new.size(), 4);
    }

    #[test]
    fn a_screen_is_told_whether_the_file_has_every_edit() {
        let (_file, opened) = document("text\n");
        assert!(PagedNow::of(&opened).is_saved);
        opened.edit(0, 0, 0, "more ").expect("edit");
        let opened = PagedOpened { id: 3, now: PagedNow::of(&opened) };
        assert_eq!(serde_json::to_string(&opened).expect("json"), r#"{"id":3,"size":10,"version":1,"isSaved":false}"#);
    }

    #[test]
    fn a_save_over_a_file_another_changed_is_a_conflict() {
        let (file, opened) = document("mine\n");
        opened.edit(0, 0, 0, "more ").expect("edit");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let theirs = file.path().with_extension("theirs");
        std::fs::write(&theirs, "theirs\n").expect("write");
        std::fs::rename(&theirs, file.path()).expect("rename");
        assert!(matches!(saved(&opened, false), Err(FileError::Conflict { latest_last_modified_ms }) if latest_last_modified_ms > 0));
        saved(&opened, true).expect("save over");
        assert_eq!(std::fs::read_to_string(file.path()).expect("read"), "more mine\n");
    }

    #[test]
    fn a_save_says_what_is_on_disk() {
        let (file, opened) = document("text\n");
        opened.edit(0, 4, 4, " more").expect("edit");
        let saved = saved(&opened, false).expect("save");
        assert_eq!(saved.size, 10);
        assert!(saved.last_modified_ms > 0);
        assert_eq!(std::fs::read_to_string(file.path()).expect("read"), "text more\n");
    }

    #[test]
    fn each_open_file_gets_an_id_of_its_own() {
        let documents = PagedDocuments::default();
        let (a, _) = document("a\n");
        let (b, _) = document("b\n");
        assert_ne!(documents.hold("main", a.path()).expect("hold").0, documents.hold("main", b.path()).expect("hold").0);
    }

    #[test]
    fn no_more_than_the_limit_are_open_at_once() {
        let documents = PagedDocuments::default();
        let mut files = Vec::new();
        for _ in 0..MOST_OPEN {
            let (file, _) = document("text\n");
            documents.hold("main", file.path()).expect("hold");
            files.push(file);
        }
        let (one_more, _) = document("text\n");
        assert!(documents.hold("main", one_more.path()).is_err());
    }

    #[test]
    fn a_window_crosses_to_the_interface_in_its_own_spelling() {
        let window = PagedWindow::from(Window { from: 1, to: 9, first_line: Some(3), text: "text".to_owned(), exact: true });
        assert_eq!(serde_json::to_string(&window).expect("json"), r#"{"from":1,"to":9,"firstLine":3,"text":"text","exact":true}"#);
    }

    #[test]
    fn a_closed_window_saves_and_lets_go_of_its_files_alone() {
        let documents = PagedDocuments::default();
        let ((mine, _), (shared, _)) = (document("mine\n"), document("shared\n"));
        let (own, held) = documents.hold("main-2", mine.path()).expect("hold");
        held.edit(0, 0, 0, "more ").expect("edit");
        let (both, _) = documents.hold("main-2", shared.path()).expect("hold");
        documents.hold("main", shared.path()).expect("hold");
        assert_eq!(documents.others("main-2", both), BTreeSet::from(["main".to_owned()]));

        documents.window_left("main-2");
        assert_eq!(std::fs::read_to_string(mine.path()).expect("read"), "more mine\n");
        assert!(documents.get(own).is_err());
        assert!(documents.get(both).is_ok());
        assert!(documents.others("main", both).is_empty());
    }

    #[test]
    fn files_go_on_under_their_new_names_when_their_folder_moves() {
        let dir = tempfile::tempdir().expect("dir");
        let (from, to) = (dir.path().join("old"), dir.path().join("new"));
        std::fs::create_dir(&from).expect("folder");
        let documents = PagedDocuments::default();
        let ids: Vec<u64> = ["a.md", "b.md"]
            .map(|name| {
                std::fs::write(from.join(name), "text\n").expect("write");
                let (id, held) = documents.hold("main", &from.join(name)).expect("hold");
                held.edit(0, 0, 0, "more ").expect("edit");
                id
            })
            .to_vec();
        documents.moving(&from, &to, || std::fs::rename(&from, &to)).expect("move");
        assert_eq!(documents.hold("main-2", &to.join("a.md")).expect("hold").0, ids[0]);
        documents.save_all();
        assert!(!from.exists());
        assert_eq!(std::fs::read_to_string(to.join("b.md")).expect("read"), "more text\n");
    }

    #[test]
    fn a_file_stays_where_it_was_when_the_move_fails() {
        let documents = PagedDocuments::default();
        let (file, _) = document("text\n");
        let (id, held) = documents.hold("main", file.path()).expect("hold");
        held.edit(0, 0, 0, "more ").expect("edit");
        let to = file.path().with_extension("moved");
        assert!(documents.moving(file.path(), &to, || Err::<(), _>("in use")).is_err());
        documents.close("main", id).expect("close");
        assert_eq!(std::fs::read_to_string(file.path()).expect("read"), "more text\n");
    }
}
