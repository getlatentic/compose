//! The tools that only look.

use std::io::ErrorKind;

use serde_json::{json, Value};

use super::folders::within;
use super::{Args, Tool, ToolFolder, ToolScope};
use crate::cli::chat_commands::{self, ChatCommand, Scope};
use crate::cli::comment_commands::{self, CommentsCommand};
use crate::cli::gather::notes_in_folder;
use crate::cli::search_commands::{self, SearchArgs};
use crate::files::list_versions;
use crate::files::other_encodings::{read_text, Conversion};

/// Lines `note_read` returns when not told how many.
const DEFAULT_LINES: usize = 200;

pub(super) const TOOLS: [Tool; 7] = [
    Tool {
        name: "note_ls",
        description: "List the notes in the workspace, or in one of its folders, in file-tree order.",
        params: || (json!({ "folder": { "type": "string", "description": "Relative folder; leave out for all" } }), &[]),
        run: note_ls,
    },
    Tool {
        name: "note_read",
        description: "Read a note's Markdown, a page of lines at a time.",
        params: || (json!({ "note": text(), "offset": line("First line, from 1"), "limit": line("How many lines") }), &["note"]),
        run: note_read,
    },
    Tool {
        name: "note_versions",
        description: "List a note's saved versions, newest first: when each was saved and its size.",
        params: || (json!({ "note": text() }), &["note"]),
        run: note_versions,
    },
    Tool {
        name: "workspace_search",
        description: "Search the text, titles and paths of the workspace's notes, ranked. Better than reading files to find where something is said.",
        params: || (json!({ "query": text(), "folder": text(), "limit": line("Most hits") }), &["query"]),
        run: workspace_search,
    },
    Tool {
        name: "chat_ls",
        description: "List earlier conversations about this workspace.",
        params: || (json!({}), &[]),
        run: chat_ls,
    },
    Tool {
        name: "chat_show",
        description: "Read an earlier conversation, by the id chat_ls gives.",
        params: || (json!({ "id": text() }), &["id"]),
        run: chat_show,
    },
    Tool {
        name: "comment_ls",
        description: "List the writer's open comments on a note, or on the whole workspace.",
        params: || (json!({ "note": text(), "all": { "type": "boolean", "description": "Resolved ones too" } }), &[]),
        run: comment_ls,
    },
];

fn text() -> Value {
    json!({ "type": "string" })
}

fn line(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

fn note_ls(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let mut paths = Vec::new();
    for (folder, relative) in scope.part(args.text("folder"))? {
        let listed = within(&folder.view, relative)?;
        if !listed.is_dir() {
            return Err("there is no such folder".to_owned());
        }
        let notes = notes_in_folder(&listed).map_err(|_| "could not list that folder".to_owned())?;
        let relative = notes.iter().filter_map(|note| note.path.strip_prefix(&folder.view).ok());
        paths.extend(relative.map(|path| folder.named(&path.to_string_lossy().replace('\\', "/"))));
    }
    Ok(paths.join("\n"))
}

fn note_read(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let name = args.required("note")?;
    let (folder, relative) = scope.find(name)?;
    let read = read_text(&within(&folder.view, relative)?).map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("there is no note {name}; note_ls lists them"),
        ErrorKind::InvalidData => format!("could not read {name}: {error}"),
        kind => format!("could not read {name}: {kind}"),
    })?;
    let content = read.text;
    let total = content.lines().count();
    let first = args.number("offset").unwrap_or(1).max(1);
    let shown: Vec<&str> = content.lines().skip(first - 1).take(args.number("limit").unwrap_or(DEFAULT_LINES)).collect();
    let next = first + shown.len();
    let more = if next <= total { format!("\n[{total} lines; continue at offset {next}]") } else { String::new() };
    let converted = read.conversion.map(converted_line).unwrap_or_default();
    Ok(format!("{}{more}{converted}", shown.join("\n")))
}

/// An edit would mix UTF-8 into a file that is not.
fn converted_line(conversion: Conversion) -> String {
    format!(
        "\n[this file is not UTF-8: {conversion}. Do not edit it; ask the writer to open it and choose Convert to UTF-8 first]"
    )
}

fn note_versions(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let name = args.required("note")?;
    let (folder, relative) = scope.find(name)?;
    within(&folder.root, relative)?;
    let profile = scope.profile()?;
    let versions = list_versions(&profile.registry, &profile.metadata, &folder.workspace_id, relative, 50)
        .map_err(|_| format!("there is no history for {name}"))?;
    serde_json::to_string(&versions).map_err(|error| error.to_string())
}

fn workspace_search(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let profile = scope.profile()?;
    let limit = args.number("limit").unwrap_or(10).min(50);
    let mut hits = Vec::new();
    for (folder, relative) in scope.part(args.text("folder"))? {
        let search = SearchArgs { folder: within(&folder.root, relative)?, query: args.required("query")?.to_owned(), limit, json: true };
        hits.extend(folder.rows(&search_commands::search(&profile, &search)?, "path")?);
    }
    // Each folder's hits are in order already; the best of them all come first.
    let score = |hit: &Value| hit["score"].as_f64().unwrap_or_default();
    hits.sort_by(|one, other| score(other).total_cmp(&score(one)));
    hits.truncate(limit);
    printed(&hits)
}

fn printed(rows: &[Value]) -> Result<String, String> {
    serde_json::to_string_pretty(rows).map_err(|error| error.to_string())
}

fn only(folder: &ToolFolder) -> Scope {
    Scope { workspace: Some(folder.root.clone()) }
}

fn chat_ls(scope: &ToolScope, _: &Args) -> Result<String, String> {
    let profile = scope.profile()?;
    let mut chats = Vec::new();
    for folder in &scope.folders {
        let command = ChatCommand::Ls { all: false, json: true, scope: only(folder) };
        chats.extend(folder.rows(&chat_commands::run(&profile, &command)?, "")?);
    }
    printed(&chats)
}

fn chat_show(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let (profile, id) = (scope.profile()?, args.required("id")?);
    let show = |folder| chat_commands::run(&profile, &ChatCommand::Show { id: id.to_owned(), json: false, scope: only(folder) });
    let mut shown = Err("there is no such conversation".to_owned());
    for folder in &scope.folders {
        shown = show(folder);
        if shown.is_ok() {
            break;
        }
    }
    shown
}

fn comment_ls(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let profile = scope.profile()?;
    let all = args.0["all"].as_bool().unwrap_or(false);
    let mut comments = Vec::new();
    for (folder, relative) in scope.part(args.text("note"))? {
        let note = if relative.is_empty() { None } else { Some(within(&folder.root, relative)?) };
        let command = CommentsCommand::Ls { note, all, json: true, scope: only(folder) };
        comments.extend(folder.rows(&comment_commands::run(&profile, &command)?, "note")?);
    }
    printed(&comments)
}
