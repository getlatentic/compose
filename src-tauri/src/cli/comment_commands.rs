//! `compose comments`: the comment threads the app keeps on a workspace's
//! notes — listed, added on a quoted passage, resolved, reopened and removed.
//!
//! The app holds a workspace's comments in memory and saves the whole set, so
//! a change made here while the app runs would be overwritten by its next
//! save. Changes are refused then; listing is always allowed.

use crate::cli::exit::missing;
use std::path::PathBuf;

use serde::Serialize;

use super::app_running::another_copy_is_running;
use super::chat_commands::{workspace_id, Scope};
use super::profile::Profile;
use crate::db::{CommentAnchor, WorkspaceCommentThread};
use crate::files::ensure_vault_metadata;
use crate::index::sync_inventory;
use workspace_index::SourceRange;

/// The anchor keeps this many bytes of text on each side of the passage, so the
/// app can find it again after the note changes.
const CONTEXT_BYTES: usize = 80;

#[derive(Debug, clap::Subcommand)]
pub enum CommentsCommand {
    /// List comments, on one note or the whole workspace. Resolved ones with --all.
    Ls {
        /// A note: only its comments.
        note: Option<PathBuf>,
        #[arg(long)]
        all: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        scope: Scope,
    },
    /// Comment on a passage of a note.
    Add {
        note: PathBuf,
        /// The passage the comment is on, exactly as it appears in the note.
        #[arg(long)]
        text: String,
        /// Which occurrence of the passage, counting from 1, when it appears more than once.
        #[arg(long, default_value_t = 1)]
        occurrence: usize,
        /// The comment.
        #[arg(required = true)]
        body: Vec<String>,
    },
    /// Mark a comment resolved.
    Resolve {
        /// The comment's id, or the start of it.
        id: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Open a resolved comment again.
    Reopen {
        id: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Delete a comment.
    Rm {
        id: String,
        #[command(flatten)]
        scope: Scope,
    },
}

pub fn run(profile: &Profile, command: &CommentsCommand) -> Result<String, String> {
    run_with(profile, command, another_copy_is_running())
}

fn run_with(profile: &Profile, command: &CommentsCommand, app_running: bool) -> Result<String, String> {
    match command {
        CommentsCommand::Ls { note, all, json, scope } => ls(profile, scope, note.as_deref(), *all, *json),
        CommentsCommand::Add { note, text, occurrence, body } => {
            refuse_while_app_runs(app_running)?;
            add(profile, note, text, *occurrence, &body.join(" "))
        }
        CommentsCommand::Resolve { id, scope } => change(profile, scope, id, Change::Status("resolved"), app_running),
        CommentsCommand::Reopen { id, scope } => change(profile, scope, id, Change::Status("open"), app_running),
        CommentsCommand::Rm { id, scope } => change(profile, scope, id, Change::Remove, app_running),
    }
}

fn refuse_while_app_runs(app_running: bool) -> Result<(), String> {
    if app_running {
        return Err("Compose is running and keeps comments in memory; it would overwrite this change. Quit it first.".to_owned());
    }
    Ok(())
}

#[derive(Serialize)]
struct Row<'a> {
    id: &'a str,
    status: &'a str,
    note: &'a str,
    passage: &'a str,
    comment: &'a str,
    updated_at: i64,
}

fn ls(profile: &Profile, scope: &Scope, note: Option<&std::path::Path>, all: bool, json: bool) -> Result<String, String> {
    let (workspace, only) = match note {
        Some(path) => {
            let located = profile.locate(path)?;
            let only = (!path.is_dir()).then_some(located.relative);
            (located.workspace_id, only)
        }
        None => (workspace_id(profile, scope)?, None),
    };
    let threads = profile.metadata.load_comments(&workspace)?;
    let rows: Vec<Row> = threads
        .iter()
        .filter(|thread| all || thread.status == "open")
        .filter(|thread| only.as_deref().is_none_or(|file| thread.file_path == file))
        .map(|thread| Row {
            id: &thread.id,
            status: &thread.status,
            note: &thread.file_path,
            passage: &thread.anchor.selected_text,
            comment: &thread.body,
            updated_at: thread.updated_at,
        })
        .collect();
    if json {
        return serde_json::to_string_pretty(&rows).map_err(|error| error.to_string());
    }
    Ok(rows
        .iter()
        .map(|row| format!("{}  {:<8}  {}  \"{}\"  {}", short(row.id), row.status, row.note, one_line(row.passage), one_line(row.comment)))
        .collect::<Vec<_>>()
        .join("\n"))
}

fn add(profile: &Profile, note: &std::path::Path, text: &str, occurrence: usize, body: &str) -> Result<String, String> {
    if body.trim().is_empty() {
        return Err("the comment is empty".to_owned());
    }
    let located = profile.locate(note)?;
    let document = std::fs::read_to_string(located.root.join(&located.relative)).map_err(|error| format!("{}: {error}", note.display()))?;
    let range = find_passage(&document, text, occurrence)?;
    register_note(profile, &located.workspace_id, &located.root, &located.relative)?;

    let now = now_ms();
    let thread = WorkspaceCommentThread {
        anchor: anchor_for(&document, range, text),
        body: body.trim().to_owned(),
        created_at: now,
        file_path: located.relative,
        id: uuid::Uuid::new_v4().to_string(),
        status: "open".to_owned(),
        updated_at: now,
    };
    let id = thread.id.clone();
    let mut threads = profile.metadata.load_comments(&located.workspace_id)?;
    threads.push(thread);
    profile.metadata.save_comments(&located.workspace_id, threads)?;
    Ok(short(&id).to_owned())
}

/// Make sure the metadata store knows the note: a comment is stored against
/// its document, which the app registers when it scans the workspace.
fn register_note(profile: &Profile, workspace: &str, root: &std::path::Path, relative: &str) -> Result<(), String> {
    ensure_vault_metadata(&profile.metadata, workspace, root).map_err(|error| error.to_string())?;
    if !profile.metadata.document_ids_by_path(workspace)?.contains_key(relative) {
        sync_inventory(&profile.registry, &profile.metadata, workspace)?;
    }
    Ok(())
}

/// Where `text` is in `document`, as UTF-8 byte offsets (what the app stores).
fn find_passage(document: &str, text: &str, occurrence: usize) -> Result<SourceRange, String> {
    if text.is_empty() {
        return Err("--text is empty".to_owned());
    }
    let found: Vec<usize> = document.match_indices(text).map(|(at, _)| at).collect();
    match (found.len(), occurrence) {
        (0, _) => Err("that passage is not in the note".to_owned()),
        (count, n) if n == 0 || n > count => Err(format!("the passage appears {count} time(s); --occurrence is 1 to {count}")),
        (_, n) => {
            let start = found[n - 1];
            Ok(SourceRange { start: start as i64, end: (start + text.len()) as i64 })
        }
    }
}

fn anchor_for(document: &str, range: SourceRange, text: &str) -> CommentAnchor {
    let (start, end) = (range.start as usize, range.end as usize);
    let mut before = start.saturating_sub(CONTEXT_BYTES);
    while !document.is_char_boundary(before) {
        before += 1;
    }
    let mut after = (end + CONTEXT_BYTES).min(document.len());
    while !document.is_char_boundary(after) {
        after -= 1;
    }
    CommentAnchor {
        prefix: document[before..start].to_owned(),
        range,
        resolution: "resolved".to_owned(),
        selected_text: text.to_owned(),
        suffix: document[end..after].to_owned(),
    }
}

enum Change {
    Status(&'static str),
    Remove,
}

fn change(profile: &Profile, scope: &Scope, id: &str, change: Change, app_running: bool) -> Result<String, String> {
    refuse_while_app_runs(app_running)?;
    let workspace = workspace_id(profile, scope)?;
    let mut threads = profile.metadata.load_comments(&workspace)?;
    let at = find(&threads, id)?;
    let shown = short(&threads[at].id).to_owned();
    let said = match change {
        Change::Status(status) => {
            threads[at].status = status.to_owned();
            threads[at].updated_at = now_ms();
            format!("{shown} is {status}")
        }
        Change::Remove => {
            threads.remove(at);
            format!("deleted {shown}")
        }
    };
    profile.metadata.save_comments(&workspace, threads)?;
    Ok(said)
}

fn find(threads: &[WorkspaceCommentThread], id: &str) -> Result<usize, String> {
    let matching: Vec<usize> = threads.iter().enumerate().filter(|(_, thread)| !id.is_empty() && thread.id.starts_with(id)).map(|(at, _)| at).collect();
    match matching.as_slice() {
        [] => Err(missing(format!("no comment starts with {id:?}; `compose comment ls --all` lists them"))),
        [only] => Ok(*only),
        _ => Err(missing(format!("{id:?} starts more than one comment; give more of its id"))),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

fn one_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 60 {
        format!("{}…", flat.chars().take(60).collect::<String>())
    } else {
        flat
    }
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::{fixture, Fixture};
    use super::*;
    use std::fs;

    fn note(f: &Fixture, name: &str, text: &str) -> PathBuf {
        let path = f.workspace.path().join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn scope() -> Scope {
        Scope { workspace: None }
    }

    #[test]
    fn a_comment_is_anchored_on_the_passage_in_utf8_bytes_with_context() {
        let f = fixture();
        let path = note(&f, "a.md", "Café au lait. The quick brown fox. End.");
        add(&f.profile, &path, "quick brown", 1, "  tighten this ").unwrap();

        let workspace = workspace_id(&f.profile, &scope()).unwrap();
        let threads = f.profile.metadata.load_comments(&workspace).unwrap();
        assert_eq!(threads.len(), 1);
        let thread = &threads[0];
        assert_eq!((thread.file_path.as_str(), thread.body.as_str(), thread.status.as_str()), ("a.md", "tighten this", "open"));
        let text = "Café au lait. The quick brown fox. End.";
        let start = text.find("quick brown").unwrap() as i64;
        assert_eq!((thread.anchor.range.start, thread.anchor.range.end), (start, start + 11));
        assert_eq!(start, 19, "the é is two bytes");
        assert_eq!((thread.anchor.prefix.as_str(), thread.anchor.suffix.as_str()), ("Café au lait. The ", " fox. End."));
        assert_eq!(thread.anchor.selected_text, "quick brown");
    }

    #[test]
    fn the_context_never_splits_a_character() {
        let long = format!("{}X{}", "é".repeat(100), "é".repeat(100));
        let range = find_passage(&long, "X", 1).unwrap();
        let anchor = anchor_for(&long, range, "X");
        assert!(anchor.prefix.chars().all(|c| c == 'é') && anchor.suffix.chars().all(|c| c == 'é'));
        assert!(anchor.prefix.len() <= CONTEXT_BYTES && anchor.suffix.len() <= CONTEXT_BYTES);
    }

    #[test]
    fn a_passage_that_is_missing_or_ambiguous_is_refused_unless_an_occurrence_is_chosen() {
        let f = fixture();
        let path = note(&f, "a.md", "one two one");
        assert!(add(&f.profile, &path, "three", 1, "x").is_err());
        assert!(add(&f.profile, &path, "one", 3, "x").is_err());
        assert!(add(&f.profile, &path, "one", 0, "x").is_err());
        add(&f.profile, &path, "one", 2, "second").unwrap();
        let workspace = workspace_id(&f.profile, &scope()).unwrap();
        assert_eq!(f.profile.metadata.load_comments(&workspace).unwrap()[0].anchor.range.start, 8);
        assert!(add(&f.profile, &path, "one", 1, "   ").is_err(), "an empty comment");
    }

    #[test]
    fn ls_shows_open_comments_of_a_note_and_resolved_ones_with_all() {
        let f = fixture();
        let a = note(&f, "a.md", "alpha beta");
        let b = note(&f, "b.md", "gamma delta");
        add(&f.profile, &a, "alpha", 1, "on a").unwrap();
        add(&f.profile, &b, "delta", 1, "on b").unwrap();
        let workspace = workspace_id(&f.profile, &scope()).unwrap();
        let id = f.profile.metadata.load_comments(&workspace).unwrap()[0].id.clone();
        change(&f.profile, &scope(), &id[..6], Change::Status("resolved"), false).unwrap();

        let open = ls(&f.profile, &scope(), None, false, false).unwrap();
        assert!(open.contains("on b") && !open.contains("on a"), "{open}");
        let of_a = ls(&f.profile, &scope(), Some(&a), true, false).unwrap();
        assert!(of_a.contains("on a") && of_a.contains("resolved") && !of_a.contains("on b"), "{of_a}");
        let rows: Vec<serde_json::Value> = serde_json::from_str(&ls(&f.profile, &scope(), None, true, true).unwrap()).unwrap();
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn while_the_app_runs_comments_can_be_listed_but_not_changed() {
        let f = fixture();
        let a = note(&f, "a.md", "alpha beta");
        add(&f.profile, &a, "alpha", 1, "c").unwrap();
        let workspace = workspace_id(&f.profile, &scope()).unwrap();
        let id = f.profile.metadata.load_comments(&workspace).unwrap()[0].id.clone();

        let listed = run_with(&f.profile, &CommentsCommand::Ls { note: None, all: false, json: false, scope: scope() }, true);
        assert!(listed.unwrap().contains("alpha"));
        let refused = run_with(&f.profile, &CommentsCommand::Rm { id: id.clone(), scope: scope() }, true);
        assert!(refused.unwrap_err().contains("Quit it first"));
        let adding = CommentsCommand::Add { note: a, text: "beta".into(), occurrence: 1, body: vec!["x".into()] };
        assert!(run_with(&f.profile, &adding, true).is_err());
        assert_eq!(f.profile.metadata.load_comments(&workspace).unwrap().len(), 1, "nothing changed");
    }

    #[test]
    fn reopen_and_rm_change_the_saved_threads() {
        let f = fixture();
        let a = note(&f, "a.md", "alpha beta");
        add(&f.profile, &a, "alpha", 1, "c").unwrap();
        let workspace = workspace_id(&f.profile, &scope()).unwrap();
        let id = f.profile.metadata.load_comments(&workspace).unwrap()[0].id.clone();
        change(&f.profile, &scope(), &id, Change::Status("resolved"), false).unwrap();
        change(&f.profile, &scope(), &id, Change::Status("open"), false).unwrap();
        assert_eq!(f.profile.metadata.load_comments(&workspace).unwrap()[0].status, "open");
        change(&f.profile, &scope(), &id, Change::Remove, false).unwrap();
        assert!(f.profile.metadata.load_comments(&workspace).unwrap().is_empty());
        assert!(change(&f.profile, &scope(), "zzzz", Change::Remove, false).is_err());
    }
}
