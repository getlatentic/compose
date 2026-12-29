//! A headless host for Compose's real IPC commands, for end-to-end tests.
//!
//! The browser tests (`e2e/`) drive the real front end in WebKit. The commands
//! it calls — files, workspaces, comments, history, review, search — are the
//! shipped Rust ones, hosted here on Tauri's mock runtime with a real profile
//! directory and real workspace folders. Native-only commands (windows,
//! clipboard monitor, PDF export) are not registered, so a
//! call to one fails with "Command … not found" instead of faking an answer.
//!
//! Wire format, one JSON object per line:
//!   in  (stdin):  {"id": 1, "cmd": "workspace_list", "args": {}, "window": "main"}
//!   out (stdout): {"id": 1, "ok": <value>}  or  {"id": 1, "err": <value>}
//!   out (stdout): {"event": "live-note", "payload": <value>, "window": "main"}  at any time
//! A window that is not open yet opens with its first request. `close_window`
//! closes one.
//! The input's end is the app quitting. The first line out is `{"ready": true}`.

use crate::capture::CapturedNote;
use crate::conversations::OpenConversations;
use crate::db::clipboard_history::{ClipboardKind, NewClipboardItem};
use crate::db::MetadataStore;
use crate::launch_window::Place;
use crate::live_notes::{LiveNotes, LIVE_NOTE_EVENT};
use crate::main_windows::{MainWindows, Shown, FIRST_LABEL, NEWS_EVENT};
use crate::workspace::WorkspaceRegistry;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};
use tauri::utils::acl::ExecutionContext;
use tauri::webview::InvokeRequest;
use tauri::{App, Listener, Manager, State, WebviewWindow, WebviewWindowBuilder};

/// Registers the commands once: the dispatch table and the ACL allow-list are
/// both derived from this one list, so they cannot disagree.
macro_rules! bridge_commands {
    ($($command:path),+ $(,)?) => {
        fn command_names() -> Vec<String> {
            vec![$(
                stringify!($command)
                    .rsplit("::")
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            ),+]
        }

        fn builder() -> tauri::Builder<MockRuntime> {
            mock_builder().invoke_handler(tauri::generate_handler![$($command),+])
        }
    };
}

bridge_commands![
    crate::workspace::setup_complete_onboarding,
    crate::workspace::setup_get_onboarding,
    crate::workspace::commands::workspace_add,
    crate::workspace::commands::workspace_list,
    crate::workspace::commands::workspace_remove,
    crate::workspace::workspace_save_tabs,
    crate::workspace::workspace_status,
    crate::workspace::commands::workspace_switch,
    crate::main_windows::window_folders_elsewhere,
    crate::workspace::commands::window_add_folder,
    crate::workspace::commands::window_remove_folder,
    crate::conversations::conversation_archive,
    crate::conversations::conversation_check_deletable,
    crate::conversations::conversation_read,
    crate::conversations::conversation_delete,
    crate::conversations::conversation_duplicate,
    crate::conversations::conversation_leave,
    crate::conversations::conversation_list,
    crate::conversations::conversation_load,
    crate::conversations::conversation_load_active,
    crate::conversations::conversation_new,
    crate::conversations::conversation_rename,
    crate::conversations::conversation_save,
    crate::db::metadata_append_llm_message,
    crate::db::comments::metadata_load_comments,
    crate::db::metadata_load_llm_thread,
    crate::db::metadata_record_llm_thread,
    crate::db::comments::metadata_change_comments,
    crate::external::external_list,
    crate::external::external_add,
    crate::external::external_remove,
    crate::external::external_save_tabs,
    crate::external::resolve_open_path,
    crate::files::unsaved_copy::external_keep_unsaved,
    crate::files::workspace_create_file,
    crate::files::workspace_create_folder,
    crate::files::workspace_delete_file,
    crate::files::workspace_delete_folder,
    crate::files::restore_folder::workspace_restore_folder,
    crate::files::folder_contents::workspace_count_other_files,
    crate::files::duplicate::workspace_duplicate,
    crate::files::move_between::workspace_move_between,
    crate::files::move_folder::workspace_move_folder,
    crate::files::workspace_list_versions,
    crate::files::workspace_read_file,
    crate::live_notes::commands::live_notes_begin,
    crate::live_notes::commands::live_note_open,
    crate::live_notes::commands::live_note_close,
    crate::live_notes::commands::live_note_discard,
    crate::live_notes::commands::live_note_push,
    crate::live_notes::commands::live_note_since,
    crate::live_notes::commands::live_note_set_head,
    crate::live_notes::commands::live_note_save,
    crate::live_notes::commands::live_note_resolve,
    crate::live_notes::commands::live_notes_save_all,
    crate::live_notes::commands::live_notes_look_at_files,
    crate::paged::paged_open,
    crate::paged::paged_window,
    crate::paged::paged_window_from,
    crate::paged::paged_window_before,
    crate::paged::paged_progress,
    crate::paged::paged_edit,
    crate::paged::paged_reload,
    crate::paged::paged_now,
    crate::paged::paged_save,
    crate::paged::paged_changed_on_disk,
    crate::paged::paged_close,
    crate::text_encoding::text_read_other_encoding,
    crate::text_encoding::text_convert_to_utf8,
    crate::files::workspace_rename_file,
    crate::files::workspace_restore_version,
    crate::files::workspace_scan,
    crate::files::workspace_files_snapshot,
    crate::files::workspace_scan_folders,
    crate::files::workspace_write_binary_file,
    crate::harness::runner::run_harness_stream,
    crate::harness::runner::cancel_harness_run,
    crate::review::workspace_review_diff,
    crate::review::workspace_snapshot_diff,
    crate::review::workspace_apply_review_change,
    crate::review::workspace_review_cleanup,
    crate::index::workspace_index_snapshot,
    crate::index::workspace_rebuild_index,
    crate::index::workspace_search_index,
    crate::capture::notes::quick_notes,
    crate::capture::notes::quick_note_keep,
    crate::capture::capture_destination,
    crate::clipboard::clipboard_history,
    crate::clipboard::clipboard_set_enabled,
    crate::clipboard::clipboard_entry,
    crate::clipboard::clipboard_copy,
    crate::clipboard::clipboard_pin,
    crate::clipboard::clipboard_forget,
    crate::clipboard::clipboard_clear,
    capture_save,
    capture_close,
    e2e_seed_clipboard,
];

/// Where this run keeps the images pasted into unsaved quick notes.
struct QuickNoteImages(PathBuf);

/// `capture_save` without the window: files the note exactly as the shipped
/// command does (both call `capture::save_quick_note`), but there is no panel to close.
#[tauri::command]
fn capture_save(
    id: String,
    text: String,
    images: State<'_, QuickNoteImages>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
) -> Result<Option<CapturedNote>, String> {
    crate::capture::save_quick_note(&id, &text, &images.0, &registry, &metadata)
}

/// The quick-note panel is native; closing it is a no-op here.
#[tauri::command]
fn capture_close() {}

/// Stands in for the pasteboard watcher, which needs a real NSPasteboard: keeps
/// `text` in the history the way a copy in another app would be.
#[tauri::command]
fn e2e_seed_clipboard(text: String, metadata: State<'_, MetadataStore>) -> Result<String, String> {
    let item = NewClipboardItem {
        kind: ClipboardKind::Text,
        fingerprint: text.clone(),
        text,
        html: None,
        image_png: None,
        source_name: Some("Notes".to_owned()),
        source_bundle: None,
    };
    metadata.remember_copy(&item, &uuid::Uuid::new_v4().to_string(), 300)
}

fn build_app(profile: &Path) -> Result<App<MockRuntime>, String> {
    let registry = WorkspaceRegistry::default();
    registry.init_from_dir(&profile.join("config"))?;
    let external = crate::external::ExternalFilesRegistry::default();
    external.init_from_dir(&profile.join("config"))?;
    let metadata = MetadataStore::default();
    metadata.init_from_dir(&profile.join("data"))?;
    metadata.end_pending_moves()?;
    crate::harness::custom::custom_agent_store().init_from_dir(&profile.join("config"))?;

    let mut context = mock_context(noop_assets());
    for name in command_names() {
        context
            .runtime_authority_mut()
            .__allow_command(name, ExecutionContext::Local);
    }
    let app = builder()
        .manage(registry)
        .manage(metadata)
        .manage(external)
        .manage(crate::paged::PagedDocuments::default())
        .manage(QuickNoteImages(profile.join("data").join("quick-notes")))
        .manage(crate::clipboard::ClipboardHistory::default())
        .manage(crate::files::watcher::WatcherManager::default())
        .manage(crate::harness::runner::RunnerState::default())
        .manage(crate::review::ReviewSessionStore::default())
        .manage(crate::index::WorkspaceIndexStore::default())
        .manage(MainWindows::default())
        .manage(OpenConversations::default())
        .build(context)
        .map_err(|error| format!("build mock app: {error}"))?;
    app.manage(LiveNotes::with(app.handle(), Default::default(), profile.join("data").join("unsaved")));
    Ok(app)
}

fn request(cmd: &str, args: Value) -> InvokeRequest {
    let origin = if cfg!(any(windows, target_os = "android")) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    InvokeRequest {
        cmd: cmd.to_owned(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: origin.parse().expect("static origin parses"),
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    }
}

fn answer(app: &App<MockRuntime>, line: &str) -> Value {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => return json!({ "id": null, "err": format!("bad request: {error}") }),
    };
    let id = parsed["id"].clone();
    let cmd = parsed["cmd"].as_str().unwrap_or_default();
    let label = parsed["window"].as_str().unwrap_or(FIRST_LABEL);
    if cmd == "close_window" {
        close_window(app, label);
        return json!({ "id": id, "ok": null });
    }
    if cmd == "new_window" {
        return match open_window(app, label, Shown::Choosing) {
            Ok(_) => json!({ "id": id, "ok": null }),
            Err(error) => json!({ "id": id, "err": error }),
        };
    }
    let args = parsed.get("args").cloned().unwrap_or_else(|| json!({}));
    let webview = match window(app, label) {
        Ok(webview) => webview,
        Err(error) => return json!({ "id": id, "err": error }),
    };
    match get_ipc_response(&webview, request(cmd, args)) {
        Ok(body) => match body.deserialize::<Value>() {
            Ok(value) => json!({ "id": id, "ok": value }),
            Err(error) => json!({ "id": id, "err": format!("undecodable response: {error}") }),
        },
        Err(error) => json!({ "id": id, "err": error }),
    }
}

/// The window with this label, opened on the folder used last if it is not open.
fn window(app: &App<MockRuntime>, label: &str) -> Result<WebviewWindow<MockRuntime>, String> {
    if let Some(open) = app.get_webview_window(label) {
        return Ok(open);
    }
    let used_last = app.state::<WorkspaceRegistry>().used_last();
    open_window(app, label, used_last.map_or(Shown::LastUsed, Shown::Folders))
}

fn open_window(app: &App<MockRuntime>, label: &str, shown: Shown) -> Result<WebviewWindow<MockRuntime>, String> {
    let given = app.state::<MainWindows>().add(shown, Place::InFront);
    if given != label {
        return Err(format!("the next window is {given}, not {label}"));
    }
    let webview = WebviewWindowBuilder::new(app, label, Default::default())
        .build()
        .map_err(|error| format!("build webview: {error}"))?;
    for event in [LIVE_NOTE_EVENT, NEWS_EVENT, crate::paged::PAGED_CHANGED_EVENT, crate::harness::runner::HARNESS_RUN_EVENT] {
        let label = label.to_owned();
        webview.listen(event, move |sent| {
            let payload: Value = serde_json::from_str(sent.payload()).unwrap_or_default();
            if let Err(error) = write_line(&json!({ "event": event, "payload": payload, "window": label })) {
                eprintln!("could not pass on an event: {error}");
            }
        });
    }
    Ok(webview)
}

/// What `launch::handle_run_event` does when a window is gone.
fn close_window(app: &App<MockRuntime>, label: &str) {
    app.state::<LiveNotes>().window_left(label);
    app.state::<crate::paged::PagedDocuments>().window_left(label);
    app.state::<OpenConversations>().window_left(label);
    app.state::<MainWindows>().closed(label);
}

/// One line at a time, whichever thread has something to say.
fn write_line(line: &Value) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").and_then(|()| out.flush()).map_err(|error| error.to_string())
}

/// Serve requests from stdin until it closes. `profile` holds this run's
/// config and data directories; nothing outside it is read or written except
/// the workspace folders the test registers.
pub fn serve(profile: &Path) -> Result<(), String> {
    let app = build_app(profile)?;
    window(&app, FIRST_LABEL)?;
    write_line(&json!({ "ready": true }))?;

    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|error| error.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        write_line(&answer(&app, &line))?;
    }
    // The end of the input is the app quitting.
    app.state::<LiveNotes>().save_for_quit();
    Ok(())
}
