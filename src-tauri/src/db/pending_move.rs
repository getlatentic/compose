//! A file and what is kept of it go one after the other. Each move is written
//! down before the file goes, so that the next launch ends one that a quit or a
//! crash cut in two.

use super::MetadataStore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A note or folder in one of the user's folders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub workspace_id: String,
    pub path: String,
    /// The same, on the disk.
    pub file: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingMove {
    from: Place,
    to: Place,
}

/// What to do with a move whose file is still where it was.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unbegun {
    Forget,
    /// Another thread, or the other of the app and the command line, may be about
    /// to move it.
    Keep,
}

/// How far a move had come.
#[derive(Debug, PartialEq, Eq)]
enum Left {
    /// The file is still where it was, and so is what is kept of it.
    NotMoved,
    Moved,
    /// Neither place has it: its disk may be away.
    Unknown,
}

impl MetadataStore {
    /// Runs `relocate`, which moves the note or folder, then moves its versions
    /// and comments.
    pub(crate) fn moving<E: From<String>>(&self, from: Place, to: Place, relocate: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
        // This one may start where one that failed late has ended.
        self.end_moved(Unbegun::Keep)?;
        let pending = PendingMove { from, to };
        let written = self.write_down(&pending)?;
        if let Err(error) = relocate() {
            forget(&written);
            return Err(error);
        }
        self.move_what_is_kept(&pending)?;
        forget(&written);
        Ok(())
    }

    /// To be called at launch, before anything looks for the notes there are.
    pub fn end_pending_moves(&self) -> Result<(), String> {
        self.end_moved(Unbegun::Forget)
    }

    /// Ends each move whose file has gone to its new place.
    pub(crate) fn end_moved(&self, unbegun: Unbegun) -> Result<(), String> {
        let folder = self.pending_moves()?;
        let written = match std::fs::read_dir(&folder) {
            Ok(entries) => entries.flatten().map(|entry| entry.path()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("could not look for moves to end: {error}")),
        };
        for written in written {
            if let Err(error) = self.end_move(&written, unbegun) {
                eprintln!("moving: {} stays for the next launch: {error}", written.display());
            }
        }
        Ok(())
    }

    fn end_move(&self, written: &Path, unbegun: Unbegun) -> Result<(), String> {
        let text = match std::fs::read(written) {
            // Its own thread ended it meanwhile.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            read => read.map_err(|error| error.to_string())?,
        };
        // One half written was not followed by a move yet.
        let pending = serde_json::from_slice::<PendingMove>(&text).ok();
        match pending.as_ref().map_or(Left::NotMoved, |pending| how_far(&pending.from.file, &pending.to.file)) {
            Left::Unknown => return Ok(()),
            Left::NotMoved if unbegun == Unbegun::Keep => return Ok(()),
            Left::NotMoved => {}
            Left::Moved => pending.iter().try_for_each(|pending| self.move_what_is_kept(pending))?,
        }
        forget(written);
        Ok(())
    }

    /// Does nothing where it was done.
    fn move_what_is_kept(&self, PendingMove { from, to }: &PendingMove) -> Result<(), String> {
        if from.workspace_id != to.workspace_id {
            self.move_documents_between(&from.workspace_id, &from.path, &to.workspace_id, &to.path)
        } else if to.file.is_dir() {
            self.rename_folder_documents(&from.workspace_id, &from.path, &to.path)
        } else {
            self.rename_document(&from.workspace_id, &from.path, &to.path)
        }
    }

    fn write_down(&self, pending: &PendingMove) -> Result<PathBuf, String> {
        let failed = |error: std::io::Error| format!("could not start the move: {error}");
        let folder = self.pending_moves()?;
        std::fs::create_dir_all(&folder).map_err(failed)?;
        let written = folder.join(format!("{}.json", uuid::Uuid::new_v4()));
        let text = serde_json::to_vec(pending).map_err(|error| error.to_string())?;
        std::fs::write(&written, text).map_err(failed)?;
        Ok(written)
    }

    fn pending_moves(&self) -> Result<PathBuf, String> {
        Ok(self.paths()?.vaults_dir.with_file_name("moves"))
    }
}

fn forget(written: &Path) {
    // One that stays does nothing at the next launch.
    let _ = std::fs::remove_file(written);
}

fn how_far(from: &Path, to: &Path) -> Left {
    let is_there = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    match (is_there(from), is_there(to)) {
        // Two spellings of one name lead to one file, which has one of them.
        (true, true) if is_one_file(from, to) && has_that_name(to) => Left::Moved,
        (true, _) => Left::NotMoved,
        (false, true) => Left::Moved,
        (false, false) => Left::Unknown,
    }
}

fn is_one_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn has_that_name(path: &Path) -> bool {
    let Some(folder) = path.parent() else { return false };
    std::fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|entry| Some(entry.file_name().as_os_str()) == path.file_name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    struct Disk {
        dir: TempDir,
        store: MetadataStore,
    }

    /// Two of the user's folders, "a" and "b".
    fn disk() -> Disk {
        let dir = tempdir().expect("tempdir");
        let store = MetadataStore::default();
        store.init_from_dir(&dir.path().join("data")).expect("metadata");
        for vault in ["a", "b"] {
            fs::create_dir(dir.path().join(vault)).unwrap();
            store.ensure_vault(vault, vault, &dir.path().join(vault)).expect("vault");
        }
        Disk { dir, store }
    }

    impl Disk {
        fn place(&self, vault: &str, path: &str) -> Place {
            Place { workspace_id: vault.to_owned(), path: path.to_owned(), file: self.dir.path().join(vault).join(path) }
        }

        fn write(&self, place: &Place) {
            fs::create_dir_all(place.file.parent().unwrap()).unwrap();
            fs::write(&place.file, "x").unwrap();
            self.store.record_document_written(&place.workspace_id, &place.path, "x", 1, 1).expect("record");
        }

        /// Compose ends once the file has moved, and starts again.
        fn quit_after(&self, from: &Place, to: &Place, relocate: impl FnOnce()) {
            self.store.write_down(&PendingMove { from: from.clone(), to: to.clone() }).unwrap();
            relocate();
            self.store.end_pending_moves().expect("end");
        }

        fn versions(&self, place: &Place) -> usize {
            self.store.list_document_versions(&place.workspace_id, &place.path, None, 9).expect("versions").len()
        }

        fn pending(&self) -> usize {
            fs::read_dir(self.dir.path().join("data/moves")).map_or(0, Iterator::count)
        }
    }

    #[test]
    fn a_move_cut_in_two_is_ended_at_the_next_launch() {
        for (left, came) in [(("a", "one.md"), ("b", "two.md")), (("a", "one.md"), ("a", "two.md")), (("a", "one.md"), ("a", "One.md"))] {
            let disk = disk();
            let (from, to) = (disk.place(left.0, left.1), disk.place(came.0, came.1));
            disk.write(&from);
            disk.quit_after(&from, &to, || fs::rename(&from.file, &to.file).unwrap());
            assert_eq!((disk.versions(&from), disk.versions(&to), disk.pending()), (0, 1, 0), "{to:?}");
        }
    }

    #[test]
    fn so_is_that_of_a_folder() {
        for vault in ["a", "b"] {
            let disk = disk();
            let (from, to) = (disk.place("a", "F"), disk.place(vault, "G"));
            disk.write(&disk.place("a", "F/in.md"));
            disk.quit_after(&from, &to, || fs::rename(&from.file, &to.file).unwrap());
            assert_eq!((disk.versions(&disk.place("a", "F/in.md")), disk.versions(&disk.place(vault, "G/in.md"))), (0, 1));
        }
    }

    #[test]
    fn one_that_had_not_begun_changes_nothing() {
        for came in [("b", "two.md"), ("a", "One.md")] {
            let disk = disk();
            let (from, to) = (disk.place("a", "one.md"), disk.place(came.0, came.1));
            disk.write(&from);
            disk.quit_after(&from, &to, || {});
            assert_eq!((disk.versions(&from), disk.versions(&to), disk.pending()), (1, 0, 0));
        }
    }

    #[test]
    fn one_on_a_disk_that_is_away_waits_for_it() {
        let disk = disk();
        let (from, to) = (disk.place("a", "one.md"), disk.place("b", "one.md"));
        disk.write(&from);
        let away = disk.dir.path().join("away");
        disk.quit_after(&from, &to, || fs::rename(&from.file, &away).unwrap());
        assert_eq!((disk.versions(&from), disk.pending()), (1, 1));
        fs::rename(&away, &to.file).unwrap();
        disk.store.end_pending_moves().expect("end");
        assert_eq!((disk.versions(&from), disk.versions(&to), disk.pending()), (0, 1, 0));
    }

    #[test]
    fn one_that_failed_or_is_done_leaves_nothing_to_end() {
        let disk = disk();
        let (from, to) = (disk.place("a", "one.md"), disk.place("b", "one.md"));
        disk.write(&from);
        assert_eq!(disk.store.moving(from.clone(), to.clone(), || Err("no".to_owned())), Err("no".to_owned()));
        assert_eq!((disk.versions(&from), disk.pending()), (1, 0));
        disk.store.moving(from.clone(), to.clone(), || fs::rename(&from.file, &to.file).map_err(|error| error.to_string())).expect("move");
        assert_eq!((disk.versions(&to), disk.pending()), (1, 0));
    }

    #[test]
    fn a_later_move_starts_from_where_the_cut_one_ended() {
        let disk = disk();
        let [one, two, three] = ["one.md", "two.md", "three.md"].map(|path| disk.place("a", path));
        disk.write(&one);
        disk.store.write_down(&PendingMove { from: one.clone(), to: two.clone() }).unwrap();
        fs::rename(&one.file, &two.file).unwrap();
        disk.store.moving(two.clone(), three.clone(), || fs::rename(&two.file, &three.file).map_err(|error| error.to_string())).expect("move");
        assert_eq!((disk.versions(&three), disk.pending()), (1, 0));
    }

    #[test]
    fn one_that_another_is_about_to_make_is_left_to_it() {
        let disk = disk();
        let (from, to) = (disk.place("a", "one.md"), disk.place("a", "two.md"));
        disk.write(&from);
        disk.store.write_down(&PendingMove { from, to }).unwrap();
        disk.store.end_moved(Unbegun::Keep).expect("end");
        assert_eq!(disk.pending(), 1);
    }

    #[test]
    fn one_written_by_half_is_forgotten() {
        let disk = disk();
        fs::create_dir_all(disk.dir.path().join("data/moves")).unwrap();
        fs::write(disk.dir.path().join("data/moves/x.json"), "{\"from\":").unwrap();
        disk.store.end_pending_moves().expect("end");
        assert_eq!(disk.pending(), 0);
    }
}
