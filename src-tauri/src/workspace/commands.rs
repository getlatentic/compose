//! What a window asks of the folders the user has. Each window shows folders of
//! its own, which its list has as the shown ones.

use std::path::{Path, PathBuf};
use tauri::{Manager, Runtime, State, WebviewWindow};

use super::{WindowFolders, WorkspaceList, WorkspaceRegistry};
use crate::main_windows::{list_for, show_folders, tell_others, MainWindows, News};

/// Adds the folder to the list, unless it is there, and goes to it in this window.
#[tauri::command(async)]
pub fn workspace_add<R: Runtime>(
    path: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<WorkspaceList, String> {
    let list = registry.add(path)?;
    Ok(go_to_active(&window, list, WindowFolders::switch_to))
}

/// Adds the folder to the list, unless it is there, and to those this window shows.
/// Not one inside another there, or around it: a window would show each of its
/// notes twice, with comments and versions of their own.
#[tauri::command(async)]
pub fn window_add_folder<R: Runtime>(
    path: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
    windows: State<'_, MainWindows>,
) -> Result<WorkspaceList, String> {
    if let Some(shown) = windows.folders_of(window.label()) {
        let roots: Vec<PathBuf> = shown.shown().iter().filter_map(|id| registry.workspace_root(id).ok()).collect();
        refuse_overlap(Path::new(&path), &roots)?;
    }
    let list = registry.add(path)?;
    Ok(go_to_active(&window, list, WindowFolders::add))
}

#[tauri::command(async)]
pub fn workspace_list<R: Runtime>(
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<WorkspaceList, String> {
    Ok(list_for(&window, registry.list()?))
}

/// Takes the folder off the list. Not one that another window shows: its page
/// would lose what is open there.
#[tauri::command(async)]
pub fn workspace_remove<R: Runtime>(
    workspace_id: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
    windows: State<'_, MainWindows>,
) -> Result<WorkspaceList, String> {
    if windows.is_shown_by_another(window.label(), &workspace_id) {
        return Err("This folder is open in another window. Close that window first.".to_owned());
    }
    let list = registry.remove(workspace_id.clone())?;
    if let Some(shown) = windows.folders_of(window.label()).filter(|folders| folders.shown().contains(&workspace_id)) {
        let left = shown.keeping(|id| id != workspace_id);
        if let Some(folders) = left.or_else(|| list.active_workspace_id.as_deref().map(WindowFolders::only)) {
            show_folders(&window, folders);
        }
    }
    tell_others(&window, News::Folders);
    Ok(list_for(&window, list))
}

/// Takes the folder out of this window. It stays on the list, and the only one
/// shown stays in the window.
#[tauri::command(async)]
pub fn window_remove_folder<R: Runtime>(
    workspace_id: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
    windows: State<'_, MainWindows>,
) -> Result<WorkspaceList, String> {
    let shown = windows.folders_of(window.label());
    if let Some(left) = shown.and_then(|folders| folders.keeping(|id| id != workspace_id)) {
        show_folders(&window, left);
        tell_others(&window, News::Folders);
    }
    Ok(list_for(&window, registry.list()?))
}

#[tauri::command(async)]
pub fn workspace_switch<R: Runtime>(
    workspace_id: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<WorkspaceList, String> {
    let list = registry.switch(workspace_id)?;
    Ok(go_to_active(&window, list, WindowFolders::switch_to))
}

fn refuse_overlap(path: &Path, shown: &[PathBuf]) -> Result<(), String> {
    let whole = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let path = whole(path);
    for root in shown.iter().map(|root| whole(root)).filter(|root| root != &path) {
        if path.starts_with(&root) {
            return Err(format!("“{}” is inside “{}”, which this window shows already.", name(&path), name(&root)));
        }
        if root.starts_with(&path) {
            return Err(format!("“{}” has “{}” in it, which this window shows already.", name(&path), name(&root)));
        }
    }
    Ok(())
}

/// `window` shows the active folder of `list`, as `go` has it among the others.
fn go_to_active<R: Runtime>(
    window: &WebviewWindow<R>,
    list: WorkspaceList,
    go: fn(&mut WindowFolders, &str),
) -> WorkspaceList {
    if let Some(active) = &list.active_workspace_id {
        let shown = window.state::<MainWindows>().folders_of(window.label());
        let mut folders = shown.unwrap_or_else(|| WindowFolders::only(active));
        go(&mut folders, active);
        show_folders(window, folders);
    }
    tell_others(window, News::Folders);
    list_for(window, list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_in_or_around_a_shown_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let [notes, inner, beside] = ["Notes", "Notes/Reading", "Notes 2"].map(|name| dir.path().join(name));
        for folder in [&inner, &beside] {
            std::fs::create_dir_all(folder).unwrap();
        }
        assert!(refuse_overlap(&inner, std::slice::from_ref(&notes)).unwrap_err().contains("“Reading” is inside “Notes”"));
        assert!(refuse_overlap(&notes, &[beside.clone(), inner]).unwrap_err().contains("has “Reading” in it"));
        assert_eq!(refuse_overlap(&beside, std::slice::from_ref(&notes)), Ok(()));
        assert_eq!(refuse_overlap(&notes, std::slice::from_ref(&notes)), Ok(()), "the same one is only shown");
    }
}
