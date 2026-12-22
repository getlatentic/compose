//! `compose chat`: the conversations the app keeps for a workspace — listed,
//! read, renamed, archived and deleted. A conversation `compose ask` starts
//! shows up in the app's history, and the other way round.

use crate::cli::exit::missing;
use std::path::PathBuf;

use serde::Serialize;

use super::profile::Profile;
use super::utc::format_utc;
use crate::db::conversations::{ConversationSnapshot, ConversationSummary};

/// The workspace a chat command is about.
#[derive(Debug, clap::Args)]
pub struct Scope {
    /// Use the workspace this folder is in. Default: the one open in Compose.
    #[arg(short, long, value_name = "FOLDER")]
    pub workspace: Option<PathBuf>,
}

#[derive(Debug, clap::Subcommand)]
pub enum ChatCommand {
    /// Ask an agent about a workspace's notes (read-only), and keep the chat.
    Ask(crate::cli::ask_command::AskArgs),
    /// List conversations, newest first.
    Ls {
        /// Include archived conversations.
        #[arg(long)]
        all: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        scope: Scope,
    },
    /// Print a conversation.
    Show {
        /// The conversation's id, or the start of it.
        id: String,
        /// Print JSON.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        scope: Scope,
    },
    /// Give a conversation a title.
    Rename {
        id: String,
        title: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// File a conversation away, or bring it back with --undo.
    Archive {
        id: String,
        #[arg(long)]
        undo: bool,
        #[command(flatten)]
        scope: Scope,
    },
    /// Copy a conversation, to take it a different way.
    Duplicate {
        id: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Delete a conversation into Compose's recoverable trash.
    Rm {
        id: String,
        #[command(flatten)]
        scope: Scope,
    },
}

pub fn run(profile: &Profile, command: &ChatCommand) -> Result<String, String> {
    match command {
        ChatCommand::Ask(args) => crate::cli::ask_command::ask(profile, args, None),
        ChatCommand::Ls { all, json, scope } => ls(profile, scope, *all, *json),
        ChatCommand::Show { id, json, scope } => show(profile, scope, id, *json),
        ChatCommand::Rename { id, title, scope } => rename(profile, scope, id, title),
        ChatCommand::Archive { id, undo, scope } => archive(profile, scope, id, !undo),
        ChatCommand::Duplicate { id, scope } => duplicate(profile, scope, id),
        ChatCommand::Rm { id, scope } => rm(profile, scope, id),
    }
}

/// The workspace `scope` names, else the one open in Compose.
pub fn workspace_id(profile: &Profile, scope: &Scope) -> Result<String, String> {
    if let Some(folder) = &scope.workspace {
        return Ok(profile.locate(folder)?.workspace_id);
    }
    profile
        .registry
        .list()?
        .active_workspace_id
        .ok_or_else(|| "no workspace is open in Compose; give one with --workspace".to_owned())
}

/// The conversation `id` names, whole or by its start while that is only one.
pub fn find(profile: &Profile, workspace: &str, id: &str) -> Result<ConversationSummary, String> {
    let mut matching: Vec<ConversationSummary> = profile
        .metadata
        .list_conversations(workspace, true)?
        .into_iter()
        .filter(|chat| !id.is_empty() && chat.conversation_id.starts_with(id))
        .collect();
    match matching.len() {
        0 => Err(missing(format!("no conversation starts with {id:?}; `compose chat ls` lists them"))),
        1 => Ok(matching.remove(0)),
        _ => Err(missing(format!("{id:?} starts more than one conversation; give more of its id"))),
    }
}

#[derive(Serialize)]
struct Row<'a> {
    id: &'a str,
    title: &'a str,
    updated_at: i64,
    messages: i64,
    archived: bool,
    agent: Option<&'a str>,
}

fn ls(profile: &Profile, scope: &Scope, all: bool, json: bool) -> Result<String, String> {
    let workspace = workspace_id(profile, scope)?;
    let chats = profile.metadata.list_conversations(&workspace, all)?;
    let rows: Vec<Row> = chats
        .iter()
        .map(|chat| Row {
            id: &chat.conversation_id,
            title: &chat.title,
            updated_at: chat.updated_at,
            messages: chat.message_count,
            archived: chat.archived,
            agent: chat.harness_id.as_deref(),
        })
        .collect();
    if json {
        return serde_json::to_string_pretty(&rows).map_err(|error| error.to_string());
    }
    Ok(rows
        .iter()
        .map(|row| {
            let archived = if row.archived { "  (archived)" } else { "" };
            format!("{}  {}  {:>3} msgs  {}{archived}", short(row.id), format_utc(row.updated_at), row.messages, row.title)
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn show(profile: &Profile, scope: &Scope, id: &str, json: bool) -> Result<String, String> {
    let workspace = workspace_id(profile, scope)?;
    let chat = find(profile, &workspace, id)?;
    let snapshot = profile
        .metadata
        .load_conversation(&workspace, &chat.conversation_id)?
        .ok_or_else(|| format!("conversation {} is gone", chat.conversation_id))?;
    if json {
        return serde_json::to_string_pretty(&snapshot).map_err(|error| error.to_string());
    }
    Ok(transcript(&chat.title, &snapshot))
}

fn transcript(title: &str, snapshot: &ConversationSnapshot) -> String {
    let turns: Vec<String> = snapshot
        .messages
        .iter()
        .map(|message| {
            let speaker = if message.role == "user" { "User" } else { "Assistant" };
            format!("{speaker}: {}", message.content.trim())
        })
        .collect();
    format!("# {title}\n\n{}", turns.join("\n\n"))
}

fn rename(profile: &Profile, scope: &Scope, id: &str, title: &str) -> Result<String, String> {
    let workspace = workspace_id(profile, scope)?;
    let chat = find(profile, &workspace, id)?;
    profile.metadata.rename_conversation(&workspace, &chat.conversation_id, Some(title.to_owned()))?;
    Ok(format!("renamed {} to {title:?}", short(&chat.conversation_id)))
}

fn archive(profile: &Profile, scope: &Scope, id: &str, archived: bool) -> Result<String, String> {
    let workspace = workspace_id(profile, scope)?;
    let chat = find(profile, &workspace, id)?;
    profile.metadata.set_conversation_archived(&workspace, &chat.conversation_id, archived)?;
    Ok(format!("{} {}", if archived { "archived" } else { "restored" }, short(&chat.conversation_id)))
}

fn duplicate(profile: &Profile, scope: &Scope, id: &str) -> Result<String, String> {
    let workspace = workspace_id(profile, scope)?;
    let chat = find(profile, &workspace, id)?;
    let copy = profile.metadata.duplicate_conversation(&workspace, &chat.conversation_id)?;
    Ok(short(&copy).to_owned())
}

fn rm(profile: &Profile, scope: &Scope, id: &str) -> Result<String, String> {
    let workspace = workspace_id(profile, scope)?;
    let chat = find(profile, &workspace, id)?;
    profile.metadata.delete_conversation(&workspace, &chat.conversation_id)?;
    Ok(format!("deleted {} (kept in Compose's recoverable trash)", short(&chat.conversation_id)))
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::fixture;
    use super::*;
    use crate::db::conversations::ConversationMessageRecord;

    fn message(role: &str, content: &str) -> ConversationMessageRecord {
        ConversationMessageRecord {
            message_id: uuid::Uuid::new_v4().to_string(),
            role: role.to_owned(),
            content: content.to_owned(),
            trace_json: None,
            stats_json: None,
            run_status: None,
            excerpt_json: None,
            created_at: 1,
        }
    }

    fn scope() -> Scope {
        Scope { workspace: None }
    }

    fn chat(f: &super::super::profile::fixture::Fixture, id: &str, question: &str) -> String {
        let workspace = workspace_id(&f.profile, &scope()).unwrap();
        f.profile.metadata.save_conversation(&workspace, id, vec![message("user", question), message("assistant", "an answer")], vec![]).unwrap();
        workspace
    }

    #[test]
    fn ls_lists_conversations_titled_from_their_first_message() {
        let f = fixture();
        chat(&f, "aaaaaaaa-1111", "What is a monad?");
        let text = ls(&f.profile, &scope(), false, false).unwrap();
        assert!(text.starts_with("aaaaaaaa") && text.contains("What is a monad?") && text.contains("2 msgs"), "{text}");
        let rows: Vec<serde_json::Value> = serde_json::from_str(&ls(&f.profile, &scope(), false, true).unwrap()).unwrap();
        assert_eq!(rows[0]["id"], "aaaaaaaa-1111");
    }

    #[test]
    fn show_prints_the_turns_by_id_prefix() {
        let f = fixture();
        chat(&f, "aaaaaaaa-1111", "Why?");
        let text = show(&f.profile, &scope(), "aaaa", false).unwrap();
        assert_eq!(text, "# Why?\n\nUser: Why?\n\nAssistant: an answer");
    }

    #[test]
    fn rename_archive_and_rm_change_the_app_history() {
        let f = fixture();
        let workspace = chat(&f, "aaaaaaaa-1111", "Why?");
        rename(&f.profile, &scope(), "aaaa", "Monads").unwrap();
        assert_eq!(f.profile.metadata.list_conversations(&workspace, false).unwrap()[0].title, "Monads");

        archive(&f.profile, &scope(), "aaaa", true).unwrap();
        assert!(f.profile.metadata.list_conversations(&workspace, false).unwrap().is_empty());
        assert_eq!(f.profile.metadata.list_conversations(&workspace, true).unwrap().len(), 1);
        archive(&f.profile, &scope(), "aaaa", false).unwrap();
        assert_eq!(f.profile.metadata.list_conversations(&workspace, false).unwrap().len(), 1);

        rm(&f.profile, &scope(), "aaaa").unwrap();
        assert!(f.profile.metadata.list_conversations(&workspace, true).unwrap().is_empty());
    }

    #[test]
    fn duplicate_makes_a_second_conversation_with_the_same_turns() {
        let f = fixture();
        let workspace = chat(&f, "aaaaaaaa-1111", "Why?");
        let copy = duplicate(&f.profile, &scope(), "aaaa").unwrap();
        let chats = f.profile.metadata.list_conversations(&workspace, false).unwrap();
        assert_eq!(chats.len(), 2);
        let copied = chats.iter().find(|chat| chat.conversation_id.starts_with(&copy)).expect("the copy");
        assert_eq!(copied.message_count, 2);
    }

    #[test]
    fn an_unknown_ambiguous_or_empty_id_is_refused() {
        let f = fixture();
        let workspace = chat(&f, "ffff0000-1", "a");
        chat(&f, "ffff0000-2", "b");
        assert!(find(&f.profile, &workspace, "zzzz").is_err());
        assert!(find(&f.profile, &workspace, "ffff").is_err());
        assert!(find(&f.profile, &workspace, "").is_err());
        assert!(find(&f.profile, &workspace, "ffff0000-2").is_ok());
    }

    #[test]
    fn with_no_workspace_open_and_none_named_there_is_no_scope() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::open(dir.path()).unwrap();
        assert!(workspace_id(&profile, &scope()).is_err());
    }
}
