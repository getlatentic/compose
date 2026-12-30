# The `compose` command line

`compose` does from a terminal what Compose does in a window. This page records
the design, the commands that exist, and a parity inventory that says what
every UI action becomes in the CLI.

## Decisions

### One binary

The app's executable answers a subcommand before it starts Tauri
(`src-tauri/src/main.rs` → `compose_lib::cli`). A launch is a CLI launch only
when the first argument is a command name, `help`, `--help` or `--version`; the
app is started with no arguments, or with ones macOS adds, so the two never
collide.

Why not a second binary:

- The commands use the app's own code (file scan, Markdown renderer, PDF
  engine). A second binary either links the same crate, and ships a second copy
  of WebKit glue and SQLite, or reimplements it and drifts.
- One signed, notarized executable. A second one is a second thing to sign,
  notarize and update.
- The cost is startup: the executable is the app's size. A CLI launch parses
  arguments first and never builds the Tauri runtime, so a command like `ls`
  answers in milliseconds. Measured: `compose export` on a 4-note folder, 1.0 s
  wall, most of it WebKit.

Install: Settings or the Homebrew cask symlinks
`/Applications/Compose.app/Contents/MacOS/compose` into `PATH`. The symlink is a
follow-up; today run the binary by path.

### Standalone first, the app only where the app owns the state

A command may be standalone even when the state is in a database the app also
opens: conversations and comments are rows in the metadata store, and an agent
run is a library call. `ask` starts the agent in the command's own process and
needs no socket. What the app keeps only in memory is the exception: it holds a
workspace's comments and saves the whole set, so `comments add|resolve|reopen|rm`
refuse while the app is running (listing is always allowed).

- **Standalone** (no window, no running app): anything that is a file or a
  rendering of a file. These take plain folder and file paths, not workspace
  ids, and use the same scan, new-note naming and renderer as the app.
- **Through the running app**: nothing needs it so far. An agent run, its
  review and the agents' state are all library calls the command can make in its
  own process. A socket to the app would be built only for state that exists in
  the app process alone; none has turned up.

### The PDF engine has no window

The PDF path draws in a `WKWebView`, which needs the process's main thread and
AppKit's run loop. The page engine (`export/offscreen.rs`, `paged.rs`) asks for
a `MainThread` (`export/main_thread.rs`) rather than a Tauri `AppHandle`. The
app builds one from Tauri's event loop. The CLI builds one from its own
`NSApplication` with activation policy `Prohibited` (no Dock icon, no menu bar)
and a GCD main-queue dispatch (`cli/main_loop.rs`); the command runs on a worker
thread and the process exits with its status. The output is the same
`NSPrintOperation` the app uses, so a CLI PDF and an app PDF paginate alike.

## Commands

Commands are grouped by resource, `compose <resource> <verb>`: `note`, `folder`,
`workspace`, `chat`, `comment`, `draft`, `agent`. The short forms in the table
below (`read`, `ls`, `search`, `trash`…) are shortcuts for those verbs, and
`comments`, `agents` and `quick-notes` still answer.

A caller, person or agent, reads one level at a time:

| Level | Command |
|---|---|
| First page, names only | `compose help` |
| One command, with an example | `compose help <resource> <verb>` |
| Topics | `compose help paths\|output\|exit` |
| The methods | `compose api list [resource]` |
| One method: JSON Schema, example, whether it changes things | `compose api describe <resource.verb>` |
| Run one with JSON, JSON back | `compose api call <resource.verb> <json\|->` |
| Guide for agents; the skill that points to it | `compose skill show`, `skill setup [--agent claude,codex]`, `status`, `remove` |

The index, schemas and examples are read off the command definitions;
`cli/api/methods.rs` adds only what they cannot say (does it change things, does
it print a path, an example), and tests keep the two in step. Exit codes: 0
done, 1 failed, 2 not a command or its arguments, 3 what was named is not there
or means more than one thing.

The in-app chat agents are not given the `compose` command: a command writing to
a real path would skip the review of their changes. They are offered tools instead
(`src-tauri/src/harness/compose_tools/`), named `compose`: `note_ls`,
`note_read`, `note_versions`, `workspace_search`, `chat_ls`, `chat_show`,
`comment_ls` and `export_pdf`. All are scoped to the chat's workspace and take
and give relative paths only. `export_pdf` adds a PDF to the workspace, never
over an existing file, and is offered in read-only chats too. Claude Code,
Ollama, OpenRouter and custom OpenAI-compatible agents get them; Codex and ACP
agents cannot be offered host tools by the harness library. `compose ask` offers
the same set.

A chat gets none of the user's own connectors unless they turn on **Use my
connectors** for the agent (Settings → Agents), or pass `ask --connectors` with
`--edit` or `--direct`; only editing runs get them, and Claude then runs their
tools unasked. Otherwise Claude runs with `--strict-mcp-config`, and Codex with
its apps, plugins and configured MCP servers switched off. A read-only chat (Ask) is further held to reading:
Claude gets reading tools only, Codex its read-only sandbox.

`search` keeps a cache in Compose's data folder (`vaults/<id>/search.db`, about
the size of the notes; safe to delete). Each call lists the folder and reads only
the notes that changed. The first search of a workspace builds the cache: about
1 s of CPU for 2,000 notes (16 MB) and 6 s for 10,000 (78 MB) in a release
build, after which a search takes 35 ms and 90 ms. `index` reads every note and
syncs the document inventory, which is the app's own rebuild.

## Parity inventory

"Everything the UI can do" is checkable: every Tauri command the front end can
call is listed below, and `cli::parity_tests` fails when a command is registered
in `lib.rs` but missing from this page. Status:

- **now**: shipped.
- **next**: standalone command, not built yet.
- **app**: phase 2, through the running app.
- **no**: not in the CLI; the reason is stated.

| Status | CLI | UI actions (Tauri commands) |
| --- | --- | --- |
| now | `export` | `document_export_pdf`, `document_export_html` |
| now | `read` (redirect to a file) | `document_export_markdown`, `workspace_read_file`, `external_read_file` |
| no | | `text_read_other_encoding`, `text_convert_to_utf8`: choosing an encoding needs the text on screen. `read`, `search`, `ask --file` and `export` convert such a note by themselves. |
| now | `ls` | `workspace_scan`, `workspace_scan_folders`, `workspace_files_snapshot` |
| now | `new` | `workspace_create_file` |
| now | `write` | `workspace_write_binary_file` |
| now | `mkdir` | `workspace_create_folder` |
| now | `rename`, `mv`, `cp` | `workspace_rename_file`, `workspace_move_folder`, `workspace_duplicate` |
| now | `trash` (Compose's recoverable trash, never a hard delete) | `workspace_delete_file`, `workspace_delete_folder` |
| no | | `external_keep_unsaved`: text typed in a window and not yet saved, kept beside the note when the app closes before the user chooses which text to keep. |
| no | | `workspace_restore_folder`: the window's Undo toast puts back a folder it just deleted, by the name the delete returned. |
| now | `versions`, `restore` | `workspace_list_versions`, `workspace_restore_version` |
| now | `search`, `index` | `workspace_search_index`, `workspace_index_snapshot`, `workspace_rebuild_index` |
| now | `init` | `workspace_create_starter` |
| now | `capture`, `quick-notes` | `capture_save`, `quick_notes`, `quick_note_keep`, `quick_note_delete`, `quick_note_keep_image`, `quick_note_folder` |
| now | `export -f png`, `export -f jpg` | `document_export_image` |
| now | `workspace ls`, `workspace add`, `workspace rm` | `workspace_list`, `workspace_add`, `workspace_remove`, `workspace_status` |
| now | `ask` | `run_harness_stream`, `cancel_harness_run`, `spill_chat_input` (a long question comes in on `--stdin`) |
| now | `chat ls`, `chat show`, `chat rename`, `chat archive`, `chat duplicate`, `chat rm` (`ask` makes and continues conversations) | `conversation_archive`, `conversation_delete`, `conversation_duplicate`, `conversation_list`, `conversation_load`, `conversation_load_active`, `conversation_new`, `conversation_rename`, `conversation_save` |
| later | `mv` between workspaces | `workspace_move_between` |
| no | | `conversation_leave`, `conversation_check_deletable`, `conversation_read`, `window_open`, `window_folders_elsewhere`, `window_add_folder`, `window_remove_folder`: which conversation and folders each window shows. |
| now | `comments ls`, `comments add`, `comments resolve`, `comments reopen`, `comments rm` | `metadata_load_comments`, `metadata_change_comments` |
| no | | `metadata_load_llm_thread`, `metadata_record_llm_thread`, `metadata_append_llm_message`: the per-note record of what was sent to an agent, written by the chat panel as it sends; `ask` keeps the conversation instead. |
| now | `ask --edit [--apply]`, `ask --direct` (review of an editing run happens in the same command) | `workspace_review_diff`, `workspace_snapshot_diff`, `workspace_apply_review_change`, `workspace_review_cleanup` |
| now | `agents ls`, `agents login`, `agents models`, `agents verify`, `agents pull`, `agents delete-model`, `agents start-ollama`, `agents doctor` | `harness_list`, `harness_discover`, `harness_readiness`, `harness_login`, `harness_verify_runtime`, `harness_list_models`, `harness_credential_status` (`agents ls --auth`), `harness_model_management`, `harness_installed_models`, `harness_pull_model`, `harness_cancel_pull` (Ctrl-C), `harness_delete_model`, `ollama_start`, `ollama_installed`, `system_readiness` |
| now | `agents add`, `agents rm` (custom agents) | `harness_list_custom` (`agents ls`), `harness_add_custom`, `harness_update_custom` (remove and add again), `harness_remove_custom` |
| no | | `harness_set_credential`: a key typed on a command line lands in shell history and `ps`; it is entered in the app, which stores it in the keychain. |
| no | | `document_print`: the print panel is interactive; `export` then `lp` covers printing. |
| no | | `card_preview_html`, `card_copy_image`, `card_share`: a preview, the clipboard and the macOS share sheet are window features. |
| no | | `live_notes_begin`, `live_note_open`, `live_note_close`, `live_note_discard`, `live_note_push`, `live_note_since`, `live_note_set_head`, `live_note_save`, `live_note_resolve`, `live_notes_save_all`, `live_notes_look_at_files`: the text a note has in the app while it is open in a window; the CLI reads and writes the file, and the app takes that in. |
| no | | `paged_open`, `paged_window`, `paged_window_from`, `paged_window_before`, `paged_progress`, `paged_edit`, `paged_reload`, `paged_now`, `paged_save`, `paged_changed_on_disk`, `paged_close`: windowed editing of files too big to hold in the editor; the CLI reads and writes whole files. |
| no | | `workspace_count_other_files`: the delete-folder dialog's count of files that are not notes, shown before the user confirms; `trash` has no dialog, and what it trashes stays restorable. |
| no | | `workspace_switch`, `workspace_save_tabs`, `external_list`, `external_add`, `external_remove`, `external_save_tabs`, `resolve_open_path`: which workspace, tabs and loose files are open in a window; the CLI takes paths. |
| no | | `solid_window_frame`, `system_font_families`, `background_image_store`, `background_image_allow`, `launch_window_ready`, `launch_document_parsed`, `quit_waits_for_window`, `quit_saved`, `drain_pending_open_urls`, `drain_pending_service_text`, `report_client_error`, `open_error_log`: window, theme and launch plumbing. |
| now | `install-command` | `cli_command_status`, `cli_command_install`, `cli_command_remove` |
| no | | `login_item_status`, `login_item_set`, `login_item_settings`, `finder_extension_enabled`, `finder_extension_settings`, `spotlight_enabled`, `spotlight_set_enabled`, `markdown_handler_status`, `set_default_markdown_handler`, `capture_shortcuts`, `capture_set_shortcut`, `capture_close`, `capture_destination`: macOS integrations that belong to the app bundle and need its identity and permissions. |
| no | | `clipboard_history`, `clipboard_set_enabled`, `clipboard_entry`, `clipboard_copy`, `clipboard_pin`, `clipboard_forget`, `clipboard_clear`, `clipboard_privacy_settings`, `share_inbox_pending`, `share_inbox_import`: the clipboard history reads the system pasteboard under a privacy setting the app holds. |
| no | | `setup_get_onboarding`, `setup_complete_onboarding`, `app_reset_all_data`: first-run flow, and a data wipe that must stay behind an in-app confirmation. |

### UI actions that are not commands

Menu items and editor interactions never reach a Tauri command; they act inside
the window.

| UI action | CLI |
| --- | --- |
| New Note, New Folder | `new`, `mkdir` |
| Print… | no (see `document_print`) |
| Open File… | no: commands take paths |
| New Window, Open in New Window | no: the CLI has no windows |
| Focus Mode, Zoom in/out/reset, Settings… | no: view state of a window |
| Typing, formatting, tables, undo, find and replace, tabs, drag and drop in the tree | no: interactive editing. The scripted equivalents are `write`, `rename`, `mv`. |
