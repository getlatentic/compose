//! A text that would otherwise be lost, kept in a new file beside its note:
//! what the user typed and Compose could not save before closing, in `Plan
//! (unsaved changes).md`, then `Plan (unsaved changes) 2.md`; and a file they
//! chose to replace that the history cannot hold, in `Plan (replaced).md`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use tauri::State;

use super::clone::already_exists_or;
use super::duplicate::{split_extension, within_name_limit};
use super::new_note::MAX_NAME_ATTEMPTS;
use super::FileError;
use crate::external::{require_registered, ExternalFilesRegistry};
use crate::workspace::WorkspaceRegistry;

const UNSAVED: &str = "unsaved changes";
const REPLACED: &str = "replaced";

fn copy_name(name: &str, label: &str, attempt: usize) -> String {
    let (stem, extension) = split_extension(name);
    let number = if attempt <= 1 { String::new() } else { format!(" {attempt}") };
    let end = format!(" ({label}){number}{extension}");
    within_name_limit(stem, &end).to_owned() + &end
}

/// Writes `content` to a new file beside `note`, open to the same people. No
/// file already there is touched. The note may be gone, and its folder too: the
/// copy then goes in the nearest folder left, and none is made again.
fn keep_beside(note: &Path, label: &str, mut content: impl Read) -> Result<PathBuf, FileError> {
    let name = note
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| FileError::from(format!("{} has no file name", note.display())))?;
    let folder = note
        .ancestors()
        .skip(1)
        .find(|folder| folder.is_dir())
        .ok_or_else(|| FileError::from(format!("no folder is left for {}", note.display())))?;
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let copy = folder.join(copy_name(name, label, attempt));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(mut file) => {
                if let Ok(metadata) = note.metadata() {
                    file.set_permissions(metadata.permissions())?;
                }
                std::io::copy(&mut content, &mut file)?;
                file.sync_all()?;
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
    let copy = keep_beside(note, UNSAVED, content.as_bytes())?;
    copies().push((note.to_owned(), copy));
    Ok(())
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

/// Keeps the file at `note` as it is, for a write about to replace it.
pub(super) fn keep_replaced(note: &Path) -> Result<PathBuf, FileError> {
    keep_beside(note, REPLACED, std::fs::File::open(note)?)
}

/// Keeps `text`, which the file at `note` had.
pub(crate) fn keep_replaced_text(note: &Path, text: &[u8]) -> Result<(), FileError> {
    keep_beside(note, REPLACED, text).map(drop)
}

/// The same for a file no history has, unless `content` is what it holds.
pub(crate) fn keep_replaced_external(file: &Path, content: &str) -> Result<(), FileError> {
    let Ok(metadata) = file.metadata() else { return Ok(()) };
    if metadata.len() == content.len() as u64 && std::fs::read(file)? == content.as_bytes() {
        return Ok(());
    }
    keep_replaced(file).map(drop)
}

#[tauri::command(async)]
pub fn workspace_keep_unsaved(
    workspace_id: String,
    relative_path: String,
    content: String,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<(), FileError> {
    let note = registry.resolve_workspace_path(&workspace_id, &relative_path)?;
    keep_unsaved(&note, &content)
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

        let first = keep_beside(&note, UNSAVED, "mine".as_bytes()).expect("first");
        let second = keep_beside(&note, UNSAVED, "mine again".as_bytes()).expect("second");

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
    fn keeps_a_replaced_file_byte_for_byte() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("Plan.md");
        std::fs::write(&note, b"caf\xe9").expect("note");
        let copy = keep_replaced(&note).expect("copy");
        assert_eq!(copy.file_name().unwrap(), "Plan (replaced).md");
        assert_eq!(std::fs::read(copy).unwrap(), b"caf\xe9");
    }

    #[test]
    fn keeps_a_replaced_external_file_only_when_it_differs() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("Plan.md");
        keep_replaced_external(&file, "mine").expect("no file yet");
        std::fs::write(&file, "mine").expect("same");
        keep_replaced_external(&file, "mine").expect("same");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        std::fs::write(&file, "them").expect("theirs");
        keep_replaced_external(&file, "mine").expect("kept");
        assert_eq!(std::fs::read_to_string(dir.path().join("Plan (replaced).md")).unwrap(), "them");
    }

    #[test]
    fn a_note_with_the_longest_name_is_saved_and_has_a_copy() {
        let dir = tempfile::tempdir().expect("dir");
        let note = dir.path().join("é".repeat(126) + ".md");
        crate::files::write_file_atomic(&note, "theirs").expect("saved");
        let copy = keep_beside(&note, UNSAVED, "mine".as_bytes()).expect("copy");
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

        let copy = keep_beside(&note, UNSAVED, "mine".as_bytes()).expect("copy");

        assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
}
