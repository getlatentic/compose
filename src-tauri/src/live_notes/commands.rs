//! What a window asks of the live copies.

use open_notes::{Choice, Edits, NoteId, NoteState, Opened, Pushed, Snapshot, ViewId};
use serde::{Deserialize, Serialize};
use tauri::{Manager, Runtime, State, WebviewWindow};

use super::LiveNotes;
use crate::external::{allow_images_beside, ExternalFilesRegistry};
use crate::files::FileError;
use crate::text_encoding::TextFile;
use crate::workspace::WorkspaceRegistry;

#[derive(Debug, Serialize)]
pub struct OpenedNote {
    note: NoteId,
    view: ViewId,
    snapshot: Snapshot,
    state: NoteState,
}

impl From<Opened> for OpenedNote {
    fn from(Opened { note, view, snapshot, state }: Opened) -> Self {
        Self { note, view, snapshot, state }
    }
}

/// Which text stays when another program changed the same lines.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeptText {
    Mine,
    Theirs,
}

fn not_open() -> FileError {
    FileError::NotFound { message: "the note is not open".to_owned() }
}

/// A page starts: it shows none of the notes the one before it did.
#[tauri::command(async)]
pub fn live_notes_begin<R: Runtime>(window: WebviewWindow<R>, live: State<'_, LiveNotes>) {
    live.window_left(window.label());
}

#[tauri::command(async)]
pub fn live_note_open<R: Runtime>(
    file: TextFile,
    window: WebviewWindow<R>,
    live: State<'_, LiveNotes>,
    workspaces: State<'_, WorkspaceRegistry>,
    external: State<'_, ExternalFilesRegistry>,
) -> Result<OpenedNote, FileError> {
    let path = file.resolve(&workspaces, &external)?;
    if matches!(file, TextFile::External { .. }) {
        allow_images_beside(window.app_handle(), &path);
        return Ok(live.open_outside(window.label(), &path)?.into());
    }
    Ok(live.open(window.label(), &path)?.into())
}

#[tauri::command(async)]
pub fn live_note_close<R: Runtime>(note: NoteId, view: ViewId, window: WebviewWindow<R>, live: State<'_, LiveNotes>) {
    live.close(window.label(), note, view);
}

/// Closes it without what is unsaved.
#[tauri::command(async)]
pub fn live_note_discard<R: Runtime>(note: NoteId, view: ViewId, window: WebviewWindow<R>, live: State<'_, LiveNotes>) {
    live.discard(window.label(), note, view);
}

#[tauri::command(async)]
pub fn live_note_push(note: NoteId, view: ViewId, version: u64, edits: Vec<Edits>, live: State<'_, LiveNotes>) -> Result<Pushed, FileError> {
    let pushed = live.notes.push(note, view, version, edits).ok_or_else(not_open)?;
    pushed.map_err(|error| error.to_string().into())
}

#[tauri::command(async)]
pub fn live_note_since(note: NoteId, view: ViewId, version: u64, live: State<'_, LiveNotes>) -> Result<Pushed, FileError> {
    live.notes.since(note, view, version).ok_or_else(not_open)
}

/// The front matter, which the editor does not show.
#[tauri::command(async)]
pub fn live_note_set_head(note: NoteId, head: String, live: State<'_, LiveNotes>) -> Result<(), FileError> {
    let set = live.notes.set_head(note, head).ok_or_else(not_open)?;
    set.map_err(|error| error.to_string().into())
}

/// Saves it now. A deleted file comes back only when `bring_back` says so.
#[tauri::command(async)]
pub fn live_note_save(note: NoteId, bring_back: bool, live: State<'_, LiveNotes>) -> Result<NoteState, FileError> {
    let saved = if bring_back { live.notes.save(note) } else { live.notes.save_if_there(note) };
    saved.ok_or_else(not_open)
}

#[tauri::command(async)]
pub fn live_note_resolve(note: NoteId, keep: KeptText, live: State<'_, LiveNotes>) -> Result<NoteState, FileError> {
    let choice = match keep {
        KeptText::Mine => Choice::Mine,
        KeptText::Theirs => Choice::Theirs,
    };
    live.notes.resolve(note, choice).ok_or_else(not_open)
}

/// Before something reads the files, such as an assistant. Gives how many notes
/// could not be saved.
#[tauri::command(async)]
pub fn live_notes_save_all(live: State<'_, LiveNotes>) -> usize {
    live.notes.save_all().len()
}

/// The window came to the front: a watch may have missed something.
#[tauri::command(async)]
pub fn live_notes_look_at_files(live: State<'_, LiveNotes>) {
    live.look_at_files();
}
