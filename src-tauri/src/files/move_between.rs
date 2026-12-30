//! Moving a note or a folder from one of the user's folders to another.

use serde::Deserialize;
use std::io;
use std::path::{Path, PathBuf};
use tauri::{Runtime, State, WebviewWindow};

use super::rename_exclusive::rename_exclusive;
use super::{already_exists_as, ensure_vault_metadata, record_as_it_is, FileError};
use crate::db::MetadataStore;
use crate::live_notes::LiveNotes;
use crate::main_windows::moving;
use crate::workspace::WorkspaceRegistry;

/// A note or folder, by the user's folder it is in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePlace {
    pub workspace_id: String,
    pub path: String,
}

#[tauri::command(async)]
pub fn workspace_move_between<R: Runtime>(
    from: FilePlace,
    to: FilePlace,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<(), FileError> {
    let left = registry.resolve_workspace_path(&from.workspace_id, &from.path)?;
    let came = registry.resolve_workspace_path(&to.workspace_id, &to.path)?;
    moving(&window, &left, &came, || live.moving(&left, &came, || move_between(&registry, &metadata, &from, &to)))
}

/// Moves what is at `from` to `to`, a free name in a folder that exists, with
/// its versions and comments.
pub(crate) fn move_between(registry: &WorkspaceRegistry, metadata: &MetadataStore, from: &FilePlace, to: &FilePlace) -> Result<(), FileError> {
    let left = registry.resolve_workspace_path(&from.workspace_id, &from.path)?;
    let came = registry.resolve_workspace_path(&to.workspace_id, &to.path)?;
    let Ok(kind) = std::fs::symlink_metadata(&left) else {
        return Err(FileError::NotFound { message: format!("{} does not exist", from.path) });
    };
    if came.starts_with(&left) {
        return Err(FileError::Message { message: "A folder can't be moved into itself.".to_owned() });
    }
    if !came.parent().is_some_and(Path::is_dir) {
        return Err(FileError::NotFound { message: format!("there is no folder to move {} into", from.path) });
    }
    for place in [from, to] {
        ensure_vault_metadata(metadata, &place.workspace_id, &registry.workspace_root(&place.workspace_id)?)?;
    }
    if !kind.is_dir() {
        record_as_it_is(registry, metadata, &from.workspace_id, &from.path)?;
    }
    let [leaves, comes] = [from, to].map(|place| super::place(registry, &place.workspace_id, &place.path));
    metadata.moving(leaves?, comes?, || relocate(&left, &came).map_err(|error| already_exists_as(error, &to.path)))
}

/// Renames `from` to `to`, never over what is there. The two may be on different
/// disks, where a rename cannot reach.
fn relocate(from: &Path, to: &Path) -> io::Result<()> {
    match rename_exclusive(from, to) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => copy_over(from, to),
        done => done,
    }
}

/// Copies `from` to `to`, whole before it has that name, then removes it. Until
/// the one at `from` is out of the way, a failure leaves it as it was and nothing
/// at `to`.
fn copy_over(from: &Path, to: &Path) -> io::Result<()> {
    if is_locked(from)? {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "It is locked. Unlock it in Finder first."));
    }
    let coming = hidden_beside(to);
    if let Err(error) = copy_whole(from, &coming).and_then(|()| rename_exclusive(&coming, to)) {
        let _ = remove(&coming);
        return Err(error);
    }
    let going = hidden_beside(from);
    if let Err(error) = rename_exclusive(from, &going) {
        let _ = remove(to);
        return Err(error);
    }
    // The move is done: what cannot be removed stays hidden beside where it was.
    let _ = remove(&going);
    Ok(())
}

fn hidden_beside(path: &Path) -> PathBuf {
    path.with_file_name(format!(".compose-moving-{}", uuid::Uuid::new_v4()))
}

/// Everything there is, hidden files and links too: this is a move, not the copy
/// of the notes that an agent works on.
fn copy_whole(from: &Path, to: &Path) -> io::Result<()> {
    let kind = std::fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() {
        return copy_link(from, to);
    }
    if !kind.is_dir() {
        return std::fs::copy(from, to).map(drop);
    }
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        copy_whole(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
}

#[cfg(not(unix))]
fn copy_link(from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, format!("{} is a link, which cannot be moved to another disk", from.display())))
}

/// Removes one side of a copy, with the locked files in it: the other side has
/// them, locked too.
fn remove(path: &Path) -> io::Result<()> {
    let kind = std::fs::symlink_metadata(path)?;
    // Setting a link's flags would set those of the file it leads to.
    if !kind.is_symlink() && is_locked(path)? {
        unlock(path)?;
    }
    if !kind.is_dir() {
        return std::fs::remove_file(path);
    }
    for entry in std::fs::read_dir(path)? {
        remove(&entry?.path())?;
    }
    std::fs::remove_dir(path)
}

/// Whether Finder's "Locked" is on, which keeps a file from being moved.
#[cfg(target_os = "macos")]
fn is_locked(path: &Path) -> io::Result<bool> {
    use std::os::macos::fs::MetadataExt;
    Ok(std::fs::symlink_metadata(path)?.st_flags() & libc::UF_IMMUTABLE != 0)
}

#[cfg(target_os = "macos")]
fn unlock(path: &Path) -> io::Result<()> {
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::ffi::OsStrExt;
    let flags = std::fs::symlink_metadata(path)?.st_flags() & !libc::UF_IMMUTABLE;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: `path` is a string that ends in a zero byte and outlives the call.
    match unsafe { libc::chflags(path.as_ptr(), flags) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(not(target_os = "macos"))]
fn is_locked(_path: &Path) -> io::Result<bool> {
    Ok(false)
}

#[cfg(not(target_os = "macos"))]
fn unlock(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    struct Folders {
        _dir: TempDir,
        registry: WorkspaceRegistry,
        metadata: MetadataStore,
        roots: [std::path::PathBuf; 2],
        ids: [String; 2],
    }

    /// Two folders of the user's, the first with a note, a folder and a hidden file.
    fn folders() -> Folders {
        let dir = tempdir().expect("tempdir");
        let registry = WorkspaceRegistry::default();
        let metadata = MetadataStore::default();
        metadata.init_from_dir(&dir.path().join("data")).expect("metadata");
        let roots = ["one", "two"].map(|name| dir.path().join(name));
        for (path, text) in [("note.md", "# Note"), ("F/in.md", "# In"), ("F/deep/.hidden", "kept")] {
            let path = roots[0].join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fs::create_dir_all(roots[1].join("Sub")).unwrap();
        let ids = roots.clone().map(|root| {
            let list = registry.add(root.to_string_lossy().into_owned()).expect("add");
            let name = root.file_name().unwrap().to_string_lossy().into_owned();
            list.workspaces.iter().find(|workspace| workspace.name == name).expect("added").id.clone()
        });
        Folders { _dir: dir, registry, metadata, roots, ids }
    }

    impl Folders {
        fn go(&self, from: &str, to: &str) -> Result<(), FileError> {
            let place = |at: usize, path: &str| FilePlace { workspace_id: self.ids[at].clone(), path: path.to_owned() };
            move_between(&self.registry, &self.metadata, &place(0, from), &place(1, to))
        }
    }

    #[test]
    fn a_note_goes_to_the_other_folder_with_its_text_kept_as_a_version() {
        let folders = folders();
        folders.go("note.md", "Sub/note.md").expect("move");
        assert_eq!(fs::read_to_string(folders.roots[1].join("Sub/note.md")).unwrap(), "# Note");
        assert!(!folders.roots[0].join("note.md").exists());
        assert_eq!(folders.metadata.list_document_versions(&folders.ids[1], "Sub/note.md", None, 5).unwrap().len(), 1);
    }

    #[test]
    fn every_kind_of_move_is_written_down_until_what_is_kept_has_moved_too() {
        use std::sync::{Arc, Mutex};
        let folders = folders();
        let written = folders.metadata.trash_root().unwrap().with_file_name("moves");
        let heard = Arc::<Mutex<Vec<usize>>>::default();
        let (hears, looked_at) = (Arc::clone(&heard), written.clone());
        folders.metadata.record_document_written(&folders.ids[0], "F/in.md", "# In", 1, 4).expect("record");
        folders.metadata.observe_documents(move |_, change| {
            if !matches!(change, crate::db::DocumentChange::Written(path) if path == "note.md") {
                hears.lock().unwrap().push(fs::read_dir(&looked_at).map_or(0, Iterator::count));
            }
        });
        let (registry, metadata, id) = (&folders.registry, &folders.metadata, &folders.ids[0]);
        crate::files::move_folder::move_folder_and_documents(registry, metadata, id, "F", "G").expect("folder");
        folders.go("G", "G").expect("between");
        crate::files::rename_note(registry, metadata, id, "note.md", "named.md").expect("rename");
        assert_eq!(*heard.lock().unwrap(), [1, 1, 1, 1], "the folder, both sides of the move between, the note");
        assert_eq!(fs::read_dir(written).unwrap().count(), 0);
    }

    #[test]
    fn a_folder_goes_with_everything_in_it() {
        let folders = folders();
        folders.go("F", "F").expect("move");
        assert_eq!(fs::read_to_string(folders.roots[1].join("F/in.md")).unwrap(), "# In");
        assert_eq!(fs::read_to_string(folders.roots[1].join("F/deep/.hidden")).unwrap(), "kept");
        assert!(!folders.roots[0].join("F").exists());
    }

    #[test]
    fn nothing_is_replaced_and_no_folder_is_made_up() {
        let folders = folders();
        fs::write(folders.roots[1].join("note.md"), "theirs").unwrap();
        assert!(matches!(folders.go("note.md", "note.md"), Err(FileError::AlreadyExists { .. })));
        assert!(matches!(folders.go("note.md", "Missing/note.md"), Err(FileError::NotFound { .. })));
        assert!(matches!(folders.go("nowhere.md", "nowhere.md"), Err(FileError::NotFound { .. })));
        assert!(folders.go("note.md", "../note.md").is_err());
        assert_eq!(fs::read_to_string(folders.roots[1].join("note.md")).unwrap(), "theirs");
        assert_eq!(fs::read_to_string(folders.roots[0].join("note.md")).unwrap(), "# Note");
    }

    #[cfg(unix)]
    #[test]
    fn to_another_disk_it_is_copied_whole_and_then_removed() {
        let folders = folders();
        let (from, to) = (folders.roots[0].join("F"), folders.roots[1].join("F"));
        std::os::unix::fs::symlink("in.md", from.join("link.md")).unwrap();
        copy_over(&from, &to).expect("copy");
        assert_eq!(fs::read_to_string(to.join("deep/.hidden")).unwrap(), "kept");
        assert_eq!(fs::read_link(to.join("link.md")).unwrap(), Path::new("in.md"));
        assert!(!from.exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_locked_note_stays_and_one_in_a_folder_goes_with_it() {
        let lock = |path: &Path| {
            assert!(std::process::Command::new("/usr/bin/chflags").arg("uchg").arg(path).status().unwrap().success());
        };
        let folders = folders();
        let [one, two] = &folders.roots;
        lock(&one.join("note.md"));
        assert!(copy_over(&one.join("note.md"), &two.join("note.md")).unwrap_err().to_string().contains("locked"));
        assert!(one.join("note.md").exists());
        assert_eq!(fs::read_dir(two).unwrap().count(), 1, "nothing is left behind");

        lock(&one.join("F/in.md"));
        copy_over(&one.join("F"), &two.join("F")).expect("move");
        assert_eq!(fs::read_to_string(two.join("F/in.md")).unwrap(), "# In");
        assert!(is_locked(&two.join("F/in.md")).unwrap(), "as it was");
        assert_eq!(fs::read_dir(one).unwrap().count(), 1, "only the note is left");
        for locked in [one.join("note.md"), two.join("F/in.md")] {
            unlock(&locked).unwrap();
        }
    }

    #[test]
    fn a_name_taken_on_another_disk_leaves_both_as_they_were() {
        let folders = folders();
        let (from, to) = (folders.roots[0].join("F"), folders.roots[1].join("Sub"));
        assert_eq!(copy_over(&from, &to).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(from.join("in.md").exists());
        assert_eq!(fs::read_dir(&folders.roots[1]).unwrap().count(), 1);
    }
}
