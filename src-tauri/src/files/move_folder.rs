//! Moving a folder, with everything in it, to another place in its workspace.

use tauri::{Runtime, State, WebviewWindow};

use super::rename_exclusive::rename_exclusive;
use super::{already_exists_as, ensure_vault_metadata, place, same_file, FileError};
use crate::db::MetadataStore;
use crate::live_notes::LiveNotes;
use crate::main_windows::moving;
use crate::workspace::WorkspaceRegistry;

/// Move the folder at `from_relative` to `to_relative`, a free name in a
/// folder that exists and is not inside the one that moves.
pub(crate) fn move_folder(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    from_relative: &str,
    to_relative: &str,
) -> Result<(), FileError> {
    let from = registry.resolve_workspace_path(workspace_id, from_relative)?;
    let to = registry.resolve_workspace_path(workspace_id, to_relative)?;
    let is_folder = std::fs::symlink_metadata(&from).is_ok_and(|metadata| metadata.is_dir());
    if !is_folder {
        return Err(FileError::NotFound {
            message: format!("{from_relative} is not a folder"),
        });
    }
    if to.starts_with(&from) {
        return Err(FileError::Message {
            message: "A folder can't be moved into itself.".to_owned(),
        });
    }
    if !to.parent().is_some_and(|parent| parent.is_dir()) {
        return Err(FileError::NotFound {
            message: format!("there is no folder to move {from_relative} into"),
        });
    }
    // Only spelled another way, it is there already, and is itself.
    let moved = if same_file(&from, &to) { std::fs::rename(&from, &to) } else { rename_exclusive(&from, &to) };
    moved.map_err(|error| already_exists_as(error, to_relative))
}

#[tauri::command(async)]
pub fn workspace_move_folder<R: Runtime>(
    workspace_id: String,
    from_relative: String,
    to_relative: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<(), FileError> {
    let from = registry.resolve_workspace_path(&workspace_id, &from_relative)?;
    let to = registry.resolve_workspace_path(&workspace_id, &to_relative)?;
    moving(&window, &from, &to, || live.moving(&from, &to, || move_folder_and_documents(&registry, &metadata, &workspace_id, &from_relative, &to_relative)))
}

/// [`move_folder`], then the metadata of every note inside follows it. Shared
/// by the app's command and the command line.
pub(crate) fn move_folder_and_documents(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    from_relative: &str,
    to_relative: &str,
) -> Result<(), FileError> {
    let root = registry.workspace_root(workspace_id)?;
    ensure_vault_metadata(metadata, workspace_id, &root)?;
    let [from, to] = [from_relative, to_relative].map(|path| place(registry, workspace_id, path));
    metadata.moving(from?, to?, || move_folder(registry, workspace_id, from_relative, to_relative))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    fn workspace() -> (TempDir, WorkspaceRegistry, String) {
        let dir = tempdir().expect("tempdir");
        let registry = WorkspaceRegistry::default();
        let list = registry
            .add(dir.path().to_string_lossy().to_string())
            .expect("add");
        let id = list.workspaces[0].id.clone();
        (dir, registry, id)
    }

    fn write(dir: &TempDir, relative: &str, content: &str) {
        let path = dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(dir: &TempDir, relative: &str) -> String {
        fs::read_to_string(dir.path().join(relative)).unwrap()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_folder_can_be_only_capitalised() {
        let (dir, registry, id) = workspace();
        write(&dir, "projects/plan.md", "# Plan");
        move_folder(&registry, &id, "projects", "Projects").expect("move");
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["Projects"]);
    }

    #[test]
    fn moves_a_folder_with_everything_in_it() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/plan.md", "# Plan");
        write(&dir, "Projects/deep/notes.md", "# Notes");
        fs::create_dir(dir.path().join("Archive")).unwrap();

        move_folder(&registry, &id, "Projects", "Archive/Projects").expect("move");

        assert!(!dir.path().join("Projects").exists());
        assert_eq!(read(&dir, "Archive/Projects/plan.md"), "# Plan");
        assert_eq!(read(&dir, "Archive/Projects/deep/notes.md"), "# Notes");
    }

    #[test]
    fn refuses_a_move_into_the_folder_itself_or_below_it() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/deep/notes.md", "# Notes");

        for to in ["Projects/Projects", "Projects/deep/Projects", "Projects"] {
            let error = move_folder(&registry, &id, "Projects", to).expect_err(to);
            assert!(matches!(error, FileError::Message { .. }), "{to}: {error:?}");
        }
        assert_eq!(read(&dir, "Projects/deep/notes.md"), "# Notes");
    }

    #[test]
    fn a_sibling_whose_name_starts_the_same_is_not_below_it() {
        let (dir, registry, id) = workspace();
        write(&dir, "A/one.md", "# One");
        fs::create_dir(dir.path().join("AB")).unwrap();

        move_folder(&registry, &id, "A", "AB/A").expect("move");

        assert_eq!(read(&dir, "AB/A/one.md"), "# One");
    }

    #[test]
    fn refuses_a_name_that_is_taken_and_overwrites_nothing() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/plan.md", "# Plan");
        write(&dir, "Archive/Projects/kept.md", "# Kept");
        write(&dir, "Files/Projects", "a file");
        fs::create_dir_all(dir.path().join("Empty/Projects")).unwrap();

        for to in ["Archive/Projects", "Files/Projects", "Empty/Projects"] {
            let error = move_folder(&registry, &id, "Projects", to).expect_err(to);
            assert!(matches!(error, FileError::AlreadyExists { .. }), "{to}: {error:?}");
        }
        assert_eq!(read(&dir, "Projects/plan.md"), "# Plan");
        assert_eq!(read(&dir, "Archive/Projects/kept.md"), "# Kept");
        assert_eq!(read(&dir, "Files/Projects"), "a file");
        assert!(dir.path().join("Empty/Projects").is_dir());
    }

    #[test]
    fn refuses_a_destination_folder_that_does_not_exist() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/plan.md", "# Plan");

        let error = move_folder(&registry, &id, "Projects", "Missing/Projects").expect_err("missing");

        assert!(matches!(error, FileError::NotFound { .. }), "{error:?}");
        assert!(!dir.path().join("Missing").exists());
        assert_eq!(read(&dir, "Projects/plan.md"), "# Plan");
    }

    #[test]
    fn refuses_a_note_or_a_missing_folder() {
        let (dir, registry, id) = workspace();
        write(&dir, "note.md", "# Note");
        fs::create_dir(dir.path().join("Archive")).unwrap();

        for from in ["note.md", "Nowhere"] {
            let error = move_folder(&registry, &id, from, "Archive/x").expect_err(from);
            assert!(matches!(error, FileError::NotFound { .. }), "{from}: {error:?}");
        }
    }

    #[test]
    fn refuses_paths_outside_the_workspace() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/plan.md", "# Plan");

        assert!(move_folder(&registry, &id, "Projects", "../Projects").is_err());
        assert!(move_folder(&registry, &id, "..", "Archive").is_err());
        assert!(move_folder(&registry, &id, "", "Archive").is_err());
        assert_eq!(read(&dir, "Projects/plan.md"), "# Plan");
    }
}
