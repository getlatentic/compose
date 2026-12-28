//! The `compose` command line.
//!
//! One binary: the app's own executable answers to a subcommand before it
//! starts Tauri. The commands share the app's Rust core (file scan, renderer,
//! PDF engine) and need no window and no running app. See `docs/cli.md`.

#[cfg(target_os = "macos")]
mod administrator;
mod agents_commands;
mod api;
mod app_running;
mod ask_command;
mod capture_commands;
pub(crate) mod chat_commands;
mod chat_prompt;
mod command_link;
pub(crate) mod comment_commands;
mod edit_commands;
mod exit;
pub(crate) mod export_command;
pub(crate) mod gather;
mod groups;
mod help;
mod history_commands;
mod line_diff;
mod init_command;
mod image_export;
mod main_loop;
mod note_order;
pub(crate) mod note_texts;
pub mod on_path;
#[cfg(test)]
mod parity_tests;
pub(crate) mod profile;
mod read_commands;
mod review_commands;
pub(crate) mod search_commands;
mod skill;
mod startup_file;
mod utc;
mod view;
mod workspace_commands;
mod write_commands;

use clap::{Parser, Subcommand};
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(name = "compose", version, about = "Compose from the command line", override_help = help::ROOT, disable_help_subcommand = true)]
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
    /// Replace a note's text.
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
    /// A note: read, write, move, version, export.
    #[command(subcommand)]
    Note(groups::NoteCommand),
    /// A folder of notes.
    #[command(subcommand)]
    Folder(groups::FolderCommand),
    /// The drafts waiting in the quick-note window.
    #[command(name = "draft", alias = "quick-notes", subcommand)]
    Draft(capture_commands::QuickNotesCommand),
    /// Ask an agent about a workspace's notes (read-only), and keep the chat.
    Ask(ask_command::AskArgs),
    /// The conversations the app keeps for a workspace.
    #[command(subcommand)]
    Chat(chat_commands::ChatCommand),
    /// The comment threads on a workspace's notes.
    #[command(name = "comment", alias = "comments", subcommand)]
    Comment(comment_commands::CommentsCommand),
    /// The assistants Compose can run: state, models, sign-in, custom agents.
    #[command(name = "agent", alias = "agents", subcommand)]
    Agent(agents_commands::AgentsCommand),
    /// Make the starter notes folder (or one you name) and register it as a workspace.
    Init(init_command::InitArgs),
    /// The folders Compose treats as workspaces.
    #[command(subcommand)]
    Workspace(workspace_commands::WorkspaceCommand),
    /// Every method, one in full, or call one with JSON.
    #[command(subcommand)]
    Api(api::ApiCommand),
    /// A short guide for coding agents, and the skill that points them to it.
    #[command(subcommand)]
    Skill(skill::SkillCommand),
    /// Help on a command or a topic.
    Help {
        words: Vec<String>,
        /// Every command in full.
        #[arg(long)]
        all: bool,
    },
    /// Put `compose` on the PATH, or take it off with --remove.
    #[command(name = "install-command")]
    Install(on_path::InstallCommandArgs),
}

/// Whether this launch is the command line rather than the app: the program was
/// typed by name, or its first argument names a command or asks for help or the
/// version. The app is started by its full path, with no arguments (or ones
/// macOS adds, which start with `-`).
pub fn is_cli_launch(args: &[String]) -> bool {
    if args.first().is_some_and(|program| on_path::typed_by_name(program)) {
        return true;
    }
    args.get(1).is_some_and(|first| {
        matches!(first.as_str(), "--help" | "-h" | "--version" | "-V") || is_command(first)
    })
}

fn is_command(word: &str) -> bool {
    use clap::CommandFactory;
    Cli::command().find_subcommand(word).is_some()
}

/// Run the command named by `args` and return how it ended.
pub fn run(args: Vec<String>) -> ExitCode {
    // The bare name is a request for the first page, not a mistake.
    if args.len() == 1 {
        return finish(Ok(help::ROOT.trim_end().to_owned()));
    }
    match parse(args) {
        Ok(Command::Api(api::ApiCommand::Call { method, params })) => call(&method, params),
        Ok(command) => dispatch(command, None),
        Err(code) => ExitCode::from(code),
    }
}

/// The command `args` name, or the status to leave with after saying why not.
fn parse(args: Vec<String>) -> Result<Command, u8> {
    use clap::FromArgMatches;
    let parsed = help::command().try_get_matches_from(args).and_then(|matches| Cli::from_arg_matches(&matches));
    parsed.map(|cli| cli.command).map_err(|error| {
        let _ = error.print();
        if error.use_stderr() { exit::USAGE as u8 } else { exit::DONE as u8 }
    })
}

/// `compose api call`: the method's own command, its output as JSON.
fn call(method: &str, params: String) -> ExitCode {
    let line = read_params(params).and_then(|params| api::command_line(method, &params));
    match line {
        Ok(line) => match parse(line) {
            Ok(command) => dispatch(command, api::find(method)),
            Err(code) => ExitCode::from(code),
        },
        Err(message) => finish(Err(message)),
    }
}

fn read_params(params: String) -> Result<String, String> {
    if params != "-" {
        return Ok(params);
    }
    std::io::read_to_string(std::io::stdin()).map_err(|error| format!("could not read standard input: {error}"))
}

/// A resource's verb as the command that does it.
fn canonical(command: Command) -> Command {
    use chat_commands::ChatCommand;
    use groups::{FolderCommand, NoteCommand};
    use workspace_commands::WorkspaceCommand;
    match command {
        Command::Note(note) => match note {
            NoteCommand::Ls(args) => Command::Ls(args),
            NoteCommand::Read(args) => Command::Read(args),
            NoteCommand::New(args) => Command::New(args),
            NoteCommand::Write(args) => Command::Write(args),
            NoteCommand::Capture(args) => Command::Capture(args),
            NoteCommand::Rename(args) => Command::Rename(args),
            NoteCommand::Move(args) => Command::Mv(args),
            NoteCommand::Copy(args) => Command::Cp(args),
            NoteCommand::Trash(args) => Command::Trash(args),
            NoteCommand::Versions(args) => Command::Versions(args),
            NoteCommand::Restore(args) => Command::Restore(args),
            NoteCommand::Export(args) => Command::Export(args),
        },
        Command::Folder(FolderCommand::New(args)) => Command::Mkdir(args),
        Command::Workspace(WorkspaceCommand::Init(args)) => Command::Init(args),
        Command::Workspace(WorkspaceCommand::Search(args)) => Command::Search(args),
        Command::Workspace(WorkspaceCommand::Index(args)) => Command::Index(args),
        Command::Chat(ChatCommand::Ask(args)) => Command::Ask(args),
        other => other,
    }
}

/// Run `command`; `method` is set when `api call` asked, and wants JSON.
fn dispatch(command: Command, method: Option<&'static api::Method>) -> ExitCode {
    let shape = move |result: Result<String, String>| match method {
        Some(method) => result.map(|output| api::as_json(method, output)),
        None => result,
    };
    let result = match canonical(command) {
        // So the agent can be offered PDF export.
        Command::Ask(args) if cfg!(target_os = "macos") => ask_on_main_loop(args, shape),
        Command::Export(args) if args.needs_main_loop() => export_on_main_loop(args, method.is_some(), shape),
        Command::Export(args) => export_command::run(&args, &no_main_thread()).map(|exported| export_output(&exported, method.is_some())),
        Command::Ls(args) => read_commands::ls(&args),
        Command::Read(args) if method.is_some() => read_commands::read(&args),
        Command::Read(args) => read_commands::show(&args),
        Command::New(args) => read_commands::new_note(&args),
        Command::Api(command) => match command {
            api::ApiCommand::List { resource } => api::list(resource.as_deref()),
            api::ApiCommand::Describe { method } => api::describe(&method),
            api::ApiCommand::Call { .. } => Err("`api call` cannot call itself".to_owned()),
        },
        Command::Skill(command) => skill::run(&command),
        Command::Help { words, all } => help::show(&words, all).map(|page| page.trim_end().to_owned()),
        Command::Install(args) => on_path::run(&args),
        other => with_profile(|profile| in_profile(profile, other)),
    };
    finish(shape(result))
}

/// The commands that need the app's profile.
fn in_profile(profile: &profile::Profile, command: Command) -> Result<String, String> {
    match command {
        Command::Rename(args) => edit_commands::rename(profile, &args),
        Command::Mv(args) => edit_commands::move_into(profile, &args),
        Command::Cp(args) => edit_commands::copy(profile, &args),
        Command::Trash(args) => edit_commands::trash(profile, &args),
        Command::Write(args) => write_commands::write(profile, &args),
        Command::Mkdir(args) => write_commands::mkdir(profile, &args),
        Command::Versions(args) => history_commands::versions(profile, &args),
        Command::Restore(args) => history_commands::restore(profile, &args),
        Command::Search(args) => search_commands::search(profile, &args),
        Command::Index(args) => search_commands::index(profile, &args),
        Command::Capture(args) => capture_commands::capture_from_args(profile, &args),
        Command::Draft(command) => capture_commands::quick_notes(profile, &command),
        Command::Ask(args) => ask_command::ask(profile, &args, None),
        Command::Chat(command) => chat_commands::run(profile, &command),
        Command::Comment(command) => comment_commands::run(profile, &command),
        Command::Agent(command) => agents_commands::run(profile, &command),
        Command::Init(args) => init_command::init(profile, &args),
        Command::Workspace(command) => workspace_commands::run(profile, &command),
        _ => Err("this command does not use the profile".to_owned()),
    }
}

fn with_profile(command: impl FnOnce(&profile::Profile) -> Result<String, String>) -> Result<String, String> {
    command(&profile::Profile::open_default()?)
}

fn export_on_main_loop(
    args: export_command::ExportArgs,
    wants_json: bool,
    shape: impl Fn(Result<String, String>) -> Result<String, String> + Send + 'static,
) -> ! {
    main_loop::run_on_main_loop(move |host| {
        finish_status(shape(export_command::run(&args, &host).map(|exported| export_output(&exported, wants_json))))
    })
}

/// The path alone goes to standard output, so a script can use it; what to
/// know about the notes goes to standard error.
fn export_output(exported: &export_command::Exported, wants_json: bool) -> String {
    if wants_json {
        return exported.json();
    }
    for line in exported.remarks.lines() {
        eprintln!("compose: {line}");
    }
    exported.path.display().to_string()
}

fn ask_on_main_loop(args: ask_command::AskArgs, shape: impl Fn(Result<String, String>) -> Result<String, String> + Send + 'static) -> ! {
    main_loop::run_on_main_loop(move |host| {
        finish_status(shape(with_profile(|profile| ask_command::ask(profile, &args, Some(host)))))
    })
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
            exit::failure_code()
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
    fn resources_their_old_names_and_the_index_are_commands() {
        for word in ["note", "api", "skill", "help", "comments", "quick-notes", "agents", "read"] {
            assert!(is_cli_launch(&args(&["/x/compose", word])), "{word}");
        }
    }
}
