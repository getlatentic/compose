//! The link that runs the app's program as a command: finding, making and
//! removing it.

use std::path::{Path, PathBuf};

pub(super) const NAME: &str = "compose";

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
pub(super) fn is_compose_link(entry: &Path) -> bool {
    std::fs::read_link(entry).is_ok_and(|to| to.ends_with("Contents/MacOS/compose"))
}

/// The link that runs `program`, if one of `dirs` holds it.
pub(super) fn installed_link(dirs: &[PathBuf], program: &Path) -> Option<PathBuf> {
    let program = program.canonicalize().ok()?;
    dirs.iter().map(|dir| dir.join(NAME)).find(|link| link.is_symlink() && link.canonicalize().is_ok_and(|to| to == program))
}

/// Refuse a program that a link could not rely on finding again.
pub(super) fn check_program(program: &Path) -> Result<(), String> {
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

/// Make the link in the first of `shared` that is there and can be written, or
/// else in `own`, which is made if need be.
pub(super) fn link_in_first(shared: &[PathBuf], own: &Path, program: &Path) -> Result<PathBuf, String> {
    for dir in shared.iter().filter(|dir| dir.is_dir()) {
        match make_link(dir, program) {
            Err(LinkError::NeedsAdmin) => check_not_hidden_by(&dir.join(NAME))?,
            Err(LinkError::Other(message)) => return Err(message),
            Ok(link) => return Ok(link),
        }
    }
    make_link(own, program).map_err(|error| match error {
        LinkError::NeedsAdmin => format!("{} cannot be written to", own.display()),
        LinkError::Other(message) => message,
    })
}

/// Refuse when a link that cannot be replaced runs another copy of the app: a
/// terminal would go on finding that one.
fn check_not_hidden_by(locked: &Path) -> Result<(), String> {
    match locked.canonicalize() {
        Ok(other) if is_compose_link(locked) => Err(format!(
            "{} runs another copy of Compose, {}. Take it away with \u{201c}compose install-command --remove\u{201d}, then try again",
            locked.display(),
            other.display(),
        )),
        _ => Ok(()),
    }
}

/// Remove every Compose link in `dirs`; those that need an administrator are
/// returned.
pub(super) fn remove_links(dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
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

#[cfg(all(test, unix))]
pub(super) mod tests {
    use super::*;

    /// A stand-in for the program inside an app called `name`.
    pub fn app(root: &Path, name: &str) -> PathBuf {
        let program = root.join(format!("{name}.app/Contents/MacOS/compose"));
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        program
    }

    fn locked_folder(root: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let locked = root.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        locked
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

    #[test]
    fn a_shared_folder_is_used_when_it_can_be_written_and_the_persons_own_when_not() {
        let root = tempfile::tempdir().unwrap();
        let program = app(root.path(), "Compose");
        let (shared, absent) = (root.path().join("homebrew"), root.path().join("absent"));
        let own = root.path().join("home/.local/bin");
        std::fs::create_dir(&shared).unwrap();
        let dirs = [locked_folder(root.path()), absent.clone(), shared.clone()];

        assert_eq!(link_in_first(&dirs, &own, &program), Ok(shared.join(NAME)));
        assert!(!own.exists());
        assert_eq!(link_in_first(&dirs[..2], &own, &program), Ok(own.join(NAME)));
        assert!(!absent.exists(), "a shared folder is not made");
    }

    #[test]
    fn another_compose_a_terminal_would_find_first_stops_the_install() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = tempfile::tempdir().unwrap();
        let (program, other) = (app(root.path(), "Compose"), app(root.path(), "Other"));
        let (shared, own) = (root.path().join("shared"), root.path().join("own"));
        std::fs::create_dir(&shared).unwrap();
        std::fs::write(shared.join(NAME), "#!/bin/sh").unwrap();
        assert!(link_in_first(std::slice::from_ref(&shared), &own, &program).unwrap_err().contains("not Compose's"));

        std::fs::remove_file(shared.join(NAME)).unwrap();
        symlink(&other, shared.join(NAME)).unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert!(link_in_first(std::slice::from_ref(&shared), &own, &program).unwrap_err().contains("another copy"));

        std::fs::remove_file(&other).unwrap();
        assert_eq!(link_in_first(&[shared], &own, &program), Ok(own.join(NAME)), "a dead link hides nothing");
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
}
