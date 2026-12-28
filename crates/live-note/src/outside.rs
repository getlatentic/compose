//! Another program's change to the file, made again on top of a text from here.

use crate::body::Body;
use crate::head::{needs_break, FileText};
use crate::line_endings::Ending;
use crate::merge::{self, LineChange};

/// What makes the change from one text of the file to another in a third text.
pub(crate) struct Change {
    pub head: String,
    pub lines: Vec<LineChange>,
    /// The file as the other program left it, for its line endings.
    pub theirs: Body,
}

impl Change {
    /// `None` when the same place changed in the third text, in another way.
    pub(crate) fn onto(before: &FileText, after: &FileText, head: &str, body: &Body) -> Option<Self> {
        let theirs = read_body(after);
        Some(Self {
            head: merged_head(before.head(), after.head(), head)?,
            lines: merge::merge(&read_body(before).text(), &theirs.text(), &body.text())?,
            theirs,
        })
    }
}

/// `text` with the change from `before` to `after` made in it too.
pub(crate) fn with_change(before: &FileText, after: &FileText, text: &FileText) -> Option<FileText> {
    let mut body = read_body(text);
    let Change { mut head, lines, theirs } = Change::onto(before, after, text.head(), &body)?;
    let edits = body.edits_for(lines);
    body.apply(&edits).expect("edits made from the text fit it");
    body.take_endings(&theirs);
    if needs_break(&head) && !body.is_empty() {
        head.push_str(Ending::of_head(&head).text());
    }
    Some(FileText::join(&head, &body.file_text()))
}

/// Whether `a` and `b` changed different places of `before`. Making the same
/// change is not enough.
pub(crate) fn changed_apart(before: &FileText, a: &FileText, b: &FileText) -> bool {
    (a.head() == before.head() || b.head() == before.head())
        && merge::changed_apart(&read_body(before).text(), &read_body(a).text(), &read_body(b).text())
}

/// A body with no line break of its own ends new lines as its head does.
pub(crate) fn read_body(file: &FileText) -> Body {
    Body::read(file.body(), Ending::of_head(file.head()))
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
