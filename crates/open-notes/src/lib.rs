//! The notes open now, each with its one live copy.
//!
//! A [`LiveNote`](live_note::LiveNote) holds the text and the rules. This gives
//! it a file: it reads the note, saves it a moment after typing, looks at the
//! file again when another program wrote to it, and tells the [`Host`] what
//! every window is to hear.

mod drafts;
mod file;
mod leftovers;
mod note;
mod open_notes;
mod saver;
mod saving;
#[cfg(test)]
mod tests;

pub use live_note::{BadEdits, Choice, Edits, Format, Pushed, Snapshot, Update, ViewId};
pub use drafts::{drafts_left, take_draft};
pub use leftovers::take_leftovers;
pub use note::{News, NoteId, NoteState};
pub use open_notes::{Host, OpenNotes, Opened};
pub use saver::Timing;
