//! What a window asks of the folders the user has. Each window shows a folder of
//! its own, which its list has as the active one.

use tauri::{Runtime, State, WebviewWindow};

use super::{WorkspaceList, WorkspaceRegistry};
use crate::main_windows::{list_for, show_folder, tell_others, MainWindows, News};

/// Adds the folder, unless it is there, and shows it in this window.
#[tauri::command(async)]
pub fn workspace_add<R: Runtime>(
    path: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<WorkspaceList, String> {
    let list = registry.add(path)?;
    if let Some(added) = &list.active_workspace_id {
        show_folder(&window, added);
    }
    tell_others(&window, News::Folders);
    Ok(list_for(&window, list))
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
    if windows.folder_of(window.label()) == Some(workspace_id) {
        if let Some(next) = &list.active_workspace_id {
            show_folder(&window, next);
        }
    }
    tell_others(&window, News::Folders);
    Ok(list_for(&window, list))
}

#[tauri::command(async)]
pub fn workspace_switch<R: Runtime>(
    workspace_id: String,
    window: WebviewWindow<R>,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<WorkspaceList, String> {
    let list = registry.switch(workspace_id.clone())?;
    show_folder(&window, &workspace_id);
    tell_others(&window, News::Folders);
    Ok(list_for(&window, list))
}
