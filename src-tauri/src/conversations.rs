//! What a window asks of the conversations. One is open in one window at a time:
//! its reply is written there, and a second window saving its own copy of it
//! would undo that.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use tauri::{Manager, Runtime, State, WebviewWindow};

use crate::db::{ConversationMessageRecord, ConversationSnapshot, ConversationSummary, MetadataStore};
use crate::main_window::bring_forward;
use crate::main_windows::{tell, tell_others, News};

/// The conversation each window has open in each folder.
#[derive(Default)]
pub struct OpenConversations(Mutex<HashMap<(String, String), String>>);

impl OpenConversations {
    fn open(&self) -> MutexGuard<'_, HashMap<(String, String), String>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The window opens it, and leaves the one it had in this folder. The label
    /// of the window that has it already, when that is another.
    fn take(&self, label: &str, workspace_id: &str, conversation_id: &str) -> Result<(), String> {
        let mut open = self.open();
        let holder = open.iter().find(|((_, workspace), conversation)| workspace == workspace_id && *conversation == conversation_id);
        if let Some(((holder, _), _)) = holder.filter(|((holder, _), _)| holder != label) {
            return Err(holder.clone());
        }
        open.insert((label.to_owned(), workspace_id.to_owned()), conversation_id.to_owned());
        Ok(())
    }

    fn leave(&self, label: &str, workspace_id: &str) {
        self.open().remove(&(label.to_owned(), workspace_id.to_owned()));
    }

    /// The window closed, or its page starts anew.
    pub fn window_left(&self, label: &str) {
        self.open().retain(|(holder, _), _| holder != label);
    }

    fn taken_by_others(&self, label: &str, workspace_id: &str) -> Vec<String> {
        let open = self.open();
        let others = open.iter().filter(|((holder, workspace), _)| holder != label && workspace == workspace_id);
        others.map(|(_, conversation)| conversation.clone()).collect()
    }
}

/// What is done to a conversation another window has would undo what is written
/// there.
fn only_here<R: Runtime>(window: &WebviewWindow<R>, open: &OpenConversations, workspace_id: &str, conversation_id: &str) -> Result<(), String> {
    if open.taken_by_others(window.label(), workspace_id).iter().any(|taken| taken == conversation_id) {
        return Err("This conversation is open in another window. Close it there first.".to_owned());
    }
    Ok(())
}

fn changed<R: Runtime>(window: &WebviewWindow<R>, workspace_id: String) {
    tell_others(window, News::Conversations { workspace_id });
}

#[tauri::command(async)]
pub fn conversation_list(
    workspace_id: String,
    include_archived: bool,
    store: State<'_, MetadataStore>,
) -> Result<Vec<ConversationSummary>, String> {
    store.list_conversations(&workspace_id, include_archived)
}

/// The one the window `had` when it last showed the folder, if it is free, else
/// the one used last that no other window has, passing over `but`.
#[tauri::command(async)]
pub fn conversation_load_active<R: Runtime>(
    workspace_id: String,
    but: Option<String>,
    had: Option<String>,
    window: WebviewWindow<R>,
    open: State<'_, OpenConversations>,
    store: State<'_, MetadataStore>,
) -> Result<Option<ConversationSnapshot>, String> {
    if let Some(had) = had.filter(|had| open.take(window.label(), &workspace_id, had).is_ok()) {
        // It may have been archived in another window meanwhile.
        let kept = store.unarchived_conversation(&workspace_id, &had)?;
        if let Some(found) = kept {
            return Ok(Some(found));
        }
    }
    loop {
        let mut taken = open.taken_by_others(window.label(), &workspace_id);
        taken.extend(but.clone());
        let Some(found) = store.load_active_conversation(&workspace_id, &taken)? else {
            open.leave(window.label(), &workspace_id);
            return Ok(None);
        };
        // Another window may have taken it since: then it is passed over next.
        if open.take(window.label(), &workspace_id, &found.conversation_id).is_ok() {
            return Ok(Some(found));
        }
    }
}

/// Opens it. One that another window has is shown there, and this window gets
/// none.
#[tauri::command(async)]
pub fn conversation_load<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    window: WebviewWindow<R>,
    open: State<'_, OpenConversations>,
    store: State<'_, MetadataStore>,
) -> Result<Option<ConversationSnapshot>, String> {
    if let Err(holder) = open.take(window.label(), &workspace_id, &conversation_id) {
        let app = window.app_handle();
        if let Some(other) = app.get_webview_window(&holder) {
            bring_forward(&other);
        }
        tell(app, &holder, &News::ShowConversation { workspace_id, conversation_id });
        return Ok(None);
    }
    store.load_conversation(&workspace_id, &conversation_id)
}

/// Its text, for an export. No window opens it.
#[tauri::command(async)]
pub fn conversation_read(
    workspace_id: String,
    conversation_id: String,
    store: State<'_, MetadataStore>,
) -> Result<Option<ConversationSnapshot>, String> {
    store.read_conversation(&workspace_id, &conversation_id)
}

/// The window starts a new chat, or shows another folder: another may open the
/// one it had.
#[tauri::command]
pub fn conversation_leave<R: Runtime>(workspace_id: String, window: WebviewWindow<R>, open: State<'_, OpenConversations>) {
    open.leave(window.label(), &workspace_id);
}

#[tauri::command(async)]
pub fn conversation_save<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    messages: Vec<ConversationMessageRecord>,
    context_files: Vec<String>,
    window: WebviewWindow<R>,
    open: State<'_, OpenConversations>,
    store: State<'_, MetadataStore>,
) -> Result<(), String> {
    open.take(window.label(), &workspace_id, &conversation_id)
        .map_err(|_| "this conversation is open in another window".to_owned())?;
    // Saved every few seconds while a reply is written; the list shows no more for it.
    let is_settled = messages.iter().all(|message| message.run_status.as_deref() != Some("streaming"));
    store.save_conversation(&workspace_id, &conversation_id, messages, context_files)?;
    if is_settled {
        changed(&window, workspace_id);
    }
    Ok(())
}

#[tauri::command(async)]
pub fn conversation_new(workspace_id: String, harness_id: String, store: State<'_, MetadataStore>) -> Result<String, String> {
    store.new_conversation(&workspace_id, &harness_id)
}

#[tauri::command(async)]
pub fn conversation_rename<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    title: Option<String>,
    window: WebviewWindow<R>,
    store: State<'_, MetadataStore>,
) -> Result<(), String> {
    store.rename_conversation(&workspace_id, &conversation_id, title)?;
    changed(&window, workspace_id);
    Ok(())
}

#[tauri::command(async)]
pub fn conversation_archive<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    archived: bool,
    window: WebviewWindow<R>,
    open: State<'_, OpenConversations>,
    store: State<'_, MetadataStore>,
) -> Result<(), String> {
    only_here(&window, &open, &workspace_id, &conversation_id)?;
    store.set_conversation_archived(&workspace_id, &conversation_id, archived)?;
    changed(&window, workspace_id);
    Ok(())
}

#[tauri::command(async)]
pub fn conversation_delete<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    window: WebviewWindow<R>,
    open: State<'_, OpenConversations>,
    store: State<'_, MetadataStore>,
) -> Result<(), String> {
    only_here(&window, &open, &workspace_id, &conversation_id)?;
    store.delete_conversation(&workspace_id, &conversation_id)?;
    changed(&window, workspace_id);
    Ok(())
}

/// Asked before a delete, which waits a while for an Undo.
#[tauri::command]
pub fn conversation_check_deletable<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    window: WebviewWindow<R>,
    open: State<'_, OpenConversations>,
) -> Result<(), String> {
    only_here(&window, &open, &workspace_id, &conversation_id)
}

#[tauri::command(async)]
pub fn conversation_duplicate<R: Runtime>(
    workspace_id: String,
    conversation_id: String,
    window: WebviewWindow<R>,
    store: State<'_, MetadataStore>,
) -> Result<String, String> {
    let copy = store.duplicate_conversation(&workspace_id, &conversation_id)?;
    changed(&window, workspace_id);
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_open_in_one_window() {
        let open = OpenConversations::default();
        assert_eq!(open.take("main", "notes", "one"), Ok(()));
        assert_eq!(open.take("main", "notes", "one"), Ok(()), "its own window may open it again");
        assert_eq!(open.take("main-2", "notes", "one"), Err("main".to_owned()));
        assert_eq!(open.taken_by_others("main-2", "notes"), ["one"]);
        assert!(open.taken_by_others("main", "notes").is_empty());
    }

    #[test]
    fn a_window_has_one_conversation_in_each_folder() {
        let open = OpenConversations::default();
        open.take("main", "notes", "one").expect("free");
        open.take("main", "thesis", "two").expect("free");
        open.take("main", "notes", "three").expect("free");
        assert_eq!(open.take("main-2", "notes", "one"), Ok(()), "the window went on to another");
        assert_eq!(open.take("main-2", "thesis", "two"), Err("main".to_owned()));
    }

    #[test]
    fn a_closed_window_and_a_new_chat_leave_theirs_free() {
        let open = OpenConversations::default();
        open.take("main", "notes", "one").expect("free");
        open.take("main-2", "notes", "two").expect("free");
        open.leave("main", "notes");
        open.window_left("main-2");
        assert!(open.taken_by_others("main-3", "notes").is_empty());
    }
}
