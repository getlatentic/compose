//! `compose` as a command to type: a link from a folder on the PATH to the
//! program inside the app, made from Settings or `compose install-command`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::command_link::{check_program, installed_link, is_compose_link, link_in_first, remove_links, NAME};
use super::startup_file::{self, Shell};

/// Folders a terminal already looks in, used when they can be written. The
/// first is on every Mac's PATH, usually an administrator's; the second belongs
/// to the person who installed Homebrew, which leaves a link to the same app
/// there alone.
const SHARED_DIRS: [&str; 2] = ["/usr/local/bin", "/opt/homebrew/bin"];
/// The folder of the person's own that other command-line installers use too.
const OWN_DIR: &str = ".local/bin";
/// How a startup file names it.
const OWN_DIR_IN_SHELL: &str = "$HOME/.local/bin";

/// Run the program a link points at in this process's place. macOS finds an
/// app's bundle, and so its identity, from the path it was started by, which
/// through a link is outside the app. Returns when there is no link to follow.
#[cfg(target_os = "macos")]
pub fn follow_link() {
    use std::os::unix::process::CommandExt;
    let Ok(started) = std::env::current_exe() else { return };
    if !started.is_symlink() {
        return;
    }
    let Ok(real) = started.canonicalize() else { return };
    // The bare name keeps this a command: see `typed_by_name`.
    let error = std::process::Command::new(real).arg0(NAME).args(std::env::args_os().skip(1)).exec();
    eprintln!("compose: could not start the app's program: {error}");
}

#[cfg(not(target_os = "macos"))]
pub fn follow_link() {}

/// Whether the program was started by typing its name, as a shell does for a
/// command on the PATH. macOS starts an app by its full path. Elsewhere a
/// desktop launcher may use the bare name, so this never holds there.
pub fn typed_by_name(first: &str) -> bool {
    cfg!(target_os = "macos") && !first.is_empty() && !first.contains('/')
}

const REMOVE_LINKS: &str = r#"/bin/rm "$@""#;

#[cfg(target_os = "macos")]
use super::administrator::run as as_administrator;

#[cfg(not(target_os = "macos"))]
fn as_administrator(_: &str, _: &'static str, _: &[&OsStr]) -> Result<(), String> {
    Err("installing the command is only supported on macOS".to_owned())
}

fn this_program() -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .map_err(|error| format!("could not find the app's program: {error}"))
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "could not find your home folder".to_owned())
}

fn shared_dirs() -> Vec<PathBuf> {
    SHARED_DIRS.iter().map(PathBuf::from).collect()
}

/// Every folder Compose may have put the link in.
fn link_dirs(home: &Path) -> Vec<PathBuf> {
    shared_dirs().into_iter().chain([home.join(OWN_DIR)]).collect()
}

/// What it takes for a terminal to find the command where it was put.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum TerminalSetup {
    /// Terminals look there already.
    Ready,
    /// A line in `file` has new terminals look there.
    Added { file: String },
    /// Compose could not add `folder` to the PATH; the person has to.
    ByHand { folder: String },
}

/// Have new terminals of `shell` look in the person's own folder.
fn set_up_terminal(shell: Option<&Shell>, home: &Path) -> TerminalSetup {
    let folder = home.join(OWN_DIR);
    let by_hand = TerminalSetup::ByHand { folder: folder.display().to_string() };
    let Some(shell) = shell else { return by_hand };
    if shell.finds_commands_in(&folder) {
        return TerminalSetup::Ready;
    }
    let file = shell.startup_file();
    match startup_file::add_line(&file, OWN_DIR_IN_SHELL) {
        Ok(()) => TerminalSetup::Added { file: file.display().to_string() },
        Err(_) => by_hand,
    }
}

fn ask_shell(home: &Path) -> Option<Shell> {
    Shell::ask(Path::new(&std::env::var_os("SHELL")?), home)
}

/// Make `compose` runnable by name; returns where the link is.
pub fn install() -> Result<(PathBuf, TerminalSetup), String> {
    let program = this_program()?;
    check_program(&program)?;
    let home = home()?;
    let link = match installed_link(&link_dirs(&home), &program) {
        Some(link) => link,
        None => link_in_first(&shared_dirs(), &home.join(OWN_DIR), &program)?,
    };
    let setup = if link.starts_with(home.join(OWN_DIR)) {
        set_up_terminal(ask_shell(&home).as_ref(), &home)
    } else {
        TerminalSetup::Ready
    };
    Ok((link, setup))
}

/// Whether the person's own folder holds nothing, so that no other command
/// needs the line in the startup file.
fn own_dir_is_empty(home: &Path) -> bool {
    std::fs::read_dir(home.join(OWN_DIR)).is_ok_and(|mut entries| entries.next().is_none())
}

/// Take the command away again.
pub fn remove() -> Result<(), String> {
    let home = home()?;
    let was_in_own_dir = is_compose_link(&home.join(OWN_DIR).join(NAME));
    let locked = remove_links(&link_dirs(&home))?;
    if !locked.is_empty() {
        let links: Vec<&OsStr> = locked.iter().map(|link| link.as_os_str()).collect();
        as_administrator(&format!("Compose wants to remove the \u{201c}{NAME}\u{201d} command."), REMOVE_LINKS, &links)?;
    }
    if was_in_own_dir && own_dir_is_empty(&home) {
        if let Some(shell) = ask_shell(&home) {
            startup_file::remove_line(&shell.startup_file(), OWN_DIR_IN_SHELL)?;
        }
    }
    Ok(())
}

/// What Settings shows about the command.
#[derive(Debug, Serialize)]
pub struct CliCommandStatus {
    /// The link that runs this copy of the app, if there is one.
    path: Option<String>,
    /// Said once, by the install that did it.
    setup: Option<TerminalSetup>,
}

fn status(setup: Option<TerminalSetup>) -> Option<CliCommandStatus> {
    let program = this_program().ok()?;
    check_program(&program).ok()?;
    let path = installed_link(&link_dirs(&home().ok()?), &program).map(|link| link.display().to_string());
    Some(CliCommandStatus { path, setup })
}

/// The command's state, or `None` for a copy that cannot install one.
#[tauri::command]
pub fn cli_command_status() -> Option<CliCommandStatus> {
    status(None)
}

/// Install or remove off the main thread: a shell or a person may be slow to
/// answer.
async fn change(
    action: fn() -> Result<Option<TerminalSetup>, String>,
) -> Result<Option<CliCommandStatus>, String> {
    let setup = tauri::async_runtime::spawn_blocking(action).await.map_err(|error| error.to_string())??;
    Ok(status(setup))
}

#[tauri::command]
pub async fn cli_command_install() -> Result<Option<CliCommandStatus>, String> {
    change(|| install().map(|(_, setup)| Some(setup))).await
}

#[tauri::command]
pub async fn cli_command_remove() -> Result<Option<CliCommandStatus>, String> {
    change(|| remove().map(|()| None)).await
}

#[derive(Debug, clap::Args)]
pub struct InstallCommandArgs {
    /// Take the command off the PATH instead.
    #[arg(long)]
    pub remove: bool,
}

/// `compose install-command`.
pub fn run(args: &InstallCommandArgs) -> Result<String, String> {
    if args.remove {
        remove()?;
        return Ok("removed the compose command".to_owned());
    }
    let (link, setup) = install()?;
    let next = match setup {
        TerminalSetup::Ready => String::new(),
        TerminalSetup::Added { file } => format!("\nopen a new terminal to use it: its folder was added to your PATH in {file}"),
        TerminalSetup::ByHand { folder } => format!("\nadd {folder} to your PATH to use it"),
    };
    Ok(format!("compose is installed at {}{next}", link.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn a_terminal_is_set_up_once_and_one_compose_does_not_know_is_left_to_the_person() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path();
        let ask = || Shell::ask(Path::new("/bin/zsh"), home);
        let file = home.join(".zshrc").display().to_string();
        assert_eq!(set_up_terminal(ask().as_ref(), home), TerminalSetup::Added { file });
        assert_eq!(set_up_terminal(ask().as_ref(), home), TerminalSetup::Ready);
        let folder = home.join(OWN_DIR).display().to_string();
        assert_eq!(set_up_terminal(None, home), TerminalSetup::ByHand { folder });
    }

    #[test]
    fn settings_reads_the_setup_by_its_kind() {
        let added = serde_json::to_value(TerminalSetup::Added { file: "/f".to_owned() }).unwrap();
        assert_eq!(added, serde_json::json!({ "kind": "added", "file": "/f" }));
        let by_hand = serde_json::to_value(TerminalSetup::ByHand { folder: "/b".to_owned() }).unwrap();
        assert_eq!(by_hand, serde_json::json!({ "kind": "byHand", "folder": "/b" }));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_administrator_removes_every_link_given_and_nothing_else() {
        use crate::cli::administrator::tests::run_without_permission;
        use crate::cli::command_link::tests::app;
        let root = tempfile::tempdir().unwrap();
        let program = app(root.path(), "It's \"New\" $HOME");
        let links = ["one", "two $x"].map(|dir| link_in_first(&[], &root.path().join(dir), &program).unwrap());
        run_without_permission(REMOVE_LINKS, &[links[0].as_os_str(), links[1].as_os_str()]).unwrap();
        assert!(links.iter().all(|link| link.symlink_metadata().is_err()));
        assert!(program.exists());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_name_typed_in_a_shell_differs_from_a_launch_by_path() {
        assert!(typed_by_name("compose"));
        assert!(!typed_by_name("/Applications/Compose.app/Contents/MacOS/compose"));
        assert!(!typed_by_name("target/debug/compose"));
    }
}
