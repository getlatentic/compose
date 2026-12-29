//! A text that would otherwise be lost, kept in a new file beside its note:
//! what the user typed and Compose could not save before closing, in `Plan
//! (unsaved changes).md`, then `Plan (unsaved changes) 2.md`; and a file they
//! chose to replace that the history cannot hold, in `Plan (replaced).md`.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use paged_document::PagedDocument;
use tauri::State;

use super::clone::already_exists_or;
use super::duplicate::{split_extension, within_name_limit};
use super::new_note::MAX_NAME_ATTEMPTS;
use super::FileError;
use crate::external::{require_registered, ExternalFilesRegistry};

const UNSAVED: &str = "unsaved changes";
const REPLACED: &str = "replaced";

fn copy_name(name: &str, label: &str, attempt: usize) -> String {
    let (stem, extension) = split_extension(name);
    let number = if attempt <= 1 { String::new() } else { format!(" {attempt}") };
    let end = format!(" ({label}){number}{extension}");
    within_name_limit(stem, &end).to_owned() + &end
}

/// Puts the text of a copy in its new file.
type Fill<'text> = &'text dyn Fn(&mut File) -> std::io::Result<()>;

/// Fills a new file beside `note`, open to the same people. No
/// file already there is touched. The note's folder may be gone, or take no new
/// files: the copy then goes in the nearest one that does, or in the user's own.
fn keep_beside(note: &Path, label: &str, fill: Fill) -> Result<PathBuf, FileError> {
    let name = note
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| FileError::from(format!("{} has no file name", note.display())))?;
    if let Some(drive) = missing_drive(note) {
        return Err(FileError::from(format!("{} is not there", drive.display())));
    }
    let home = home_folder();
    let folders = note.ancestors().skip(1).chain(home.as_deref()).filter(|folder| folder.is_dir());
    let mut failed = FileError::from(format!("no folder is left for {}", note.display()));
    for folder in folders {
        match keep_in(folder, note, name, label, fill) {
            Ok(copy) => return Ok(copy),
            Err(error) => failed = error,
        }
    }
    Err(failed)
}

/// The drive the note is on, when it is not connected. The text waits for it:
/// nobody would look for it in another place.
fn missing_drive(note: &Path) -> Option<PathBuf> {
    let name = note.strip_prefix("/Volumes").ok()?.components().next()?;
    let drive = Path::new("/Volumes").join(name);
    (!drive.exists()).then_some(drive)
}

fn home_folder() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn keep_in(folder: &Path, note: &Path, name: &str, label: &str, fill: Fill) -> Result<PathBuf, FileError> {
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let copy = folder.join(copy_name(name, label, attempt));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(file) => {
                write_copy(file, note, fill).inspect_err(|_| {
                    let _ = std::fs::remove_file(&copy);
                })?;
                return Ok(copy);
            }
            Err(error) => match already_exists_or(error, &copy) {
                FileError::AlreadyExists { .. } => continue,
                error => return Err(error),
            },
        }
    }
    Err(FileError::from(format!("no free name beside {}", note.display())))
}

fn write_copy(mut file: File, note: &Path, fill: Fill) -> std::io::Result<()> {
    if let Ok(metadata) = note.metadata() {
        file.set_permissions(metadata.permissions())?;
    }
    fill(&mut file)?;
    file.sync_all()
}

/// The copies of unsaved text made since Compose started, each with its note.
static UNSAVED_COPIES: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

fn copies() -> MutexGuard<'static, Vec<(PathBuf, PathBuf)>> {
    UNSAVED_COPIES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn holds(file: &Path, content: &str) -> bool {
    std::fs::read(file).is_ok_and(|bytes| bytes == content.as_bytes())
}

/// Keeps what Compose could not save of `note`, even when its file holds the
/// same: a slow save of another text may still end.
pub(crate) fn keep_unsaved(note: &Path, content: &str) -> Result<(), FileError> {
    let copy = keep_beside(note, UNSAVED, &|file| file.write_all(content.as_bytes()))?;
    copies().push((note.to_owned(), copy));
    Ok(())
}

/// The same, for a file too large to hold its text.
pub(crate) fn keep_unsaved_document(path: &Path, document: &PagedDocument) -> Result<(), FileError> {
    keep_beside(path, UNSAVED, &|file| document.write_to(file).map_err(|error| std::io::Error::other(error.to_string()))).map(drop)
}

/// `content` is now in `note`: a copy made because that save was slow to end
/// holds nothing more, and goes.
pub(crate) fn saved(note: &Path, content: &str) {
    let of_note: Vec<PathBuf> =
        copies().iter().filter(|(of, _)| of == note).map(|(_, copy)| copy.clone()).collect();
    for copy in of_note {
        if holds(&copy, content) && std::fs::remove_file(&copy).is_ok() {
            copies().retain(|(_, other)| *other != copy);
        }
    }
}

/// Keeps `text`, which the file at `note` had.
pub(crate) fn keep_replaced_text(note: &Path, text: &[u8]) -> Result<(), FileError> {
    keep_beside(note, REPLACED, &|file| file.write_all(text)).map(drop)
}

#[tauri::command(async)]
pub fn external_keep_unsaved(
    path: String,
    content: String,
    registry: State<'_, ExternalFilesRegistry>,
) -> Result<(), FileError> {
    require_registered(&registry, &path)?;
    keep_unsaved(Path::new(&path), &content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_text_beside_the_note_and_leaves_the_note_alone() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.v2.md");
        std::fs::write(&note, "theirs").expect("note");

        let first = keep_beside(&note, UNSAVED, &|file| file.write_all("mine".as_bytes())).expect("first");
        let second = keep_beside(&note, UNSAVED, &|file| file.write_all("mine again".as_bytes())).expect("second");

        assert_eq!(first.file_name().unwrap(), "Plan.v2 (unsaved changes).md");
        assert_eq!(second.file_name().unwrap(), "Plan.v2 (unsaved changes) 2.md");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "mine again");
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "theirs");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_deleted_folder_does_not_come_back_with_the_text_of_its_note() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::create_dir(dir.path().join("Trips")).expect("folder");
        keep_unsaved(&dir.path().join("Trips/2026/May/Plan.md"), "mine").expect("copy");
        assert_eq!(names(dir.path()), ["Trips"]);
        assert_eq!(names(&dir.path().join("Trips")), ["Plan (unsaved changes).md"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_takes_no_files_has_the_text_go_in_the_one_above() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("dir");
        let locked = dir.path().join("Locked");
        std::fs::create_dir(&locked).expect("folder");
        std::fs::write(locked.join("Plan.md"), "theirs").expect("note");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).expect("mode");
        let kept = keep_unsaved(&locked.join("Plan.md"), "mine");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).expect("mode");
        kept.expect("copy");
        assert_eq!(names(dir.path()), ["Locked", "Plan (unsaved changes).md"]);
    }

    #[test]
    fn the_text_of_a_note_on_a_drive_not_connected_waits_for_it() {
        assert!(keep_unsaved(Path::new("/Volumes/No such drive 7f3a/Plan.md"), "mine").is_err());
    }

    #[test]
    fn a_save_that_ends_after_all_leaves_no_copy_of_its_text() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.md");
        std::fs::write(&note, "before").expect("note");
        keep_unsaved(&note, "mine").expect("copy");
        assert_eq!(names(dir.path()), ["Plan (unsaved changes).md", "Plan.md"]);
        crate::files::write_at(&note, "older mine", None).expect("a save begun before");
        crate::files::write_at(&note, "mine", None).expect("late save");
        assert_eq!(names(dir.path()), ["Plan.md"]);
    }

    #[test]
    fn a_text_typed_back_to_what_the_file_holds_outlives_a_late_save_of_another() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.md");
        std::fs::write(&note, "before").expect("note");
        keep_unsaved(&note, "before").expect("copy");
        crate::files::write_at(&note, "undone", None).expect("late save");
        assert_eq!(std::fs::read_to_string(dir.path().join("Plan (unsaved changes).md")).unwrap(), "before");
    }

    #[test]
    fn a_save_of_another_text_leaves_the_copy() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.md");
        std::fs::write(&note, "before").expect("note");
        keep_unsaved(&note, "mine").expect("copy");
        crate::files::write_at(&note, "older mine", None).expect("late save");
        assert_eq!(names(dir.path()), ["Plan (unsaved changes).md", "Plan.md"]);
    }

    #[test]
    fn a_copy_changed_since_is_left_alone() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.md");
        std::fs::write(&note, "before").expect("note");
        keep_unsaved(&note, "mine").expect("copy");
        std::fs::write(dir.path().join("Plan (unsaved changes).md"), "mine, edited").expect("edited");
        crate::files::write_at(&note, "mine", None).expect("late save");
        assert_eq!(names(dir.path()), ["Plan (unsaved changes).md", "Plan.md"]);
    }

    #[test]
    fn a_note_with_the_longest_name_is_saved_and_has_a_copy() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("é".repeat(126) + ".md");
        crate::files::write_file_atomic(&note, "theirs").expect("saved");
        let copy = keep_beside(&note, UNSAVED, &|file| file.write_all("mine".as_bytes())).expect("copy");
        assert!(copy.to_string_lossy().ends_with("é (unsaved changes).md"));
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "theirs");
    }

    #[cfg(unix)]
    #[test]
    fn a_private_note_has_a_private_copy() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Diary.md");
        std::fs::write(&note, "theirs").expect("note");
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).expect("mode");

        let copy = keep_beside(&note, UNSAVED, &|file| file.write_all("mine".as_bytes())).expect("copy");

        assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
}
