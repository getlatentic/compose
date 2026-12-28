//! The live copy: who may change it, and when it is saved.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::body::Body;
use crate::edits::{BadEdits, Edits};
use crate::head;
use crate::history::{History, Update, ViewId};
use crate::line_endings::{Ending, LineEndings};
use crate::merge::{merge, LineChange};

#[derive(Debug)]
pub struct LiveNote {
    head: String,
    body: Body,
    history: History,
    /// The version each view is known to have.
    views: BTreeMap<ViewId, u64>,
    next_view: u64,
    /// The file's text, as last read or written.
    file: String,
    conflict: Option<Conflict>,
    /// Goes up with every change to what the file should hold.
    revision: u64,
    saved_revision: u64,
}

/// Another program changed the lines changed here. `file` has its text.
#[derive(Debug)]
struct Conflict {
    /// The file's text both changes started from.
    ancestor: String,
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
    /// Nothing was taken, and the edits the view lacks are gone.
    TooFarBehind { snapshot: Snapshot },
}

/// What a change to the file meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outside {
    /// The file has the text it was known to have.
    Same,
    /// The change is in the live copy. The views have the versions after the one
    /// before to be told of; there may be none, when only the head changed.
    Merged,
    /// The same lines changed here. Saving stops until [`LiveNote::resolve`].
    Conflict,
}

/// The text to write, from [`LiveNote::to_save`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saving {
    text: String,
    revision: u64,
}

impl Saving {
    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// The file has the text written. An edit another program made just before
    /// is merged, and is saved next.
    Done,
    /// The write took the place of a change to the same lines. The file it
    /// replaced goes back, and the user is asked.
    PutBack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Mine,
    Theirs,
}

impl LiveNote {
    pub fn open(file_text: String) -> Self {
        let (head, body) = head::split(&file_text);
        Self {
            head: head.to_owned(),
            body: read_body(head, body),
            history: History::default(),
            views: BTreeMap::new(),
            next_view: 1,
            file: file_text,
            conflict: None,
            revision: 0,
            saved_revision: 0,
        }
    }

    /// The file's text, as last read or written.
    #[cfg(test)]
    pub(crate) fn known_file(&self) -> &str {
        &self.file
    }

    pub fn attach(&mut self) -> (ViewId, Snapshot) {
        let view = ViewId(self.next_view);
        self.next_view += 1;
        self.views.insert(view, self.history.version());
        (view, self.snapshot())
    }

    pub fn detach(&mut self, view: ViewId) {
        self.views.remove(&view);
        self.forget_seen();
    }

    /// Whether nothing would be lost by letting the live copy go.
    pub fn is_done(&self) -> bool {
        self.views.is_empty() && !self.is_unsaved() && self.conflict.is_none()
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
            None => Pushed::TooFarBehind { snapshot: self.snapshot() },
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
        if !edits.is_empty() {
            self.body = body;
            self.revision += 1;
        }
        self.has_seen(view, version);
        for edits in edits {
            self.history.push(Update { by: Some(view), edits });
        }
        Ok(Pushed::Taken { version: self.history.version() })
    }

    /// Puts `head` in place of the front matter. The last one set wins.
    pub fn set_head(&mut self, head: String) -> Result<(), BadEdits> {
        if !head::is_head(&head) {
            return Err(BadEdits);
        }
        if head != self.head {
            self.head = head;
            self.revision += 1;
        }
        Ok(())
    }

    pub fn is_unsaved(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// The text to write now. `None` when the file has it, and while the user is
    /// asked which text to keep.
    pub fn to_save(&mut self) -> Option<Saving> {
        if self.conflict.is_some() || !self.is_unsaved() {
            return None;
        }
        let text = self.file_text();
        if text == self.file {
            self.saved_revision = self.revision;
            return None;
        }
        Some(Saving { text, revision: self.revision })
    }

    /// `saving` is in the file, in place of `replaced`.
    pub fn saved(&mut self, saving: Saving, replaced: &str) -> Saved {
        // The user may have been asked while the text was being written. It must
        // not stay in the file then, whatever it replaced.
        let asked = self.conflict.is_some();
        if self.outside(replaced) == Outside::Conflict || asked {
            return Saved::PutBack;
        }
        self.saved_revision = saving.revision;
        self.file = saving.text;
        Saved::Done
    }

    /// Another program left the file with `file_text`.
    pub fn outside(&mut self, file_text: &str) -> Outside {
        if file_text == self.file {
            return Outside::Same;
        }
        // While the user is asked, a newer text takes the place of the one they
        // were asked about, and is compared from where both began.
        let ancestor = match self.conflict.take() {
            Some(conflict) => conflict.ancestor,
            None => self.file.clone(),
        };
        self.take_outside(&ancestor, file_text)
    }

    /// The user chose which text to keep. Gives the other one, for the history.
    /// `None` when they were not asked.
    pub fn resolve(&mut self, choice: Choice) -> Option<String> {
        self.conflict.take()?;
        self.revision += 1;
        match choice {
            Choice::Mine => Some(self.file.clone()),
            Choice::Theirs => {
                let mine = self.file_text();
                self.replace_all(&self.file.clone());
                Some(mine)
            }
        }
    }

    fn take_outside(&mut self, ancestor: &str, theirs: &str) -> Outside {
        self.file = theirs.to_owned();
        self.revision += 1;
        let before = SplitText::read(ancestor);
        let after = SplitText::read(theirs);
        let head = merged_head(&before.head, &after.head, &self.head);
        let changes = merge(&before.body.text(), &after.body.text(), &self.body.text());
        let (Some(head), Some(changes)) = (head, changes) else {
            self.conflict = Some(Conflict { ancestor: ancestor.to_owned() });
            return Outside::Conflict;
        };
        self.head = head;
        self.change_lines(changes);
        self.take_endings(before.body.endings(), &after.body);
        Outside::Merged
    }

    fn replace_all(&mut self, file_text: &str) {
        let new = SplitText::read(file_text);
        let mine = self.body.text();
        // Nothing changed here since `mine`, so there is nothing to disagree with.
        let changes = merge(&mine, &new.body.text(), &mine).unwrap_or_default();
        self.head = new.head;
        self.change_lines(changes);
        self.body.set_endings(new.body.endings().clone());
    }

    fn change_lines(&mut self, changes: Vec<LineChange>) {
        if changes.is_empty() {
            return;
        }
        let edits = self.body.edits_for(changes);
        self.body.apply(&edits).expect("edits made from the text fit it");
        self.history.push(Update { by: None, edits });
    }

    /// With edits here as well, a line another program added gets the usual
    /// ending even if it had another.
    fn take_endings(&mut self, before: &LineEndings, theirs: &Body) {
        if self.body.same_text(theirs) {
            self.body.set_endings(theirs.endings().clone());
        } else if theirs.endings().usual != before.usual {
            self.body.set_usual_ending(theirs.endings().usual);
        }
    }

    fn has_seen(&mut self, view: ViewId, version: u64) {
        if let Some(seen) = self.views.get_mut(&view) {
            *seen = (*seen).max(version.min(self.history.version()));
        }
        self.forget_seen();
    }

    fn forget_seen(&mut self) {
        let seen_by_all = self.views.values().min().copied();
        self.history.forget_before(seen_by_all.unwrap_or(self.history.version()));
    }
}

struct SplitText {
    head: String,
    body: Body,
}

impl SplitText {
    fn read(file_text: &str) -> Self {
        let (head, body) = head::split(file_text);
        Self { head: head.to_owned(), body: read_body(head, body) }
    }
}

/// A body with no line break of its own ends new lines as its head does.
fn read_body(head: &str, body: &str) -> Body {
    let usual = if head.contains("\r\n") { Ending::CrLf } else { Ending::Lf };
    Body::read(body, usual)
}

fn merged_head(before: &str, theirs: &str, mine: &str) -> Option<String> {
    if theirs == before || theirs == mine {
        Some(mine.to_owned())
    } else if mine == before {
        Some(theirs.to_owned())
    } else {
        None
    }
}
