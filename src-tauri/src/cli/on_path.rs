//! `compose` as a command to type: a link from a folder on the PATH to the
//! program inside the app, made from Settings or `compose install-command`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

const NAME: &str = "compose";
/// On every Mac's default PATH, but usually writable only by an administrator.
const LINK_DIR: &str = "/usr/local/bin";
/// Where the link may be. Homebrew's folder belongs to the person who installed
/// Homebrew, and Homebrew leaves a link to the same app there alone.
const LINK_DIRS: [&str; 2] = [LINK_DIR, "/opt/homebrew/bin"];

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

#[derive(Debug, PartialEq, Eq)]
enum LinkError {
    /// The folder is not ours to write to.
    NeedsAdmin,
    Other(String),
}

impl From<std::io::Error> for LinkError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::PermissionDenied => Self::NeedsAdmin,
            _ => Self::Other(error.to_string()),
        }
    }
}

/// Whether `entry` is a link some copy of Compose made, live or left behind.
fn is_compose_link(entry: &Path) -> bool {
    std::fs::read_link(entry).is_ok_and(|to| to.ends_with("Contents/MacOS/compose"))
}

/// The link that runs `program`, if one of `dirs` holds it.
fn installed_link(dirs: &[PathBuf], program: &Path) -> Option<PathBuf> {
    let program = program.canonicalize().ok()?;
    dirs.iter().map(|dir| dir.join(NAME)).find(|link| link.is_symlink() && link.canonicalize().is_ok_and(|to| to == program))
}

/// Refuse a program that a link could not rely on finding again.
fn check_program(program: &Path) -> Result<(), String> {
    let path = program.to_string_lossy();
    if !path.ends_with(".app/Contents/MacOS/compose") {
        return Err("only the Compose app can install the command".to_owned());
    }
    if path.starts_with("/Volumes/") || path.contains("/AppTranslocation/") {
        return Err("move Compose to Applications first, then install the command".to_owned());
    }
    Ok(())
}

/// Refuse to replace a `compose` that is someone else's.
fn check_free(link: &Path) -> Result<(), String> {
    if link.symlink_metadata().is_ok() && !is_compose_link(link) {
        return Err(format!("{} already exists and is not Compose's; move it away first", link.display()));
    }
    Ok(())
}

#[cfg(unix)]
fn make_link(dir: &Path, program: &Path) -> Result<PathBuf, LinkError> {
    let link = dir.join(NAME);
    check_free(&link).map_err(LinkError::Other)?;
    std::fs::create_dir_all(dir)?;
    if link.is_symlink() {
        std::fs::remove_file(&link)?;
    }
    std::os::unix::fs::symlink(program, &link)?;
    Ok(link)
}

#[cfg(not(unix))]
fn make_link(_: &Path, _: &Path) -> Result<PathBuf, LinkError> {
    Err(LinkError::Other("installing the command is only supported on macOS".to_owned()))
}

/// Make the link in the first of `dirs` that is there and ours to write to.
fn link_without_asking(dirs: &[PathBuf], program: &Path) -> Result<PathBuf, LinkError> {
    for dir in dirs.iter().filter(|dir| dir.is_dir()) {
        match make_link(dir, program) {
            Err(LinkError::NeedsAdmin) => {}
            made_or_refused => return made_or_refused,
        }
    }
    Err(LinkError::NeedsAdmin)
}

/// Remove every Compose link in `dirs`; those that need an administrator are
/// returned.
fn remove_links(dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut locked = Vec::new();
    for link in dirs.iter().map(|dir| dir.join(NAME)).filter(|link| is_compose_link(link)) {
        match std::fs::remove_file(&link).map_err(LinkError::from) {
            Ok(()) => {}
            Err(LinkError::NeedsAdmin) => locked.push(link),
            Err(LinkError::Other(message)) => return Err(format!("{}: {message}", link.display())),
        }
    }
    Ok(locked)
}

/// Put a link to `$1` at `$2`.
const MAKE_LINK: &str = r#"/bin/mkdir -p "${2%/*}" && /bin/ln -sfn "$1" "$2""#;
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

fn link_dirs() -> Vec<PathBuf> {
    LINK_DIRS.iter().map(PathBuf::from).collect()
}

/// Make `compose` runnable by name; returns where the link is.
pub fn install() -> Result<PathBuf, String> {
    let program = this_program()?;
    check_program(&program)?;
    if let Some(link) = installed_link(&link_dirs(), &program) {
        return Ok(link);
    }
    match link_without_asking(&link_dirs(), &program) {
        Ok(link) => Ok(link),
        Err(LinkError::Other(message)) => Err(message),
        Err(LinkError::NeedsAdmin) => {
            let link = Path::new(LINK_DIR).join(NAME);
            check_free(&link)?;
            let prompt = format!("Compose wants to add the \u{201c}{NAME}\u{201d} command to {LINK_DIR}.");
            as_administrator(&prompt, MAKE_LINK, &[program.as_os_str(), link.as_os_str()])?;
            Ok(link)
        }
    }
}

/// Take the command away again.
pub fn remove() -> Result<(), String> {
    let locked = remove_links(&link_dirs())?;
    if locked.is_empty() {
        return Ok(());
    }
    let links: Vec<&OsStr> = locked.iter().map(|link| link.as_os_str()).collect();
    as_administrator(&format!("Compose wants to remove the \u{201c}{NAME}\u{201d} command."), REMOVE_LINKS, &links)
}

/// What Settings shows about the command.
#[derive(Debug, Serialize)]
pub struct CliCommandStatus {
    /// The link that runs this copy of the app, if there is one.
    path: Option<String>,
}

fn status() -> Option<CliCommandStatus> {
    let program = this_program().ok()?;
    check_program(&program).ok()?;
    let path = installed_link(&link_dirs(), &program).map(|link| link.display().to_string());
    Some(CliCommandStatus { path })
}

/// The command's state, or `None` for a copy that cannot install one.
#[tauri::command]
pub fn cli_command_status() -> Option<CliCommandStatus> {
    status()
}

/// Install or remove off the main thread: macOS may be asking for a password.
async fn change(action: fn() -> Result<(), String>) -> Result<Option<CliCommandStatus>, String> {
    tauri::async_runtime::spawn_blocking(action).await.map_err(|error| error.to_string())??;
    Ok(status())
}

#[tauri::command]
pub async fn cli_command_install() -> Result<Option<CliCommandStatus>, String> {
    change(|| install().map(drop)).await
}

#[tauri::command]
pub async fn cli_command_remove() -> Result<Option<CliCommandStatus>, String> {
    change(remove).await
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
    Ok(format!("compose is installed at {}", install()?.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn app(root: &Path, name: &str) -> PathBuf {
        let program = root.join(format!("{name}.app/Contents/MacOS/compose"));
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        program
    }

    #[test]
    fn a_link_is_made_found_replaced_and_removed() {
        let root = tempfile::tempdir().unwrap();
        let (old, new) = (app(root.path(), "Old"), app(root.path(), "New"));
        let bin = root.path().join("bin");
        let dirs = vec![bin.clone()];
        assert_eq!(installed_link(&dirs, &new), None);

        make_link(&bin, &old).unwrap();
        assert_eq!(installed_link(&dirs, &new), None, "a link to another copy is not this one's");
        let link = make_link(&bin, &new).unwrap();
        assert_eq!(installed_link(&dirs, &new), Some(link.clone()));

        assert_eq!(remove_links(&dirs), Ok(Vec::new()));
        assert!(link.symlink_metadata().is_err());
    }

    #[test]
    fn someone_elses_compose_is_never_touched() {
        let root = tempfile::tempdir().unwrap();
        let program = app(root.path(), "Compose");
        let theirs = root.path().join("compose");
        std::fs::write(&theirs, "#!/bin/sh").unwrap();

        assert!(matches!(make_link(root.path(), &program), Err(LinkError::Other(m)) if m.contains("not Compose's")));
        remove_links(&[root.path().to_path_buf()]).unwrap();
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "#!/bin/sh");
    }

    fn locked_folder(root: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let locked = root.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        locked
    }

    #[test]
    fn a_folder_of_the_persons_own_is_used_before_asking_for_an_administrator() {
        let root = tempfile::tempdir().unwrap();
        let program = app(root.path(), "Compose");
        let (locked, own) = (locked_folder(root.path()), root.path().join("homebrew"));
        std::fs::create_dir(&own).unwrap();
        assert_eq!(link_without_asking(&[locked, own.clone()], &program), Ok(own.join(NAME)));
    }

    #[test]
    fn an_administrator_is_asked_only_when_no_folder_can_be_written() {
        let root = tempfile::tempdir().unwrap();
        let program = app(root.path(), "Compose");
        let absent = root.path().join("absent");
        let dirs = [locked_folder(root.path()), absent.clone()];
        assert_eq!(link_without_asking(&dirs, &program), Err(LinkError::NeedsAdmin));
        assert!(!absent.exists(), "a folder nothing looks in is not made");
    }

    #[test]
    fn another_compose_earlier_in_the_folders_stops_the_install() {
        let root = tempfile::tempdir().unwrap();
        let program = app(root.path(), "Compose");
        let (theirs, own) = (root.path().join("theirs"), root.path().join("own"));
        std::fs::create_dir(&theirs).unwrap();
        std::fs::create_dir(&own).unwrap();
        std::fs::write(theirs.join(NAME), "#!/bin/sh").unwrap();
        assert!(matches!(link_without_asking(&[theirs, own], &program), Err(LinkError::Other(_))));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_administrator_makes_the_folder_replaces_an_old_link_and_removes_it() {
        use crate::cli::administrator::tests::run_without_permission;
        let root = tempfile::tempdir().unwrap();
        let (old, new) = (app(root.path(), "Old"), app(root.path(), "It's \"New\" $HOME"));
        let link = root.path().join("not there yet/bin").join(NAME);
        for program in [&old, &new] {
            run_without_permission(MAKE_LINK, &[program.as_os_str(), link.as_os_str()]).unwrap();
            assert_eq!(std::fs::read_link(&link).unwrap(), *program);
        }
        run_without_permission(REMOVE_LINKS, &[link.as_os_str()]).unwrap();
        assert!(link.symlink_metadata().is_err());
        assert!(new.exists());
    }

    #[test]
    fn only_an_app_that_will_stay_put_may_be_linked() {
        assert!(check_program(Path::new("/Applications/Compose.app/Contents/MacOS/compose")).is_ok());
        for program in [
            "/Volumes/Compose/Compose.app/Contents/MacOS/compose",
            "/private/var/folders/x/AppTranslocation/y/d/Compose.app/Contents/MacOS/compose",
            "/Users/me/compose/target/debug/compose",
        ] {
            assert!(check_program(Path::new(program)).is_err(), "{program}");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_name_typed_in_a_shell_differs_from_a_launch_by_path() {
        assert!(typed_by_name("compose"));
        assert!(!typed_by_name("/Applications/Compose.app/Contents/MacOS/compose"));
        assert!(!typed_by_name("target/debug/compose"));
    }
}
