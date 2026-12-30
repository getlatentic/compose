//! What passes between an open note and its file: a save, and a look at what
//! another program put there.

use std::io;
use std::path::Path;
use std::sync::Arc;

use live_note::Outside;

use crate::file;
use crate::note::{locked, Note, NoteId, Place};
use crate::open_notes::{news_from, Host, IfGone, Shared};

impl<H: Host> Shared<H> {
    pub(crate) fn save(self: &Arc<Self>, note: &Arc<Note>, if_gone: IfGone) {
        let before = note.state();
        let turn = locked(&note.file_turn);
        let error = self.write(note, if_gone).err();
        {
            let mut place = locked(&note.place);
            place.is_gone = error.as_ref().is_some_and(|error| error.kind() == io::ErrorKind::NotFound);
            // The user knows the file is gone from that alone.
            place.error = error.filter(|_| !place.is_gone).map(|error| error.to_string());
        }
        self.keep_draft(note);
        drop(turn);
        self.tell_state(note, &before);
    }

    /// In its turn at the file.
    fn write(self: &Arc<Self>, note: &Arc<Note>, if_gone: IfGone) -> io::Result<()> {
        let Place { path, is_gone, is_dropped, .. } = note.place();
        if is_dropped {
            return Ok(());
        }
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
    fn wrote(self: &Arc<Self>, note: &Arc<Note>, path: &Path, text: &str, replaced: Option<Vec<u8>>) {
        let (meant, news, lost) = {
            let mut live = locked(&note.live);
            let from = live.version();
            match replaced.map(String::from_utf8) {
                None => {
                    live.saved_anew();
                    (Outside::Same, None, Vec::new())
                }
                Some(Ok(theirs)) => {
                    let meant = live.saved(theirs.clone());
                    (meant, news_from(&live, from), theirs.into_bytes())
                }
                // No text to put together with ours.
                Some(Err(theirs)) => {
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

    /// Has the text of a note that cannot be saved on the disk, or no file for one
    /// that can. In its turn at the file.
    pub(crate) fn keep_draft(&self, note: &Note) {
        let place = note.place();
        let text = {
            let live = locked(&note.live);
            let is_stuck = live.is_asking() || (live.is_unsaved() && (place.is_gone || place.error.is_some()));
            (is_stuck && !place.is_dropped).then(|| live.file_text())
        };
        let draft = match text.map(|text| self.drafts.keep(&place.path, &text)).transpose() {
            Ok(draft) => draft,
            Err(error) => {
                // An older one is better than none.
                eprintln!("open notes: no draft of {}: {error}", place.path.display());
                return;
            }
        };
        remove_draft(note);
        locked(&note.place).draft = draft;
    }

    pub(crate) fn look_at_file(self: &Arc<Self>, id: NoteId) {
        let Some(note) = self.note(id) else { return };
        let before = note.state();
        let turn = locked(&note.file_turn);
        let path = note.place().path;
        let reading = locked(&note.live).start_reading();
        let is_gone = std::fs::metadata(&path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        locked(&note.place).is_gone = is_gone;
        // What is no text, or cannot be read now, is left alone: a save finds it
        // and keeps it.
        let read = if !is_gone && self.host.may_read(&path) { std::fs::read(&path).ok() } else { None };
        if let Some(theirs) = read.and_then(|bytes| String::from_utf8(bytes).ok()) {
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
        self.let_go_if_gone(&note);
        if note.state().is_unsaved && !is_gone {
            self.save_soon(&note);
        }
    }
}

pub(crate) fn remove_draft(note: &Note) {
    // The lock is not held as the file goes.
    let draft = locked(&note.place).draft.take();
    if let Some(draft) = draft {
        // One that stays is found at the next launch.
        let _ = std::fs::remove_file(draft);
    }
}
