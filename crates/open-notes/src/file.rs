//! A note's file: putting a new text in it, and getting out the one it had.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The longest file name macOS and Linux take, in bytes.
const LONGEST_NAME: usize = 255;
pub(crate) const BESIDE: &str = ".compose-";

/// Puts `text` in the file at `note` and gives what the file had at that very
/// moment, which another program may have written since it was last read.
/// `None` when that cannot be read: it stays beside the note, where
/// [`take_leftovers`](crate::take_leftovers) finds it.
/// Fails with `NotFound`, and makes no file, when there is none.
pub(crate) fn replace(note: &Path, text: &str) -> io::Result<Option<Vec<u8>>> {
    let permissions = fs::metadata(note)?.permissions();
    let beside = path_beside(note)?;
    if let Err(error) = write_new(&beside, text, Some(permissions)).and_then(|()| swap(&beside, note)) {
        // It has our own text, which the caller has too.
        let _ = fs::remove_file(&beside);
        return Err(error);
    }
    let Ok(replaced) = fs::read(&beside) else { return Ok(None) };
    // One that stays is found as a leftover.
    let _ = fs::remove_file(&beside);
    Ok(Some(replaced))
}

/// Makes the file at `note`, and its folder, for a note whose file is gone.
/// Fails with `AlreadyExists` when it came back.
pub(crate) fn create(note: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = note.parent() {
        fs::create_dir_all(folder)?;
    }
    write_new(note, text, None)
}

fn write_new(path: &Path, text: &str, permissions: Option<fs::Permissions>) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    // Open to the same people before it holds anything.
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    file.write_all(text.as_bytes())?;
    File::sync_data(&file)
}

/// `.Plan.md.compose-123`, with the name cut where it would be too long.
fn path_beside(note: &Path) -> io::Result<PathBuf> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
    let end = format!("{BESIDE}{now}");
    let name = note.file_name().and_then(|name| name.to_str()).ok_or(io::ErrorKind::InvalidInput)?;
    let mut length = name.len().min(LONGEST_NAME - 1 - end.len());
    while !name.is_char_boundary(length) {
        length -= 1;
    }
    let beside: OsString = format!(".{}{end}", &name[..length]).into();
    Ok(note.with_file_name(beside))
}

/// Gives each of two files the other's name, in one step where the drive can.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn swap(beside: &Path, note: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let from = CString::new(beside.as_os_str().as_bytes())?;
    let to = CString::new(note.as_os_str().as_bytes())?;
    if exchange(&from, &to) == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ENOTSUP | libc::EINVAL | libc::ENOSYS) => swap_in_steps(beside, note),
        _ => Err(error),
    }
}

#[cfg(target_os = "macos")]
fn exchange(from: &std::ffi::CStr, to: &std::ffi::CStr) -> libc::c_int {
    // SAFETY: both pointers are NUL-terminated strings that outlive the call.
    unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) }
}

#[cfg(target_os = "linux")]
fn exchange(from: &std::ffi::CStr, to: &std::ffi::CStr) -> libc::c_int {
    // SAFETY: both pointers are NUL-terminated strings that outlive the call.
    unsafe { libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), libc::RENAME_EXCHANGE) }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn swap(beside: &Path, note: &Path) -> io::Result<()> {
    swap_in_steps(beside, note)
}

/// Some network drives cannot swap. A write by another program between the
/// first step and the last is lost. Both texts are on the disk at every step.
fn swap_in_steps(beside: &Path, note: &Path) -> io::Result<()> {
    let old = path_beside(note)?;
    fs::copy(note, &old).and_then(|_| fs::rename(beside, note)).inspect_err(|_| {
        let _ = fs::remove_file(&old);
    })?;
    fs::rename(old, beside)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> =
            fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn gives_the_text_it_takes_the_place_of() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("Ìwé.md");
        fs::write(&note, "old").unwrap();
        assert_eq!(replace(&note, "new").unwrap().unwrap(), b"old");
        assert_eq!(fs::read_to_string(&note).unwrap(), "new");
        assert_eq!(names(dir.path()), ["Ìwé.md"]);
    }

    #[test]
    fn does_the_same_where_files_cannot_be_swapped() {
        let dir = tempfile::tempdir().unwrap();
        let (note, beside) = (dir.path().join("a.md"), dir.path().join("b"));
        fs::write(&note, "old").unwrap();
        fs::write(&beside, "new").unwrap();
        swap_in_steps(&beside, &note).unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "new");
        assert_eq!(fs::read_to_string(&beside).unwrap(), "old");
    }

    #[cfg(unix)]
    #[test]
    fn leaves_what_it_cannot_read_beside_the_note() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("a.md");
        fs::write(&note, "theirs").unwrap();
        fs::set_permissions(&note, fs::Permissions::from_mode(0o200)).unwrap();
        assert_eq!(replace(&note, "mine").unwrap(), None);
        let left = names(dir.path()).into_iter().find(|name| name.contains(BESIDE)).unwrap();
        for (path, text) in [(dir.path().join(left), "theirs"), (note, "mine")] {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(fs::read_to_string(path).unwrap(), text);
        }
    }

    #[test]
    fn makes_no_file_for_a_note_that_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let error = replace(&dir.path().join("a.md"), "new").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(names(dir.path()), [""; 0]);
    }

    #[test]
    fn a_name_as_long_as_can_be_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("ẹ".repeat(84) + ".md");
        fs::write(&note, "old").unwrap();
        assert_eq!(replace(&note, "new").unwrap().unwrap(), b"old");
    }

    #[cfg(unix)]
    #[test]
    fn keeps_who_may_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("a.md");
        fs::write(&note, "old").unwrap();
        fs::set_permissions(&note, fs::Permissions::from_mode(0o600)).unwrap();
        replace(&note, "new").unwrap();
        assert_eq!(fs::metadata(&note).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn create_does_not_replace_a_file_that_came_back() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("folder/a.md");
        create(&note, "first").unwrap();
        assert_eq!(create(&note, "second").unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&note).unwrap(), "first");
    }
}
