//! The line in a shell's startup file that has a terminal look in a folder for
//! commands.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Where macOS looks before a startup file has its say.
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
/// Prints what a new terminal would have. Tagged, since a startup file may
/// print things of its own.
const QUESTION: &str = r#"printf '\ncompose-path:%s\ncompose-config:%s\n' "$PATH" "${ZDOTDIR:-$HOME}""#;
const PATH_TAG: &str = "compose-path:";
const CONFIG_TAG: &str = "compose-config:";
/// A startup file may start other tools, or wait for an answer it never gets.
const PATIENCE: Duration = Duration::from_secs(5);
const OUTPUT_LIMIT: u64 = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Zsh,
    Bash,
}

/// The person's shell, as a new terminal window would start it.
#[derive(Debug)]
pub struct Shell {
    kind: Kind,
    /// The folders it finds commands in; none when it did not answer.
    path: Vec<PathBuf>,
    /// The folder its startup files are in.
    config: PathBuf,
}

impl Shell {
    /// `None` for a shell whose startup files Compose does not write to.
    pub fn ask(program: &Path, home: &Path) -> Option<Self> {
        let kind = match program.file_name()?.to_str()? {
            "zsh" => Kind::Zsh,
            "bash" => Kind::Bash,
            _ => return None,
        };
        let (path, config) = answer(program, home, PATIENCE).unwrap_or_else(|| (String::new(), home.to_owned()));
        let config = if kind == Kind::Zsh { config } else { home.to_owned() };
        Some(Self { kind, path: std::env::split_paths(&path).collect(), config })
    }

    pub fn finds_commands_in(&self, folder: &Path) -> bool {
        self.path.iter().any(|entry| entry == folder)
    }

    /// The file a line goes in. Bash reads only the first of its three that is
    /// there, so making another would hide the one in use.
    pub fn startup_file(&self) -> PathBuf {
        match self.kind {
            Kind::Zsh => self.config.join(".zshrc"),
            Kind::Bash => [".bash_profile", ".bash_login", ".profile"]
                .iter()
                .map(|name| self.config.join(name))
                .find(|file| file.is_file())
                .unwrap_or_else(|| self.config.join(".bash_profile")),
        }
    }
}

fn start(program: &Path, home: &Path) -> std::io::Result<Child> {
    let mut command = Command::new(program);
    command
        .args(["-l", "-i", "-c", QUESTION])
        .current_dir(home)
        .env("HOME", home)
        .env("PATH", SYSTEM_PATH)
        .env_remove("ZDOTDIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // An interactive shell takes over the terminal it is started from,
        // which would stop `compose install-command`. A session of its own has
        // no terminal.
        // SAFETY: setsid may be called between fork and exec.
        unsafe {
            command.pre_exec(|| if libc::setsid() < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
        }
    }
    command.spawn()
}

/// Stop the shell and what it started, which share its process group.
fn stop(mut child: Child) {
    #[cfg(unix)]
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: the group was made for this child, which is not yet waited for.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The PATH and startup folder of a new terminal running `program`.
fn answer(program: &Path, home: &Path, patience: Duration) -> Option<(String, PathBuf)> {
    let mut child = start(program, home).ok()?;
    let output = child.stdout.take()?.take(OUTPUT_LIMIT);
    let (send, receive) = mpsc::channel();
    // Ends with the answer, or once nothing holds the shell's output open.
    std::thread::spawn(move || {
        let _ = send.send(read_answer(BufReader::new(output)));
    });
    let found = receive.recv_timeout(patience).ok().flatten();
    stop(child);
    found
}

fn read_answer(output: impl BufRead) -> Option<(String, PathBuf)> {
    let mut path = None;
    for line in output.split(b'\n') {
        let line = String::from_utf8_lossy(&line.ok()?).into_owned();
        if let Some(found) = line.strip_prefix(PATH_TAG) {
            path = Some(found.to_owned());
        } else if let Some(config) = line.strip_prefix(CONFIG_TAG) {
            return Some((path?, PathBuf::from(config)));
        }
    }
    None
}

/// The line for `folder`, written the way a shell reads it, such as
/// `$HOME/.local/bin`. The folder goes last, so its other commands do not
/// replace ones the person already uses.
fn line_for(folder: &str) -> String {
    format!("export PATH=\"$PATH:{folder}\" # added by Compose")
}

fn has_line(text: &[u8], line: &str) -> bool {
    text.split(|byte| *byte == b'\n').any(|found| found == line.as_bytes())
}

fn read_if_there(file: &Path) -> std::io::Result<Vec<u8>> {
    match std::fs::read(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read,
    }
}

/// Put the line for `folder` at the end of `file`, unless it is there already.
pub fn add_line(file: &Path, folder: &str) -> std::io::Result<()> {
    let line = line_for(folder);
    let text = read_if_there(file)?;
    if has_line(&text, &line) {
        return Ok(());
    }
    let gap = if text.is_empty() || text.ends_with(b"\n") { "" } else { "\n" };
    // Added in one write to the end: what is there is never rewritten.
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(format!("{gap}{line}\n").as_bytes())
}

/// Take the line for `folder` out of `file` again, and nothing else.
pub fn remove_line(file: &Path, folder: &str) -> Result<(), String> {
    let line = line_for(folder);
    let text = read_if_there(file).map_err(|error| error.to_string())?;
    if !has_line(&text, &line) {
        return Ok(());
    }
    let kept: Vec<&[u8]> = text.split(|byte| *byte == b'\n').filter(|found| *found != line.as_bytes()).collect();
    // Startup files are often links into a folder of settings; the link stays.
    let real = file.canonicalize().map_err(|error| error.to_string())?;
    crate::files::write_file_atomic(&real, kept.join(&b'\n')).map_err(|error| error.to_string())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    const FOLDER: &str = "$HOME/.local/bin";

    fn ask(shell: &str, home: &Path) -> Shell {
        Shell::ask(Path::new(shell), home).unwrap()
    }

    #[test]
    fn a_new_terminal_finds_the_folder_once_the_line_is_added_and_not_after() {
        for shell in ["/bin/zsh", "/bin/bash"] {
            let home = tempfile::tempdir().unwrap();
            let folder = home.path().join(".local/bin");
            let before = ask(shell, home.path());
            assert!(before.finds_commands_in(Path::new("/usr/bin")), "{shell} answers");
            assert!(!before.finds_commands_in(&folder), "{shell}");

            let file = before.startup_file();
            add_line(&file, FOLDER).unwrap();
            assert!(ask(shell, home.path()).finds_commands_in(&folder), "{shell}");

            remove_line(&file, FOLDER).unwrap();
            assert!(!ask(shell, home.path()).finds_commands_in(&folder), "{shell}");
        }
    }

    #[test]
    fn the_folder_comes_after_the_ones_already_used() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".zshrc"), "export PATH=\"/mine:$PATH\"").unwrap();
        add_line(&home.path().join(".zshrc"), FOLDER).unwrap();
        let path = ask("/bin/zsh", home.path()).path;
        assert_eq!(path.first(), Some(&PathBuf::from("/mine")));
        assert_eq!(path.last(), Some(&home.path().join(".local/bin")));
    }

    #[test]
    fn everything_else_in_the_file_and_a_link_to_it_stay() {
        let home = tempfile::tempdir().unwrap();
        let (real, link) = (home.path().join("settings-zshrc"), home.path().join(".zshrc"));
        let before: &[u8] = b"# \xff not UTF-8\r\nalias a=b\n\n";
        std::fs::write(&real, before).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        add_line(&link, FOLDER).unwrap();
        let once = std::fs::read(&real).unwrap();
        assert!(once.starts_with(before) && once.len() > before.len());
        add_line(&link, FOLDER).unwrap();
        assert_eq!(std::fs::read(&real).unwrap(), once, "added once");

        remove_line(&link, FOLDER).unwrap();
        assert_eq!(std::fs::read(&real).unwrap(), before);
        assert!(link.is_symlink());
    }

    #[test]
    fn zsh_settings_kept_in_another_folder_are_found() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir(&config).unwrap();
        std::fs::write(home.path().join(".zshenv"), "ZDOTDIR=$HOME/config").unwrap();
        assert_eq!(ask("/bin/zsh", home.path()).startup_file(), config.join(".zshrc"));
    }

    #[test]
    fn bash_keeps_using_the_file_it_reads_now() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(ask("/bin/bash", home.path()).startup_file(), home.path().join(".bash_profile"));
        std::fs::write(home.path().join(".profile"), "").unwrap();
        assert_eq!(ask("/bin/bash", home.path()).startup_file(), home.path().join(".profile"));
    }

    #[test]
    fn a_startup_file_that_talks_or_leaves_something_running_does_not_get_in_the_way() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".zshrc"), "echo Welcome\nread -r name\nsleep 300 &\n").unwrap();
        let started = std::time::Instant::now();
        assert!(ask("/bin/zsh", home.path()).finds_commands_in(Path::new("/usr/bin")));
        assert!(started.elapsed() < PATIENCE);
    }

    #[test]
    fn a_shell_that_never_answers_is_stopped() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".zshrc"), "sleep 300").unwrap();
        assert_eq!(answer(Path::new("/bin/zsh"), home.path(), Duration::from_millis(300)), None);
    }

    #[test]
    fn a_shell_compose_does_not_know_is_left_to_the_person() {
        assert!(Shell::ask(Path::new("/opt/homebrew/bin/fish"), Path::new("/nowhere")).is_none());
    }
}
