//! Rename that never replaces what is already at the destination. `rename(2)`
//! silently replaces a file, or an empty folder, that holds the new name.

use std::io;
use std::path::Path;

/// Rename `from` to `to`, failing with `AlreadyExists` when `to` is taken.
#[cfg(target_os = "macos")]
pub(crate) fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both pointers are NUL-terminated strings that outlive the call.
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Elsewhere the check and the rename are two steps: a name taken between
/// them is replaced. Compose ships on macOS only.
#[cfg(not(target_os = "macos"))]
pub(crate) fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    std::fs::rename(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn renames_to_a_free_name() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "a").unwrap();

        rename_exclusive(&dir.path().join("a.md"), &dir.path().join("b.md")).unwrap();

        assert_eq!(fs::read_to_string(dir.path().join("b.md")).unwrap(), "a");
    }

    #[test]
    fn keeps_a_file_or_an_empty_folder_that_has_the_name() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "a").unwrap();
        fs::write(dir.path().join("b.md"), "b").unwrap();
        fs::create_dir(dir.path().join("from")).unwrap();
        fs::create_dir(dir.path().join("empty")).unwrap();

        let file = rename_exclusive(&dir.path().join("a.md"), &dir.path().join("b.md")).unwrap_err();
        let folder = rename_exclusive(&dir.path().join("from"), &dir.path().join("empty")).unwrap_err();

        assert_eq!(file.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(folder.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(dir.path().join("b.md")).unwrap(), "b");
        assert!(dir.path().join("from").is_dir());
    }
}
