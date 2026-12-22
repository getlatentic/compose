//! Long output shown a screen at a time, through `$PAGER` as `git` does it.

use std::io::Write;
use std::process::{Command, Stdio};

/// What `less` is told when `LESS` is not set: leave if the text fits one
/// screen (`F`) and show colours (`R`).
const LESS_DEFAULTS: &str = "FR";
/// The shell's exit status for a command it could not find.
const NOT_FOUND: i32 = 127;

/// Whether the terminal is too plain for colour or for a pager's screen
/// control, as an editor's shell pane can be.
pub fn dumb_terminal() -> bool {
    std::env::var_os("TERM").is_some_and(|term| term == "dumb")
}

/// The pager to run, or none when paging is off or the terminal cannot do it.
fn command(pager: Option<String>, dumb: bool) -> Option<String> {
    if dumb {
        return None;
    }
    let pager = pager.unwrap_or_else(|| "less".to_owned());
    (!matches!(pager.trim(), "" | "cat")).then_some(pager)
}

/// Show `text` through the pager; print it straight when there is none.
pub fn show(text: &str) -> std::io::Result<()> {
    match command(std::env::var("PAGER").ok(), dumb_terminal()) {
        Some(pager) if page(&pager, text)? => Ok(()),
        _ => print(&mut std::io::stdout(), text),
    }
}

/// Write `text` and a newline. A reader that stopped early, as `head` does, is
/// not an error.
pub fn print(out: &mut dyn Write, text: &str) -> std::io::Result<()> {
    match writeln!(out, "{text}").and_then(|()| out.flush()) {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

/// Feed `text` to `pager`; false when it could not be run.
fn page(pager: &str, text: &str) -> std::io::Result<bool> {
    let mut shell = Command::new("sh");
    shell.arg("-c").arg(pager).stdin(Stdio::piped());
    if std::env::var_os("LESS").is_none() {
        shell.env("LESS", LESS_DEFAULTS);
    }
    let mut child = shell.spawn()?;
    // Ctrl-C belongs to the pager; dying under it would leave the terminal in
    // the pager's mode.
    #[cfg(unix)]
    // SAFETY: ignoring a signal installs no handler code.
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
    }
    if let Some(mut input) = child.stdin.take() {
        print(&mut input, text)?;
    }
    Ok(child.wait()?.code() != Some(NOT_FOUND))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn less_unless_the_person_chose_another_or_none() {
        assert_eq!(command(None, false).as_deref(), Some("less"));
        assert_eq!(command(Some("most -s".into()), false).as_deref(), Some("most -s"));
        assert_eq!(command(Some(String::new()), false), None);
        assert_eq!(command(Some("cat".into()), false), None);
        assert_eq!(command(None, true), None, "a dumb terminal cannot page");
    }

    #[test]
    fn a_reader_that_left_is_not_an_error_but_a_full_disk_is() {
        struct Failing(std::io::ErrorKind);
        impl Write for Failing {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(self.0.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        assert!(print(&mut Failing(std::io::ErrorKind::BrokenPipe), "x").is_ok());
        assert!(print(&mut Failing(std::io::ErrorKind::StorageFull), "x").is_err());
    }
}
