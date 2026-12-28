//! The live copy: who may change it, and when it is saved.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::body::Body;
use crate::edits::{BadEdits, Edits};
use crate::head::{self, FileText, Format};
use crate::history::{History, Update, ViewId};
use crate::line_endings::Ending;
use crate::merge::{merge, LineChange};
use crate::outside::{changed_apart, read_body, with_change, Change};

#[derive(Debug)]
pub struct LiveNote {
    head: String,
    body: Body,
    history: History,
    views: BTreeMap<ViewId, View>,
    next_view: u64,
    /// The file, as last read or written.
    file: FileText,
    writing: Option<Writing>,
    conflict: Option<Conflict>,
    /// Goes up with every change to what the file should hold.
    revision: u64,
    saved_revision: u64,
    /// Goes up with every change to `file`. See [`Reading`].
    file_version: u64,
}

#[derive(Debug, Default, Clone, Copy)]
struct View {
    /// The version it is known to have.
    seen: u64,
    /// How many of its edits were taken.
    taken: u64,
}

/// The text a save is putting in the file.
#[derive(Debug)]
struct Writing {
    file: FileText,
    revision: u64,
}

/// Another program changed the lines changed here.
#[derive(Debug)]
struct Conflict {
    theirs: FileText,
    /// The text both changes started from. `None` when it could be one of two,
    /// and then only the user can end the question.
    ancestor: Option<FileText>,
    /// A save put the text from here in the file, in place of `theirs`.
    replaced: bool,
}

/// All a view needs to start, or to start again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub version: u64,
    pub head: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Pushed {
    /// Every view, the one that pushed included, is to be told of the updates
    /// that lead to `version`.
    Taken { version: u64 },
    /// Nothing was taken. The view moves its edits over these and pushes again.
    Behind { updates: Vec<Update> },
    /// Nothing was taken, and the updates the view lacks are gone. `taken` is how
    /// many edits it ever sent are in the snapshot: those it must not send again.
    TooFarBehind { snapshot: Snapshot, taken: u64 },
}

/// A read of the file, from [`LiveNote::start_reading`]. A save, or another
/// read, can change what is known of the file before it ends. Its text may then
/// be the older one, which would look like another program undoing the newer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    file_version: u64,
}

/// What a text found in the file meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outside {
    /// It is the text the file was known to have.
    Same,
    /// The change is in the live copy, and every view is to be told of it.
    Merged,
    /// The same lines changed here. Saving stops until [`LiveNote::resolve`].
    Conflict,
    /// Nothing can be told from it. Read the file again, after the save if one is
    /// under way.
    ReadAgain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Mine,
    Theirs,
}

impl LiveNote {
    pub fn open(format: Format, file_text: String) -> Self {
        let file = FileText::read(format, file_text);
        Self {
            head: file.head().to_owned(),
            body: read_body(&file),
            history: History::default(),
            views: BTreeMap::new(),
            next_view: 1,
            file,
            writing: None,
            conflict: None,
            revision: 0,
            saved_revision: 0,
            file_version: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn known_file(&self) -> &str {
        self.file.text()
    }

    pub fn attach(&mut self) -> (ViewId, Snapshot) {
        let view = ViewId(self.next_view);
        self.next_view += 1;
        self.views.insert(view, View { seen: self.history.version(), taken: 0 });
        (view, self.snapshot())
    }

    pub fn detach(&mut self, view: ViewId) {
        self.views.remove(&view);
        self.forget_seen();
    }

    pub fn has_views(&self) -> bool {
        !self.views.is_empty()
    }

    /// Whether nothing would be lost by letting the live copy go.
    pub fn is_done(&self) -> bool {
        self.views.is_empty() && !self.is_unsaved() && self.writing.is_none() && !self.is_asking()
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot { version: self.history.version(), head: self.head.clone(), body: self.body.text() }
    }

    pub fn file_text(&self) -> String {
        self.head.clone() + &self.body.file_text()
    }

    /// What `view`, which has `version`, has not seen.
    pub fn since(&mut self, view: ViewId, version: u64) -> Pushed {
        self.has_seen(view, version);
        match self.history.since(version) {
            Some(updates) => Pushed::Behind { updates },
            None => Pushed::TooFarBehind {
                snapshot: self.snapshot(),
                taken: self.views.get(&view).map_or(0, |view| view.taken),
            },
        }
    }

    /// Edits typed in `view`, each against the text the one before it made, and
    /// the first against `version`. All are taken, or none.
    pub fn push(&mut self, view: ViewId, version: u64, edits: Vec<Edits>) -> Result<Pushed, BadEdits> {
        if version != self.history.version() {
            return Ok(self.since(view, version));
        }
        let mut body = self.body.clone();
        for edit in &edits {
            body.apply(edit)?;
        }
        self.has_seen(view, version);
        if let Some(view) = self.views.get_mut(&view) {
            view.taken += edits.len() as u64;
        }
        self.body = body;
        for edits in edits {
            self.record(Update { by: Some(view), edits, head: None });
        }
        self.part_head_from_body();
        Ok(Pushed::Taken { version: self.history.version() })
    }

    /// Puts `head` in place of the front matter, and every view is to be told of
    /// it. The last one set wins.
    pub fn set_head(&mut self, head: String) -> Result<(), BadEdits> {
        if !self.file.takes_head(&head) {
            return Err(BadEdits);
        }
        if head != self.head {
            self.change(Some(head), Vec::new());
        }
        Ok(())
    }

    /// The file's name says its text is `format` from now on. No save may be
    /// under way. Every view is to be told what it shows then.
    pub fn set_format(&mut self, format: Format) {
        if format == self.file.format() {
            return;
        }
        let was_saved = !self.is_unsaved();
        let shown = FileText::read(format, self.file_text());
        self.file = self.file.as_format(format);
        self.file_version += 1;
        if let Some(conflict) = &mut self.conflict {
            conflict.theirs = conflict.theirs.as_format(format);
            conflict.ancestor = conflict.ancestor.as_ref().map(|ancestor| ancestor.as_format(format));
        }
        self.show(&shown);
        if was_saved {
            self.saved_revision = self.revision;
        }
    }

    pub fn version(&self) -> u64 {
        self.history.version()
    }

    /// What was taken after `version`, for every view to be told. Empty when some
    /// of it is gone: a view that hears of a newer version asks for what it lacks.
    pub fn updates_since(&self, version: u64) -> Vec<Update> {
        self.history.since(version).unwrap_or_default()
    }

    pub fn is_unsaved(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Whether the user is to say which text to keep.
    pub fn is_asking(&self) -> bool {
        self.conflict.is_some()
    }

    /// The text to write now. [`saved`](Self::saved) or
    /// [`not_saved`](Self::not_saved) must follow it. `None` when the file has the
    /// text, while another save is under way, and while the user is asked.
    pub fn to_save(&mut self) -> Option<String> {
        if self.is_asking() || self.writing.is_some() || !self.is_unsaved() {
            return None;
        }
        let file = self.file.with(&self.head, &self.body.file_text());
        if file == self.file {
            self.saved_revision = self.revision;
            return None;
        }
        let text = file.text().to_owned();
        self.writing = Some(Writing { file, revision: self.revision });
        Some(text)
    }

    /// The text to save is in the file, in place of `replaced`. When that is not
    /// the text the file was known to have, another program had just written it.
    /// The answer says what that meant, and the caller puts `replaced` in the
    /// history, as the file does not have it now.
    pub fn saved(&mut self, replaced: String) -> Outside {
        let Some(Writing { file, revision }) = self.writing.take() else { return Outside::ReadAgain };
        let before = std::mem::replace(&mut self.file, file);
        self.file_version += 1;
        self.saved_revision = revision;
        if replaced == before.text() || replaced == self.file.text() {
            return Outside::Same;
        }
        let theirs = before.later(replaced);
        if self.take_change(&before, &theirs) {
            return Outside::Merged;
        }
        self.conflict = Some(Conflict { theirs, ancestor: Some(before), replaced: true });
        Outside::Conflict
    }

    /// The text is in a new file: there was none, or none with a text.
    pub fn saved_anew(&mut self) {
        let known = self.file.text().to_owned();
        self.saved(known);
    }

    /// The save failed, and the file has the text it had.
    pub fn not_saved(&mut self) {
        self.writing = None;
    }

    /// To be called before the file is read for [`outside`](Self::outside).
    pub fn start_reading(&self) -> Reading {
        Reading { file_version: self.file_version }
    }

    /// `text` was in the file. On a conflict the caller puts it in the history: a
    /// newer text can take its place before the user answers.
    pub fn outside(&mut self, reading: Reading, text: String) -> Outside {
        if self.writing.is_some() || reading.file_version != self.file_version {
            return Outside::ReadAgain;
        }
        if text == self.file.text() {
            return Outside::Same;
        }
        let theirs = self.file.later(text);
        let known = std::mem::replace(&mut self.file, theirs.clone());
        self.file_version += 1;
        let ancestor = match self.conflict.take() {
            None => Some(known),
            // A newer text takes the place of the one asked about, and is compared
            // from where both changes began.
            Some(asked) if !asked.replaced => asked.ancestor,
            // The other program went on from the text saved here, or wrote its own
            // again. A change away from the lines asked about is the first.
            Some(asked) if changed_apart(&known, &theirs, &asked.theirs) => {
                if let Some(with_both) = with_change(&known, &theirs, &asked.theirs) {
                    if self.take_change(&known, &theirs) {
                        self.conflict = Some(Conflict { theirs: with_both, ..asked });
                        return Outside::Merged;
                    }
                }
                Some(known)
            }
            Some(_) => None,
        };
        if ancestor.as_ref().is_some_and(|ancestor| self.take_change(ancestor, &theirs)) {
            return Outside::Merged;
        }
        self.conflict = Some(Conflict { theirs, ancestor, replaced: false });
        Outside::Conflict
    }

    /// The user chose which text to keep. Gives the other one, for the history.
    /// `None` when they were not asked.
    pub fn resolve(&mut self, choice: Choice) -> Option<String> {
        let Conflict { theirs, .. } = self.conflict.take()?;
        if choice == Choice::Mine {
            self.revision += 1;
            return Some(theirs.text().to_owned());
        }
        let mine = self.file_text();
        self.show(&theirs);
        Some(mine)
    }

    /// Puts `new` in place of the text here, as edits.
    fn show(&mut self, new: &FileText) {
        let body = read_body(new);
        let mine = self.body.text();
        // From `mine` itself, so there is nothing to disagree with.
        let changes = merge(&mine, &body.text(), &mine).unwrap_or_default();
        self.change(Some(new.head().to_owned()), changes);
        self.body.set_endings(body.endings().clone());
    }

    /// Makes the change from `before` to `after` here too. `false`, with nothing
    /// changed, when the same place changed here.
    fn take_change(&mut self, before: &FileText, after: &FileText) -> bool {
        let Some(Change { head, lines, theirs }) = Change::onto(before, after, &self.head, &self.body) else { return false };
        self.change(Some(head), lines);
        self.body.take_endings(&theirs);
        true
    }

    /// A change no view has yet.
    fn change(&mut self, head: Option<String>, lines: Vec<LineChange>) {
        self.revision += 1;
        let head = head.filter(|head| *head != self.head);
        if head.is_none() && lines.is_empty() {
            return;
        }
        let edits = self.body.edits_for(lines);
        self.body.apply(&edits).expect("edits made from the text fit it");
        self.head = head.clone().unwrap_or_else(|| self.head.clone());
        self.record(Update { by: None, edits, head });
        self.part_head_from_body();
    }

    fn record(&mut self, update: Update) {
        self.revision += 1;
        self.history.push(update);
    }

    /// Front matter at the very end of a file may have no line break after it. The
    /// first text typed below must not run into it.
    fn part_head_from_body(&mut self) {
        if head::needs_break(&self.head) && !self.body.is_empty() {
            let ending = Ending::of_head(&self.head).text();
            self.change(Some(self.head.clone() + ending), Vec::new());
        }
    }

    fn has_seen(&mut self, view: ViewId, version: u64) {
        if let Some(view) = self.views.get_mut(&view) {
            view.seen = view.seen.max(version.min(self.history.version()));
        }
        self.forget_seen();
    }

    fn forget_seen(&mut self) {
        let seen_by_all = self.views.values().map(|view| view.seen).min();
        self.history.forget_before(seen_by_all.unwrap_or(self.history.version()));
    }
}
