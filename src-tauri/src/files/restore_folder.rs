//! Putting a deleted folder back where it was.

use tauri::State;

use super::{ensure_vault_metadata, trash, FileError};
use crate::db::MetadataStore;
use crate::live_notes::LiveNotes;
use crate::workspace::WorkspaceRegistry;

/// Move the trashed folder `trashed_name` back to `relative_path`, a name that
/// is still free.
pub(crate) fn restore_folder(
    registry: &WorkspaceRegistry,
    trash_root: &std::path::Path,
    workspace_id: &str,
    relative_path: &str,
    trashed_name: &str,
) -> Result<(), FileError> {
    let destination = registry.resolve_workspace_path(workspace_id, relative_path)?;
    trash::restore_from_trash(trash_root, workspace_id, trashed_name, &destination)
}

#[tauri::command(async)]
pub fn workspace_restore_folder(
    workspace_id: String,
    relative_path: String,
    trashed_name: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<(), FileError> {
    let root = registry.workspace_root(&workspace_id)?;
    ensure_vault_metadata(&metadata, &workspace_id, &root)?;
    let trash_root = metadata.trash_root()?;
    restore_folder(&registry, &trash_root, &workspace_id, &relative_path, &trashed_name)?;
    live.look_at_files();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    struct Fixture {
        workspace: tempfile::TempDir,
        _data: tempfile::TempDir,
        trash: std::path::PathBuf,
        registry: WorkspaceRegistry,
        id: String,
    }

    fn trashed_talks() -> (Fixture, String) {
        let workspace = tempdir().unwrap();
        let data = tempdir().unwrap();
        let registry = WorkspaceRegistry::default();
        let list = registry.add(workspace.path().to_string_lossy().to_string()).unwrap();
        let id = list.workspaces[0].id.clone();
        let metadata = MetadataStore::default();
        metadata.init_from_dir(data.path()).unwrap();
        ensure_vault_metadata(&metadata, &id, workspace.path()).unwrap();
        let trash = metadata.trash_root().unwrap();
        fs::create_dir_all(workspace.path().join("Talks/sub")).unwrap();
        fs::write(workspace.path().join("Talks/a.md"), "one").unwrap();
        fs::write(workspace.path().join("Talks/sub/b.md"), "two").unwrap();
        let name = super::super::delete_folder(&registry, &metadata, &id, "Talks").unwrap();
        (Fixture { workspace, _data: data, trash, registry, id }, name)
    }

    #[test]
    fn brings_back_the_whole_subtree_and_empties_the_trash_entry() {
        let (f, name) = trashed_talks();
        assert!(!f.workspace.path().join("Talks").exists());

        restore_folder(&f.registry, &f.trash, &f.id, "Talks", &name).unwrap();

        let talks = f.workspace.path().join("Talks");
        assert_eq!(fs::read_to_string(talks.join("a.md")).unwrap(), "one");
        assert_eq!(fs::read_to_string(talks.join("sub/b.md")).unwrap(), "two");
        assert!(!f.trash.join(&f.id).join(&name).exists());
    }

    #[test]
    fn recreates_a_parent_folder_that_is_gone_too() {
        let (f, name) = trashed_talks();
        restore_folder(&f.registry, &f.trash, &f.id, "Year/Talks", &name).unwrap();
        assert!(f.workspace.path().join("Year/Talks/a.md").exists());
    }

    #[test]
    fn refuses_a_taken_name_and_leaves_both_folders_alone() {
        let (f, name) = trashed_talks();
        fs::create_dir(f.workspace.path().join("Talks")).unwrap();
        fs::write(f.workspace.path().join("Talks/new.md"), "new").unwrap();

        let error = restore_folder(&f.registry, &f.trash, &f.id, "Talks", &name).unwrap_err();

        assert!(matches!(error, FileError::AlreadyExists { .. }));
        assert_eq!(fs::read_to_string(f.workspace.path().join("Talks/new.md")).unwrap(), "new");
        assert!(&f.trash.join(&f.id).join(&name).join("a.md").exists());
    }

    #[test]
    fn will_not_leave_the_vault_trash() {
        let (f, _) = trashed_talks();
        for name in ["../x", "a/b", "..", ""] {
            let error = restore_folder(&f.registry, &f.trash, &f.id, "Out", name).unwrap_err();
            assert!(matches!(error, FileError::Message { .. }), "{name:?}");
        }
        assert!(!f.workspace.path().join("Out").exists());
    }

    #[test]
    fn says_so_when_the_item_was_already_purged() {
        let (f, _) = trashed_talks();
        let error =
            restore_folder(&f.registry, &f.trash, &f.id, "Talks", "gone-Talks").unwrap_err();
        assert!(matches!(error, FileError::NotFound { .. }));
    }
}
