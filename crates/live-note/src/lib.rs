//! The one live copy of an open note.
//!
//! Every window that shows the note is a view of a [`LiveNote`]. A view pushes
//! what was typed in it with the version it was typed against. The copy takes
//! an edit written against its newest text, and answers any other with the
//! edits that view has not seen. Another program's edit to the file is merged
//! by line, or, on the same lines, waits for the user to choose.
//!
//! This holds the text and the rules only. Reading, writing and watching the
//! file, and telling the windows, are the caller's.

mod body;
mod edits;
mod head;
mod history;
mod line_endings;
mod merge;
mod note;
mod outside;
#[cfg(test)]
mod note_tests;
#[cfg(test)]
mod random_edits;
#[cfg(test)]
mod random;
#[cfg(test)]
mod random_merges;
#[cfg(test)]
mod random_windows;

pub use edits::{BadEdits, Edits};
pub use head::Format;
pub use history::{Update, ViewId};
pub use note::{Choice, LiveNote, Outside, Pushed, Reading, Snapshot};
