//! A file as its disk has it, which may spell its name another way.
//!
//! A Mac disk holds one file as `Foo.md` and `foo.md`, and opens it by either.

use std::io::ErrorKind;
use std::path::Path;

use super::FileError;
use crate::db::content_hash_file;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundFile {
    /// Its path in the folder, spelled as on the disk.
    pub path: String,
    pub hash: String,
    pub size: u64,
}

/// The file `path` leads to in the folder at `root`, however its name is spelled
/// there, or none where there is no file.
pub(crate) fn find_file(root: &Path, path: &str) -> Result<Option<FoundFile>, FileError> {
    let absolute = root.join(path);
    match std::fs::symlink_metadata(&absolute) {
        Ok(metadata) if metadata.is_file() => Ok(Some(FoundFile {
            path: spelled_on_disk(root, path),
            hash: content_hash_file(&absolute)?,
            size: metadata.len(),
        })),
        Ok(_) => Ok(None),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// `path` as given where a link is on the way: its real place is elsewhere.
fn spelled_on_disk(root: &Path, path: &str) -> String {
    let is_link = |place: &Path| std::fs::symlink_metadata(place).is_ok_and(|metadata| metadata.is_symlink());
    let has_link = Path::new(path).ancestors().filter(|part| !part.as_os_str().is_empty()).any(|part| is_link(&root.join(part)));
    if has_link {
        return path.to_owned();
    }
    let (Ok(real_root), Ok(real)) = (root.canonicalize(), root.join(path).canonicalize()) else {
        return path.to_owned();
    };
    real.strip_prefix(real_root).map_or_else(|_| path.to_owned(), |inside| inside.to_string_lossy().replace('\\', "/"))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_as_the_disk_spells_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Ideas")).unwrap();
        std::fs::write(dir.path().join("Ideas/Cafe\u{301}.md"), "x").unwrap();
        let found = |path: &str| find_file(dir.path(), path).unwrap().map(|file| file.path);
        assert_eq!(found("ideas/caf\u{e9}.md").as_deref(), Some("Ideas/Cafe\u{301}.md"));
        assert_eq!(found("Ideas"), None, "a folder is no file");
        assert_eq!(found("Ideas/other.md"), None);
    }
}
