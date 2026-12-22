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

The in-app chat agents are not given `compose`. Their edit runs auto-accept file
edits only, and a command writing to a real path would skip the review of their
changes. The `changes_things` flag is what a read-only subset would be chosen by.

| Command | What it does |
| --- | --- |
| `compose export <inputs…> [-o out.pdf] [-f pdf\|html\|png\|jpg] [-t title]` | Joins notes into one document. A folder stands for every note inside it in **file-tree order** (sub-folders first, then notes, each by name ignoring case; hidden and tool folders skipped, as in the app). Several inputs join in the order given. Each note starts on a new page and carries its title: the note's own first `# heading`, else its file name. |
| `compose export <note> -f png\|jpg [--card cover\|quote\|page] [--size landscape\|portrait\|square\|story\|wide] [--quote text] [--background #rrggbb] [--no-mark]` | Draws one note as an image card, the app's image dialog: same card HTML, same snapshot. The words come from the note as the dialog picks them (front matter `category`, `title`, `author`, `description`, `date`, else its first heading or file name; the quote is the first paragraph unless `--quote` is given); `-t` overrides the title. The colour is a `#rrggbb` page colour with dark or light ink chosen by lightness, yellow by default. Not offered: a note's own background image and the app's chosen typeface. |
| `compose init [folder]` | Makes the starter folder `~/Compose/notes/My Notes` (or the folder named) and registers it as a workspace, as the app's first run does. Safe to repeat. |
| `compose ls <folder> [--json]` | The notes in a folder, in file-tree order. |
| `compose install-command [--remove]` | Links `/usr/local/bin/compose` to the program inside the app (Settings → General → Command line does the same), asking for an administrator password if the folder needs one. It refuses to replace a `compose` that is not Compose's. A Homebrew install links it through the cask. Typed by name, `compose` alone prints help rather than opening the app. |
| `compose read <note> [--raw] [--no-pager]` | In a terminal the note is rendered (headings, lists, tables, emphasis, links with their address (web and mail links are clickable in terminals that support hyperlinks, words and address alike), images as their alt text and path), wrapped to the window up to 100 columns as it is when the command runs (code lines are left to the terminal to wrap; a table too wide to keep words whole is listed row by row), and shown through `$PAGER`, or `less -FR` when it is unset. Piped or redirected, the output is the Markdown source. `--raw` shows the source in the terminal too. `NO_COLOR` keeps the layout without colour; a `dumb` terminal gets neither colour nor paging. |
| `compose new <folder> <title> [--text t \| --stdin]` | Creates a note named after its title (numbered when the name is taken, never overwriting). |
| `compose rename <path> <name>` | Renames a note (extension kept) or a folder in place. |
| `compose mv <path> <folder>` | Moves a note or folder into a folder of the same workspace. |
| `compose cp <path>` | Copies beside the original as `<name> copy`, like Duplicate in the tree. Prints the copy's path. |
| `compose trash <paths…>` | Moves notes or folders to Compose's recoverable trash. |
| `compose write <note> [--text t]` | Replaces a note's whole text with `--text`, else standard input, creating the note and its folders if missing; the save lands in version history. |
| `compose mkdir <folder>` | Creates a folder (and parents) inside a workspace; refuses one that exists. |
| `compose versions <note> [-l n] [--json]` | Lists saved versions, newest first: revision id, UTC time, size, and which one matches the file now. |
| `compose search <folder> <query> [-l n] [--json]` | Searches the text, titles and paths of a workspace's notes with the app's own search; a folder inside the workspace limits the hits to it. Read-only: nothing is written to the app's metadata store. |
| `compose index <folder>` | Rebuilds the workspace index as the app does, writes its links, tags and front matter to the metadata store, and prints the counts. |
| `compose capture <text…> \| --stdin [-w folder]` | Files text as a note at the top of a workspace, named after its first line like the quick-note window (numbered when the name is taken). The workspace is the one open in Compose, or the one `-w` names. Prints the note's path. |
| `compose quick-notes ls [--json]` | Lists the drafts waiting in the quick-note window, newest first. |
| `compose quick-notes save <id> [-w folder]` | Files a draft as a note (its pasted images move into the workspace) and deletes the draft. An id prefix is enough while it is unique; a blank draft is kept. |
| `compose quick-notes rm <id>` | Deletes a draft and its images without filing it. |
| `compose workspace ls [--json]` | The registered workspaces; `*` marks the one open in Compose. |
| `compose workspace add <folder>` | Registers a folder, as the app's Open Folder does, and makes it the open workspace. |
| `compose workspace rm <folder\|id>` | Unregisters a workspace. Its notes are untouched. |
| `compose ask <question…> \| --stdin [-f note…] [-c id] [-a agent] [-m model] [--timeout s] [-w folder]` | Puts a question to an agent about a workspace and streams the answer to standard output (tool activity goes to standard error). Without --edit or --direct the run is read-only, the app's Ask mode with no edit guard: the agent gets `read`, `glob`, `grep` and `list`. `-f` attaches notes (inlined up to 4,000 characters, else named), `-c` continues a conversation and replays its last 12 messages as the app does. The chat is saved in the app's history. The agent is `claude`, `codex`, `bob` or a custom agent's `custom:…` id; the app's chosen agent, model and custom instructions live in the window's own settings, so they are not carried over. Stops after `--timeout` seconds (900). |
| `compose ask --edit [--apply] <question…>` | Lets the agent edit notes. The run works on a copy of the workspace (the app's "review changes" mode); afterwards each change is shown as a diff and applied or left out: at a terminal you are asked per change (`y`, `n`, `a` for all, `q`), with `--apply` every change is applied except notes you changed during the run, and with neither (a script) nothing is applied. The copy belongs to the process, so there is no separate `review` command to come back to. |
| `compose ask --direct <question…>` | Lets the agent edit notes in place, as the app does with review off; lists what changed. `compose versions` and `compose restore` undo it. |
| `compose agents ls [--auth] [--json]` | Each agent and whether it is ready, installed or needs sign-in, with how to install a missing one. `--auth` also reads the stored key (the keychain). |
| `compose agents models <agent> [--installed] [--auth]`, `verify`, `login`, `pull <agent> <model>`, `delete-model`, `start-ollama`, `doctor` | As the Settings screens. `verify` runs a short test and exits 1 if the agent does not answer. |
| `compose agents add <name> (--acp <program> [--arg a]… \| --url <base> [--model m] [--needs-key])`, `agents rm <id>` | Custom agents. A key is entered in the app. |
| `compose chat ls [--all] [--json] [-w folder]` | The workspace's conversations, newest first; `--all` includes archived. |
| `compose chat show <id> [--json]` | Prints a conversation. An id prefix is enough while it is unique. |
| `compose chat rename <id> <title>`, `chat archive <id> [--undo]`, `chat duplicate <id>`, `chat rm <id>` | As the history list's menu; `rm` goes to Compose's recoverable trash. |
| `compose comments ls [note] [--all] [--json]` | The comment threads on a note or the whole workspace; resolved ones with `--all`. |
| `compose comments add <note> --text <passage> [--occurrence n] <comment…>` | Comments on a passage, anchored by its UTF-8 byte range with 80 bytes of context each side, as the app does. |
| `compose comments resolve <id>`, `reopen <id>`, `rm <id>` | Change a thread. |
| `compose restore <note> <revision>` | Writes a version back; the text it replaces is saved first, so a restore can be undone. |

`rename`, `mv`, `cp`, `trash`, `write`, `mkdir`, `versions`, `restore`, `capture` and `quick-notes` call the same functions as the app's commands
(`rename_note`, `move_folder_and_documents`, `duplicate`, `trash_note`,
`trash_folder`, `write_note`, `create_folder`, `list_versions`, `restore_version`, `save_quick_note`, `file_capture`), against the app's own profile (`~/Library/Application
Support/<bundle id>`): version history follows a renamed note, and a trashed
note is restorable from the app. The path must be inside a workspace
registered in the app; otherwise the command refuses and says to add the
folder there first. All paths are checked before the first `trash` change.
These commands read the workspace list and write to the metadata database
while the app may be running; SQLite runs in WAL mode with a 5 s busy timeout,
and the app's file watcher picks the change up.

The index lives in memory, so each `search` reads every note: 5,000 notes
(20 MB) take 1.3 s in a debug build. `index` also syncs the document inventory
(about 5 s for the same folder), which is the app's own rebuild.

Known limits of `export`: mermaid diagrams are drawn by the front end, so they
export as source code blocks; the typeface is the default (Latin Modern), not
the one chosen in the app.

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
| now | `ls` | `workspace_scan`, `workspace_scan_folders`, `workspace_files_snapshot` |
| now | `new` | `workspace_create_file` |
| now | `write` | `workspace_write_file`, `workspace_write_binary_file`, `external_write_file` |
| now | `mkdir` | `workspace_create_folder` |
| now | `rename`, `mv`, `cp` | `workspace_rename_file`, `workspace_move_folder`, `workspace_duplicate` |
| now | `trash` (Compose's recoverable trash, never a hard delete) | `workspace_delete_file`, `workspace_delete_folder` |
| no | | `workspace_restore_folder`: the window's Undo toast puts back a folder it just deleted, by the name the delete returned. |
| now | `versions`, `restore` | `workspace_list_versions`, `workspace_restore_version` |
| now | `search`, `index` | `workspace_search_index`, `workspace_index_snapshot`, `workspace_rebuild_index` |
| now | `init` | `workspace_create_starter` |
| now | `capture`, `quick-notes` | `capture_save`, `quick_notes`, `quick_note_keep`, `quick_note_delete`, `quick_note_keep_image`, `quick_note_folder` |
| now | `export -f png`, `export -f jpg` | `document_export_image` |
| now | `workspace ls`, `workspace add`, `workspace rm` | `workspace_list`, `workspace_add`, `workspace_remove`, `workspace_status` |
| now | `ask` | `run_harness_stream`, `cancel_harness_run`, `spill_chat_input` (a long question comes in on `--stdin`) |
| now | `chat ls`, `chat show`, `chat rename`, `chat archive`, `chat duplicate`, `chat rm` (`ask` makes and continues conversations) | `conversation_archive`, `conversation_delete`, `conversation_duplicate`, `conversation_list`, `conversation_load`, `conversation_load_active`, `conversation_new`, `conversation_rename`, `conversation_save` |
| now | `comments ls`, `comments add`, `comments resolve`, `comments reopen`, `comments rm` | `metadata_load_comments`, `metadata_save_comments` |
| no | | `metadata_load_llm_thread`, `metadata_record_llm_thread`, `metadata_append_llm_message`: the per-note record of what was sent to an agent, written by the chat panel as it sends; `ask` keeps the conversation instead. |
| now | `ask --edit [--apply]`, `ask --direct` (review of an editing run happens in the same command) | `workspace_review_diff`, `workspace_snapshot_diff`, `workspace_apply_review_change`, `workspace_review_cleanup` |
| now | `agents ls`, `agents login`, `agents models`, `agents verify`, `agents pull`, `agents delete-model`, `agents start-ollama`, `agents doctor` | `harness_list`, `harness_discover`, `harness_readiness`, `harness_login`, `harness_verify_runtime`, `harness_list_models`, `harness_credential_status` (`agents ls --auth`), `harness_model_management`, `harness_installed_models`, `harness_pull_model`, `harness_cancel_pull` (Ctrl-C), `harness_delete_model`, `ollama_start`, `ollama_installed`, `system_readiness` |
| now | `agents add`, `agents rm` (custom agents) | `harness_list_custom` (`agents ls`), `harness_add_custom`, `harness_update_custom` (remove and add again), `harness_remove_custom` |
| no | | `harness_set_credential`: a key typed on a command line lands in shell history and `ps`; it is entered in the app, which stores it in the keychain. |
| no | | `document_print`: the print panel is interactive; `export` then `lp` covers printing. |
| no | | `card_preview_html`, `card_copy_image`, `card_share`: a preview, the clipboard and the macOS share sheet are window features. |
| no | | `paged_open`, `paged_window`, `paged_window_from`, `paged_window_before`, `paged_progress`, `paged_edit`, `paged_save`, `paged_changed_on_disk`, `paged_close`: windowed editing of files too big to hold in the editor; the CLI reads and writes whole files. |
| no | | `workspace_count_other_files`: the delete-folder dialog's count of files that are not notes, shown before the user confirms; `trash` has no dialog, and what it trashes stays restorable. |
| no | | `workspace_switch`, `workspace_mark_opened`, `workspace_save_tabs`, `external_list`, `external_add`, `external_remove`, `external_save_tabs`, `resolve_open_path`: which workspace, tabs and loose files are open in a window; the CLI takes paths. |
| no | | `solid_window_frame`, `system_font_families`, `background_image_store`, `background_image_allow`, `launch_window_ready`, `launch_document_parsed`, `drain_pending_open_urls`, `drain_pending_service_text`, `report_client_error`, `open_error_log`: window, theme and launch plumbing. |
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
| Focus Mode, Zoom in/out/reset, Settings… | no: view state of a window |
| Typing, formatting, tables, undo, find and replace, tabs, drag and drop in the tree | no: interactive editing. The scripted equivalents are `write`, `rename`, `mv`. |
