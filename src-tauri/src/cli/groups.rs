//! The resource groups, `compose <resource> <verb>`. Most verbs are also a
//! shortcut at the top level; a group only gives them their resource's name.

use clap::Subcommand;

use super::{capture_commands, edit_commands, export_command, history_commands, read_commands, write_commands};

#[derive(Debug, Subcommand)]
pub enum NoteCommand {
    /// List the notes in a folder, in file-tree order.
    Ls(read_commands::LsArgs),
    /// Read a note: rendered in a terminal, its Markdown when piped.
    Read(read_commands::ReadArgs),
    /// Create a note named after its title.
    New(read_commands::NewArgs),
    /// Replace a note's text.
    Write(write_commands::WriteArgs),
    /// Capture text as a note, as the quick-note window does.
    Capture(capture_commands::CaptureArgs),
    /// Rename a note or folder.
    Rename(edit_commands::RenameArgs),
    /// Move a note or folder into another folder.
    #[command(visible_alias = "mv")]
    Move(edit_commands::MoveArgs),
    /// Copy a note or folder beside itself.
    #[command(visible_alias = "cp")]
    Copy(edit_commands::CopyArgs),
    /// Move notes or folders to Compose's recoverable trash.
    Trash(edit_commands::TrashArgs),
    /// List a note's saved versions.
    Versions(history_commands::VersionsArgs),
    /// Bring back a saved version of a note.
    Restore(history_commands::RestoreArgs),
    /// Combine notes into one PDF or HTML file, or draw one note as an image card.
    Export(export_command::ExportArgs),
}

#[derive(Debug, Subcommand)]
pub enum FolderCommand {
    /// Create a folder inside a workspace.
    New(write_commands::MkdirArgs),
}
