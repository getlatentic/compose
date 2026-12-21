//! What a folder holds besides notes, so deleting it can say what else goes.

use std::path::Path;

use tauri::State;
use walkdir::WalkDir;

use super::{is_ignored_segment, FileError};
use crate::workspace::WorkspaceRegistry;

/// Files under `relative_path` that are not notes: images, PDFs and the like.
/// Hidden and tool folders are left out, as the workspace scan leaves them out.
pub(crate) fn count_other_files(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
) -> Result<usize, FileError> {
    let folder = registry.resolve_workspace_path(workspace_id, relative_path)?;
    if !folder.is_dir() {
        return Err(FileError::NotFound {
            message: format!("{relative_path} is not a folder"),
        });
    }
    Ok(count_non_notes(&folder))
}

fn count_non_notes(folder: &Path) -> usize {
    WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| entry.depth() == 0 || !is_ignored_segment(&entry.file_name().to_string_lossy()))
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| !entry.path().to_str().is_some_and(workspace_index::is_markdown_path))
        .count()
}

#[tauri::command(async)]
pub fn workspace_count_other_files(
    workspace_id: String,
    relative_path: String,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<usize, FileError> {
    count_other_files(&registry, &workspace_id, &relative_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    fn workspace() -> (TempDir, WorkspaceRegistry, String) {
        let dir = tempdir().expect("tempdir");
        let registry = WorkspaceRegistry::default();
        let list = registry.add(dir.path().to_string_lossy().to_string()).expect("add");
        let id = list.workspaces[0].id.clone();
        (dir, registry, id)
    }

    fn write(dir: &TempDir, relative: &str) {
        let path = dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn counts_every_file_that_is_not_a_note_at_any_depth() {
        let (dir, registry, id) = workspace();
        write(&dir, "Talks/slides.pdf");
        write(&dir, "Talks/deep/photo.png");
        write(&dir, "Talks/deep/more/data.csv");
        write(&dir, "Talks/intro.md");
        write(&dir, "Talks/deep/notes.markdown");
        write(&dir, "Other/elsewhere.png");

        assert_eq!(count_other_files(&registry, &id, "Talks").unwrap(), 3);
    }

    #[test]
    fn a_folder_of_only_notes_has_no_other_files() {
        let (dir, registry, id) = workspace();
        write(&dir, "Talks/a.md");
        write(&dir, "Talks/sub/b.md");

        assert_eq!(count_other_files(&registry, &id, "Talks").unwrap(), 0);
    }

    #[test]
    fn leaves_out_hidden_files_and_tool_folders() {
        let (dir, registry, id) = workspace();
        write(&dir, "Talks/.DS_Store");
        write(&dir, "Talks/.hidden/secret.png");
        write(&dir, "Talks/node_modules/pkg/index.js");
        write(&dir, "Talks/real.pdf");

        assert_eq!(count_other_files(&registry, &id, "Talks").unwrap(), 1);
    }

    #[test]
    fn refuses_a_path_that_is_not_a_folder() {
        let (dir, registry, id) = workspace();
        write(&dir, "note.md");

        assert!(matches!(
            count_other_files(&registry, &id, "note.md"),
            Err(FileError::NotFound { .. })
        ));
        assert!(count_other_files(&registry, &id, "../escape").is_err());
    }
}
