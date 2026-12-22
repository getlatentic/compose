//! The `compose` command line.
//!
//! One binary: the app's own executable answers to a subcommand before it
//! starts Tauri. The commands share the app's Rust core (file scan, renderer,
//! PDF engine) and need no window and no running app. See `docs/cli.md`.

mod agents_commands;
mod app_running;
mod ask_command;
mod capture_commands;
mod chat_commands;
mod chat_prompt;
mod comment_commands;
mod edit_commands;
mod export_command;
mod gather;
mod history_commands;
mod line_diff;
mod init_command;
mod image_export;
mod main_loop;
mod note_order;
pub mod on_path;
#[cfg(test)]
mod parity_tests;
mod profile;
mod read_commands;
mod review_commands;
mod search_commands;
mod utc;
mod view;
mod workspace_commands;
mod write_commands;

use clap::{Parser, Subcommand};
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(name = "compose", version, about = "Compose from the command line")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Combine notes into one PDF or HTML file, or draw one note as an image card.
    Export(export_command::ExportArgs),
    /// List the notes in a folder, in file-tree order.
    Ls(read_commands::LsArgs),
    /// Read a note: rendered in a terminal, its Markdown when piped.
    Read(read_commands::ReadArgs),
    /// Create a note named after its title.
    New(read_commands::NewArgs),
    /// Rename a note or folder.
    Rename(edit_commands::RenameArgs),
    /// Move a note or folder into another folder.
    Mv(edit_commands::MoveArgs),
    /// Copy a note or folder beside itself.
    Cp(edit_commands::CopyArgs),
    /// Move notes or folders to Compose's recoverable trash.
    Trash(edit_commands::TrashArgs),
    /// Replace a note's text with standard input.
    Write(write_commands::WriteArgs),
    /// Create a folder.
    Mkdir(write_commands::MkdirArgs),
    /// List a note's saved versions.
    Versions(history_commands::VersionsArgs),
    /// Bring back a saved version of a note.
    Restore(history_commands::RestoreArgs),
    /// Search the text of a workspace's notes.
    Search(search_commands::SearchArgs),
    /// Rebuild a workspace's index and say what is in it.
    Index(search_commands::IndexArgs),
    /// Capture text as a note, as the quick-note window does.
    Capture(capture_commands::CaptureArgs),
    /// The drafts waiting in the quick-note window.
    #[command(name = "quick-notes", subcommand)]
    QuickNotes(capture_commands::QuickNotesCommand),
    /// Ask an agent about a workspace's notes (read-only), and keep the chat.
    Ask(ask_command::AskArgs),
    /// The conversations the app keeps for a workspace.
    #[command(subcommand)]
    Chat(chat_commands::ChatCommand),
    /// The comment threads on a workspace's notes.
    #[command(subcommand)]
    Comments(comment_commands::CommentsCommand),
    /// The assistants Compose can run: state, models, sign-in, custom agents.
    #[command(subcommand)]
    Agents(agents_commands::AgentsCommand),
    /// Make the starter notes folder (or one you name) and register it as a workspace.
    Init(init_command::InitArgs),
    /// The folders Compose treats as workspaces.
    #[command(subcommand)]
    Workspace(workspace_commands::WorkspaceCommand),
    /// Put `compose` on the PATH, or take it off with --remove.
    #[command(name = "install-command")]
    Install(on_path::InstallCommandArgs),
}

const SUBCOMMANDS: [&str; 23] = [
    "export", "ls", "read", "new", "rename", "mv", "cp", "trash", "write", "mkdir", "versions", "restore",
    "search", "index", "capture", "quick-notes", "workspace", "init", "ask", "chat", "comments", "agents", "install-command",
];

/// Whether this launch is the command line rather than the app: the program was
/// typed by name, or its first argument names a command or asks for help or the
/// version. The app is started by its full path, with no arguments (or ones
/// macOS adds, which start with `-`).
pub fn is_cli_launch(args: &[String]) -> bool {
    if args.first().is_some_and(|program| on_path::typed_by_name(program)) {
        return true;
    }
    args.get(1).is_some_and(|first| {
        SUBCOMMANDS.contains(&first.as_str()) || matches!(first.as_str(), "help" | "--help" | "-h" | "--version" | "-V")
    })
}

/// Run the command named by `args` and return how it ended.
pub fn run(args: Vec<String>) -> ExitCode {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            return ExitCode::from(if error.use_stderr() { 2 } else { 0 });
        }
    };
    match cli.command {
        Command::Export(args) if args.needs_main_loop() => export_on_main_loop(args),
        Command::Export(args) => finish(export_command::run(&args, &no_main_thread()).map(|path| path.display().to_string())),
        Command::Ls(args) => finish(read_commands::ls(&args)),
        Command::Read(args) => finish(read_commands::show(&args)),
        Command::New(args) => finish(read_commands::new_note(&args)),
        Command::Rename(args) => finish(with_profile(|profile| edit_commands::rename(profile, &args))),
        Command::Mv(args) => finish(with_profile(|profile| edit_commands::move_into(profile, &args))),
        Command::Cp(args) => finish(with_profile(|profile| edit_commands::copy(profile, &args))),
        Command::Trash(args) => finish(with_profile(|profile| edit_commands::trash(profile, &args))),
        Command::Write(args) => finish(with_profile(|profile| write_commands::write_from_stdin(profile, &args))),
        Command::Mkdir(args) => finish(with_profile(|profile| write_commands::mkdir(profile, &args))),
        Command::Versions(args) => finish(with_profile(|profile| history_commands::versions(profile, &args))),
        Command::Restore(args) => finish(with_profile(|profile| history_commands::restore(profile, &args))),
        Command::Search(args) => finish(with_profile(|profile| search_commands::search(profile, &args))),
        Command::Index(args) => finish(with_profile(|profile| search_commands::index(profile, &args))),
        Command::Capture(args) => finish(with_profile(|profile| capture_commands::capture_from_args(profile, &args))),
        Command::QuickNotes(command) => finish(with_profile(|profile| capture_commands::quick_notes(profile, &command))),
        Command::Ask(args) => finish(with_profile(|profile| ask_command::ask(profile, &args))),
        Command::Chat(command) => finish(with_profile(|profile| chat_commands::run(profile, &command))),
        Command::Comments(command) => finish(with_profile(|profile| comment_commands::run(profile, &command))),
        Command::Agents(command) => finish(with_profile(|profile| agents_commands::run(profile, &command))),
        Command::Init(args) => finish(with_profile(|profile| init_command::init(profile, &args))),
        Command::Workspace(command) => finish(with_profile(|profile| workspace_commands::run(profile, &command))),
        Command::Install(args) => finish(on_path::run(&args)),
    }
}

fn with_profile(command: impl FnOnce(&profile::Profile) -> Result<String, String>) -> Result<String, String> {
    command(&profile::Profile::open_default()?)
}

fn export_on_main_loop(args: export_command::ExportArgs) -> ! {
    main_loop::run_on_main_loop(move |host| finish_status(export_command::run(&args, &host).map(|path| path.display().to_string())))
}

fn no_main_thread() -> crate::export::main_thread::MainThread {
    crate::export::main_thread::MainThread::new(|_| Err("this command has no main thread".to_owned()))
}

fn finish(result: Result<String, String>) -> ExitCode {
    ExitCode::from(finish_status(result) as u8)
}

fn finish_status(result: Result<String, String>) -> i32 {
    match result {
        Ok(output) => {
            if output.is_empty() {
                return 0;
            }
            match view::pager::print(&mut std::io::stdout(), &output) {
                Ok(()) => 0,
                Err(error) => {
                    eprintln!("compose: could not write the output: {error}");
                    1
                }
            }
        }
        Err(message) => {
            eprintln!("compose: {message}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn a_command_name_or_help_is_the_command_line() {
        assert!(is_cli_launch(&args(&["compose", "export", "notes"])));
        assert!(is_cli_launch(&args(&["compose", "--help"])));
        assert!(is_cli_launch(&args(&["compose", "--version"])));
    }

    #[test]
    fn a_plain_or_system_launch_is_the_app() {
        let app = "/Applications/Compose.app/Contents/MacOS/compose";
        assert!(!is_cli_launch(&args(&[app])));
        assert!(!is_cli_launch(&args(&[app, "-psn_0_12345"])));
        assert!(!is_cli_launch(&args(&[app, "/Users/me/notes/plan.md"])));
        assert!(!is_cli_launch(&args(&[app, "--quick-note"])));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_name_typed_alone_is_the_command_line() {
        assert!(is_cli_launch(&args(&["compose"])));
    }

    #[test]
    fn every_subcommand_is_listed_for_the_launch_check() {
        use clap::CommandFactory;
        let defined: Vec<String> = Cli::command().get_subcommands().map(|sub| sub.get_name().to_owned()).collect();
        for name in SUBCOMMANDS {
            assert!(defined.iter().any(|d| d == name), "{name}");
        }
        assert_eq!(defined.len(), SUBCOMMANDS.len());
    }
}
