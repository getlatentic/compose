//! All the notes open now, found by their file and by their id.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use live_note::{BadEdits, Choice, Edits, Format, LiveNote, Outside, Pushed, Snapshot, ViewId};

use crate::file;
use crate::note::{locked, News, Note, NoteId, NoteState, Place};
use crate::saver::Timing;

/// What is done with what happens to the notes. Called with no lock held but
/// the turn at the note's file.
pub trait Host: Send + Sync + 'static {
    /// How the text of the file at `path` is read.
    fn format(&self, path: &Path) -> Format;
    /// Every window showing the note is to hear of these edits.
    fn edited(&self, note: NoteId, news: News);
    fn state_changed(&self, note: NoteId, state: NoteState);
    /// `text` is in the file at `path` now.
    fn saved(&self, path: &Path, text: &str);
    /// The file at `path` had this, and has it no more or may lose it: it is to
    /// be put where the user can get it back.
    fn replaced(&self, path: &Path, text: &[u8]);
}

pub struct OpenNotes<H>(Arc<Shared<H>>);

struct Shared<H> {
    host: H,
    timing: Timing,
    /// Taken before the lock of any note in it.
    notes: Mutex<Notes>,
}

#[derive(Default)]
struct Notes {
    last_id: u64,
    by_id: BTreeMap<NoteId, Arc<Note>>,
}

/// All a window needs to show a note.
#[derive(Debug)]
pub struct Opened {
    pub note: NoteId,
    pub view: ViewId,
    pub snapshot: Snapshot,
    pub state: NoteState,
}

/// Whether a save may make a file that is gone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IfGone {
    Create,
    Leave,
}

impl<H: Host> OpenNotes<H> {
    pub fn new(host: H, timing: Timing) -> Self {
        Self(Arc::new(Shared { host, timing, notes: Mutex::default() }))
    }

    /// Shows the note at `path` in one more view. `read` gives the text of its
    /// file, and is not called when the note is open.
    pub fn open<E: From<io::Error>>(&self, path: &Path, read: impl FnOnce(&Path) -> Result<String, E>) -> Result<Opened, E> {
        // One note for one file, whatever way leads to it.
        let path = path.canonicalize()?;
        if let Some(opened) = self.0.attach(&path) {
            return Ok(opened);
        }
        let text = read(&path)?;
        let opened = self.0.attach_new(path, text);
        // The file may have changed between the read and here.
        self.0.look_at_file(opened.note);
        Ok(opened)
    }

    /// The view is gone. The note is let go with its last view, once saved.
    pub fn close(&self, note: NoteId, view: ViewId) {
        let Some(open) = self.0.note(note) else { return };
        locked(&open.live).detach(view);
        self.0.save(&open, IfGone::Leave);
        self.0.let_go(note);
    }

    /// The view is gone, and the user wants none of its unsaved text. Another
    /// view keeps it.
    pub fn discard(&self, note: NoteId, view: ViewId) {
        let Some(open) = self.0.note(note) else { return };
        let is_last = {
            let mut live = locked(&open.live);
            live.detach(view);
            !live.has_views()
        };
        if is_last && open.state().is_asking {
            self.resolve(note, Choice::Theirs);
        } else if is_last {
            self.0.forget(note);
        }
        self.0.let_go(note);
    }

    pub fn push(&self, note: NoteId, view: ViewId, version: u64, edits: Vec<Edits>) -> Option<Result<Pushed, BadEdits>> {
        let note = self.0.note(note)?;
        Some(self.0.change(&note, |live| live.push(view, version, edits)))
    }

    pub fn since(&self, note: NoteId, view: ViewId, version: u64) -> Option<Pushed> {
        Some(locked(&self.0.note(note)?.live).since(view, version))
    }

    pub fn set_head(&self, note: NoteId, head: String) -> Option<Result<(), BadEdits>> {
        let note = self.0.note(note)?;
        Some(self.0.change(&note, |live| live.set_head(head)))
    }

    /// The text the note's file is to have, saved or not.
    pub fn text(&self, note: NoteId) -> Option<String> {
        Some(locked(&self.0.note(note)?.live).file_text())
    }

    pub fn state(&self, note: NoteId) -> Option<NoteState> {
        Some(self.0.note(note)?.state())
    }

    /// The user asked for it: a file that is gone comes back.
    pub fn save(&self, note: NoteId) -> Option<NoteState> {
        let note = self.0.note(note)?;
        self.0.save(&note, IfGone::Create);
        Some(note.state())
    }

    /// As [`save`](Self::save), but a file that is gone stays gone.
    pub fn save_if_there(&self, note: NoteId) -> Option<NoteState> {
        let note = self.0.note(note)?;
        self.0.save(&note, IfGone::Leave);
        Some(note.state())
    }

    /// Saves what is unsaved, before an assistant reads the files or Compose
    /// quits. Gives the text of each note that could not be saved.
    pub fn save_all(&self) -> Vec<(PathBuf, String)> {
        let mut unsaved = Vec::new();
        for note in self.0.all() {
            self.0.save(&note, IfGone::Leave);
            let live = locked(&note.live);
            if live.is_unsaved() || live.is_asking() {
                let text = live.file_text();
                drop(live);
                unsaved.push((note.place().path, text));
            }
        }
        unsaved
    }

    pub fn resolve(&self, note: NoteId, choice: Choice) -> Option<NoteState> {
        let note = self.0.note(note)?;
        let other = self.0.change(&note, |live| live.resolve(choice));
        if let Some(other) = other {
            self.0.host.replaced(&note.place().path, other.as_bytes());
        }
        self.0.save(&note, IfGone::Leave);
        Some(note.state())
    }

    /// Something happened to the file at `path`: another program wrote it,
    /// deleted it or put it back, or this is the echo of a save.
    pub fn file_changed(&self, path: &Path) {
        for note in self.0.all() {
            if note.place().path == path {
                self.0.look_at_file(note.id);
            }
        }
    }

    /// Events may have been missed: the files of all open notes are looked at.
    pub fn look_at_files(&self) {
        for note in self.0.all() {
            self.0.look_at_file(note.id);
        }
    }

    /// Runs `work`, which deletes the file or folder at `path`, once the notes
    /// in it are saved. What is typed in them later stays unsaved until the
    /// user saves it.
    pub fn removing<T, E>(&self, path: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let notes = self.0.inside(path);
        for note in &notes {
            self.0.save(note, IfGone::Leave);
        }
        let before: Vec<_> = notes.iter().map(|note| note.state()).collect();
        let turns: Vec<_> = notes.iter().map(|note| locked(&note.file_turn)).collect();
        let done = work()?;
        for note in &notes {
            let mut place = locked(&note.place);
            place.is_gone = !place.path.exists();
        }
        drop(turns);
        for (note, before) in notes.iter().zip(&before) {
            self.0.tell_state(note, before);
        }
        Ok(done)
    }

    /// Runs `work`, which moves the file or folder `from` to `to`, with no note
    /// in it being saved or read. The notes go with it when it succeeds.
    pub fn moving<T, E>(&self, from: &Path, to: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let notes = self.0.inside(from);
        let turns: Vec<_> = notes.iter().map(|note| locked(&note.file_turn)).collect();
        let done = work()?;
        for note in &notes {
            let mut place = locked(&note.place);
            if let Ok(inside) = place.path.strip_prefix(from) {
                // Joining an empty path would end a note's own in a slash.
                place.path = if inside.as_os_str().is_empty() { to.to_owned() } else { to.join(inside) };
            }
            let format = self.0.host.format(&place.path);
            drop(place);
            self.0.change(note, |live| live.set_format(format));
        }
        drop(turns);
        Ok(done)
    }
}

impl<H: Host> Shared<H> {
    fn note(&self, id: NoteId) -> Option<Arc<Note>> {
        locked(&self.notes).by_id.get(&id).cloned()
    }

    /// In the order of their ids, so two callers that take turns at many files
    /// do not wait for each other.
    fn all(&self) -> Vec<Arc<Note>> {
        locked(&self.notes).by_id.values().cloned().collect()
    }

    /// The notes at `path`, or in the folder there.
    fn inside(&self, path: &Path) -> Vec<Arc<Note>> {
        self.all().into_iter().filter(|note| locked(&note.place).path.starts_with(path)).collect()
    }

    fn attach(&self, path: &Path) -> Option<Opened> {
        let notes = locked(&self.notes);
        let note = notes.by_id.values().find(|note| locked(&note.place).path == path)?;
        Some(attach_to(note))
    }

    fn attach_new(&self, path: PathBuf, text: String) -> Opened {
        let mut notes = locked(&self.notes);
        // Another window may have opened it since.
        if let Some(note) = notes.by_id.values().find(|note| locked(&note.place).path == path) {
            return attach_to(note);
        }
        notes.last_id += 1;
        let id = NoteId(notes.last_id);
        let format = self.host.format(&path);
        let note = Arc::new(Note::new(id, path, format, text));
        let opened = attach_to(&note);
        notes.by_id.insert(id, note);
        opened
    }

    /// Under the lock of all notes, so none can open the note as it goes.
    fn let_go(&self, id: NoteId) {
        let mut notes = locked(&self.notes);
        if notes.by_id.get(&id).is_some_and(|note| locked(&note.live).is_done()) {
            notes.by_id.remove(&id);
        }
    }

    fn forget(&self, id: NoteId) {
        let mut notes = locked(&self.notes);
        if notes.by_id.get(&id).is_some_and(|note| !locked(&note.live).has_views()) {
            notes.by_id.remove(&id);
        }
    }

    /// Makes a change to the live copy, tells the windows, and has it saved.
    fn change<T>(self: &Arc<Self>, note: &Arc<Note>, change: impl FnOnce(&mut LiveNote) -> T) -> T {
        let before = note.state();
        let (done, news) = {
            let mut live = locked(&note.live);
            let from = live.version();
            let done = change(&mut live);
            (done, news_from(&live, from))
        };
        self.tell(note, news);
        self.tell_state(note, &before);
        if note.state().is_unsaved {
            self.save_soon(note);
        }
        done
    }

    fn tell(&self, note: &Note, news: Option<News>) {
        if let Some(news) = news {
            self.host.edited(note.id, news);
        }
    }

    fn tell_state(&self, note: &Note, before: &NoteState) {
        let state = note.state();
        if state != *before {
            self.host.state_changed(note.id, state);
        }
    }

    fn save_soon(self: &Arc<Self>, note: &Arc<Note>) {
        if !note.saver.edited() {
            return;
        }
        let (shared, note) = (Arc::clone(self), Arc::clone(note));
        std::thread::spawn(move || {
            while note.saver.wait(shared.timing) {
                shared.save(&note, IfGone::Leave);
                shared.let_go(note.id);
            }
        });
    }

    fn save(self: &Arc<Self>, note: &Arc<Note>, if_gone: IfGone) {
        let before = note.state();
        let turn = locked(&note.file_turn);
        let error = self.write(note, if_gone).err();
        {
            let mut place = locked(&note.place);
            place.is_gone = error.as_ref().is_some_and(|error| error.kind() == io::ErrorKind::NotFound);
            // The user knows the file is gone from that alone.
            place.error = error.filter(|_| !place.is_gone).map(|error| error.to_string());
        }
        drop(turn);
        self.tell_state(note, &before);
    }

    /// In its turn at the file.
    fn write(self: &Arc<Self>, note: &Arc<Note>, if_gone: IfGone) -> io::Result<()> {
        let Place { path, is_gone, .. } = note.place();
        if is_gone && if_gone == IfGone::Leave {
            return Err(io::ErrorKind::NotFound.into());
        }
        let text = locked(&note.live).to_save();
        if is_gone {
            let text = text.unwrap_or_else(|| locked(&note.live).file_text());
            return self.write_anew(note, &path, &text);
        }
        let Some(text) = text else { return Ok(()) };
        match file::replace(&path, &text) {
            Ok(replaced) => {
                self.wrote(note, &path, &text, replaced);
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && if_gone == IfGone::Create => self.write_anew(note, &path, &text),
            Err(error) => {
                locked(&note.live).not_saved();
                Err(error)
            }
        }
    }

    fn write_anew(&self, note: &Note, path: &Path, text: &str) -> io::Result<()> {
        if let Err(error) = file::create(path, text) {
            locked(&note.live).not_saved();
            return Err(error);
        }
        locked(&note.live).saved_anew();
        self.host.saved(path, text);
        Ok(())
    }

    /// `text` is in the file, in place of `replaced`.
    fn wrote(self: &Arc<Self>, note: &Arc<Note>, path: &Path, text: &str, replaced: Vec<u8>) {
        let (meant, news, lost) = {
            let mut live = locked(&note.live);
            let from = live.version();
            match String::from_utf8(replaced) {
                Ok(theirs) => {
                    let meant = live.saved(theirs.clone());
                    (meant, news_from(&live, from), theirs.into_bytes())
                }
                // No text to put together with ours.
                Err(theirs) => {
                    live.saved_anew();
                    (Outside::Conflict, None, theirs.into_bytes())
                }
            }
        };
        if meant != Outside::Same {
            self.host.replaced(path, &lost);
        }
        self.host.saved(path, text);
        self.tell(note, news);
        if meant == Outside::Merged {
            self.save_soon(note);
        }
    }

    fn look_at_file(self: &Arc<Self>, id: NoteId) {
        let Some(note) = self.note(id) else { return };
        let before = note.state();
        let turn = locked(&note.file_turn);
        let path = note.place().path;
        let reading = locked(&note.live).start_reading();
        let read = std::fs::read(&path);
        let is_gone = read.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        locked(&note.place).is_gone = is_gone;
        // What is no text, or cannot be read now, is left alone: a save finds it
        // and keeps it.
        if let Some(theirs) = read.ok().and_then(|bytes| String::from_utf8(bytes).ok()) {
            let (meant, news) = {
                let mut live = locked(&note.live);
                let from = live.version();
                let meant = live.outside(reading, theirs.clone());
                (meant, news_from(&live, from))
            };
            if meant == Outside::Conflict {
                self.host.replaced(&path, theirs.as_bytes());
            }
            self.tell(&note, news);
        }
        drop(turn);
        self.tell_state(&note, &before);
        if note.state().is_unsaved && !is_gone {
            self.save_soon(&note);
        }
    }
}

fn attach_to(note: &Arc<Note>) -> Opened {
    let (view, snapshot) = locked(&note.live).attach();
    Opened { note: note.id, view, snapshot, state: note.state() }
}

/// What is new after `from`, or `None` when nothing is.
fn news_from(live: &LiveNote, from: u64) -> Option<News> {
    if live.version() == from {
        return None;
    }
    let updates = live.updates_since(from);
    // Too much to tell: a view hears of the newest version, and asks.
    let from = if updates.is_empty() { live.version() } else { from };
    Some(News { from, updates })
}
