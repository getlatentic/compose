//! `compose ask`: put a question to an agent about a workspace's notes, print
//! the answer as it streams, and keep the conversation in the app's history.
//!
//! The run is read-only (the app's Ask mode, no edit guard) unless `--edit` or
//! `--direct` lets the agent change notes. `--edit` works on a copy of the
//! workspace and reviews each change before it lands; `--direct` edits in
//! place and leaves each note's earlier version to restore.

use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::agents_commands::prepare;
use super::chat_commands::{find, workspace_id, Scope};
use super::chat_prompt::{prompt_with_context, AttachedFile, Turn};
use super::profile::Profile;
use super::review_commands::{list_direct_run, review_clone_run, Applying, Reviewed};
use crate::export::main_thread::MainThread;
use crate::db::conversations::ConversationMessageRecord;
use crate::files::other_encodings::read_text;
use crate::harness::chat_event::ChatEvent;
use crate::harness::run_mode::{ApprovalMode, ChatMode};
use crate::harness::compose_tools::ToolHost;
use crate::harness::runner::{start_run, EventSink, HarnessRunRequest, RunnerState};
use crate::review::{EditGuard, ReviewSessionStore};

#[derive(Debug, clap::Args)]
pub struct AskArgs {
    /// The question. Several words are joined with spaces.
    pub question: Vec<String>,
    /// Read the question from standard input instead.
    #[arg(long, conflicts_with = "question")]
    pub stdin: bool,
    /// Attach a note to the question (repeat for several).
    #[arg(short, long = "file", value_name = "NOTE")]
    pub files: Vec<PathBuf>,
    /// Continue this conversation (its id, or the start of it).
    #[arg(short, long, value_name = "ID")]
    pub conversation: Option<String>,
    /// Which agent answers: `claude`, `codex`, `bob`, or a custom agent's `custom:…` id.
    #[arg(short, long, value_name = "ID")]
    pub agent: Option<String>,
    /// The model the agent uses. Default: the agent's own.
    #[arg(short, long)]
    pub model: Option<String>,
    /// Let the agent edit notes, on a copy of the workspace; each change is shown and applied or not.
    #[arg(long, conflicts_with = "direct")]
    pub edit: bool,
    /// Let the agent edit notes in place; `compose versions` and `restore` undo it.
    #[arg(long)]
    pub direct: bool,
    /// With --edit or --direct, let the agent use the connectors set up in it (mail, calendar, …). Claude runs them without asking.
    #[arg(long)]
    pub connectors: bool,
    /// With --edit, apply every change without asking (except notes you changed during the run).
    #[arg(long, requires = "edit")]
    pub apply: bool,
    /// Give up after this many seconds.
    #[arg(long, default_value_t = 900)]
    pub timeout: u64,
    #[command(flatten)]
    pub scope: Scope,
}

/// What a finished run left behind.
struct Answer {
    text: String,
}

pub fn ask(profile: &Profile, args: &AskArgs, main_thread: Option<MainThread>) -> Result<String, String> {
    let question = question_text(args)?;
    let workspace = workspace_id(profile, &args.scope)?;
    let files = attached_files(profile, &args.files, &workspace)?;
    let (continued, prior) = prior_turns(profile, &workspace, args.conversation.as_deref())?;

    let turns: Vec<Turn<'_>> = prior.iter().map(|message| Turn { is_user: message.role == "user", content: &message.content }).collect();
    let prompt = prompt_with_context(&question, &files, &turns);
    prepare(profile)?;
    let agent = args.agent.clone().unwrap_or_else(|| ::harness::DEFAULT_HARNESS_ID.to_owned());

    let extra_args = permission_flags(args, &agent)?;

    let (chat_mode, approval_mode, edit_guard) = match (args.edit, args.direct) {
        (true, _) => (ChatMode::Code, ApprovalMode::AutoEdit, EditGuard::Clone),
        (_, true) => (ChatMode::Code, ApprovalMode::AutoEdit, EditGuard::Snapshot),
        _ => (ChatMode::Ask, ApprovalMode::Default, EditGuard::None),
    };
    let request = HarnessRunRequest {
        folders: Vec::new(),
        approval_mode,
        chat_mode,
        context_file_paths: files.iter().map(|file| file.path.clone()).collect(),
        prompt,
        run_id: format!("cli-{}", uuid::Uuid::new_v4()),
        workspace_id: workspace.clone(),
        harness_id: agent.clone(),
        model: args.model.clone(),
        effort: None,
        max_turns: None,
        edit_guard,
        sandbox_files: Vec::new(),
        extra_args,
        extra_instructions: None,
        binary_path: None,
        use_connectors: args.connectors,
    };
    let run_id = request.run_id.clone();
    let reviews = ReviewSessionStore::default();
    let tools = ToolHost { profile_dir: profile.dir.clone(), main_thread };
    let answer = run_to_the_end(profile, &reviews, tools, request, Duration::from_secs(args.timeout))?;
    let edits = finish_edits(profile, &reviews, &run_id, args)?;

    let mut messages = prior;
    messages.push(record("user", &question));
    messages.push(record("assistant", &answer.text));
    let context: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
    let conversation_id = match continued {
        Some(id) => id,
        None => profile.metadata.new_conversation(&workspace, &agent)?,
    };
    profile.metadata.save_conversation(&workspace, &conversation_id, messages, context)?;
    let kept = format!("\nconversation {}", &conversation_id[..8.min(conversation_id.len())]);
    let Reviewed { summary, has_failed } = edits;
    let told = if summary.is_empty() { kept } else { format!("\n{summary}{kept}") };
    if has_failed { Err(told) } else { Ok(told) }
}

/// What an editing run changed: reviewed and applied (`--edit`) or listed
/// (`--direct`). Empty for a read-only run.
fn finish_edits(profile: &Profile, reviews: &ReviewSessionStore, run_id: &str, args: &AskArgs) -> Result<Reviewed, String> {
    let stdin_is_terminal = std::io::stdin().is_terminal();
    let (mut input, mut out) = (std::io::stdin().lock(), std::io::stdout());
    let reviewed = if args.edit {
        let policy = Applying::choose(args.apply, stdin_is_terminal);
        review_clone_run(profile, reviews, run_id, policy, &mut input, &mut out)?
    } else if args.direct {
        Reviewed { summary: list_direct_run(profile, reviews, run_id, &mut out)?, has_failed: false }
    } else {
        return Ok(Reviewed { summary: String::new(), has_failed: false });
    };
    reviews.close(run_id);
    Ok(reviewed)
}

/// The permission flags an `ask` adds to its run.
fn permission_flags(args: &AskArgs, agent: &str) -> Result<Vec<String>, String> {
    if !args.connectors {
        return Ok(Vec::new());
    }
    if !(args.edit || args.direct) {
        return Err("--connectors needs --edit or --direct: a read-only run never gets them".to_owned());
    }
    // A headless run has no one to approve a call; the app runs Claude the same way.
    let unasked = (agent == ::harness::CLAUDE_HARNESS_ID).then_some(["--permission-mode", "bypassPermissions"]);
    Ok(unasked.into_iter().flatten().map(str::to_owned).collect())
}

fn question_text(args: &AskArgs) -> Result<String, String> {
    let text = if args.stdin {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map_err(|error| format!("could not read standard input: {error}"))?;
        text
    } else {
        args.question.join(" ")
    };
    if text.trim().is_empty() {
        return Err("nothing to ask: give the question, or --stdin".to_owned());
    }
    Ok(text)
}

fn attached_files(profile: &Profile, notes: &[PathBuf], workspace: &str) -> Result<Vec<AttachedFile>, String> {
    notes
        .iter()
        .map(|note| {
            let located = profile.locate(note)?;
            if located.workspace_id != workspace {
                return Err(format!("{} is not in the workspace being asked about", note.display()));
            }
            let read = read_text(&located.root.join(&located.relative)).map_err(|error| format!("{}: {error}", note.display()))?;
            if let Some(conversion) = read.conversion {
                eprintln!("compose: converted {}: {conversion}", note.display());
            }
            Ok(AttachedFile { path: located.relative, text: read.text })
        })
        .collect()
}

/// The conversation to continue (none for a new one) and what it already said.
fn prior_turns(profile: &Profile, workspace: &str, id: Option<&str>) -> Result<(Option<String>, Vec<ConversationMessageRecord>), String> {
    let Some(id) = id else {
        return Ok((None, Vec::new()));
    };
    let chat = find(profile, workspace, id)?;
    let snapshot = profile
        .metadata
        .load_conversation(workspace, &chat.conversation_id)?
        .ok_or_else(|| format!("conversation {} is gone", chat.conversation_id))?;
    Ok((Some(chat.conversation_id), snapshot.messages))
}

fn record(role: &str, content: &str) -> ConversationMessageRecord {
    ConversationMessageRecord {
        message_id: uuid::Uuid::new_v4().to_string(),
        role: role.to_owned(),
        content: content.to_owned(),
        trace_json: None,
        stats_json: None,
        run_status: None,
        excerpt_json: None,
        created_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64),
    }
}

/// Start the run on the app's runner.
fn run_to_the_end(profile: &Profile, review: &ReviewSessionStore, tools: ToolHost, request: HarnessRunRequest, limit: Duration) -> Result<Answer, String> {
    let run_id = request.run_id.clone();
    let runner = RunnerState::default();
    runner.set_tool_host(tools);
    collect_answer(
        |sink| start_run(request, &profile.registry, &runner, &profile.metadata, review, sink),
        || {
            let _ = runner.cancel(&run_id);
        },
        limit,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

/// Start a run with `start`, write the answer to `out` as it arrives (tool
/// activity goes to `notes`, so the answer pipes cleanly) and return it once
/// the run exits. `stop` ends a run that outlives `limit`.
fn collect_answer(
    start: impl FnOnce(EventSink) -> Result<(), String>,
    stop: impl FnOnce(),
    limit: Duration,
    out: &mut dyn Write,
    notes: &mut dyn Write,
) -> Result<Answer, String> {
    let (events, arrived) = channel::<ChatEvent>();
    let sink: EventSink = Arc::new(move |event| {
        let _ = events.send(event.clone());
    });
    start(sink)?;

    let deadline = Instant::now() + limit;
    let mut text = String::new();
    let mut failure: Option<String> = None;
    let mut last_status: Option<String> = None;
    loop {
        match arrived.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(ChatEvent::Text { delta, .. }) => {
                let _ = write!(out, "{delta}");
                let _ = out.flush();
                text.push_str(&delta);
            }
            Ok(ChatEvent::ToolStart { name, .. }) => {
                let _ = writeln!(notes, "· {name}");
            }
            Ok(ChatEvent::Activity { message, .. }) => {
                let _ = writeln!(notes, "{message}");
                last_status = Some(message);
            }
            Ok(ChatEvent::Error { message, .. }) => failure = Some(message),
            Ok(ChatEvent::Exited { cancelled, .. }) => {
                return match (failure, cancelled) {
                    (Some(message), _) => Err(message),
                    (None, true) => Err("the run was cancelled".to_owned()),
                    (None, false) if text.trim().is_empty() => Err(match last_status {
                        Some(status) => format!("the agent gave no answer; it said: {}", status.trim()),
                        None => "the agent gave no answer".to_owned(),
                    }),
                    (None, false) => Ok(Answer { text }),
                };
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                stop();
                return Err(format!("no answer within {} seconds; the run was stopped", limit.as_secs()));
            }
            Err(RecvTimeoutError::Disconnected) => return Err("the run ended without a result".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn run_id() -> String {
        "r".to_owned()
    }

    fn feeding(events: Vec<ChatEvent>) -> impl FnOnce(EventSink) -> Result<(), String> {
        move |sink| {
            for event in &events {
                sink(event);
            }
            Ok(())
        }
    }

    fn collect(events: Vec<ChatEvent>) -> (Result<Answer, String>, String, String) {
        let (mut out, mut notes) = (Vec::new(), Vec::new());
        let result = collect_answer(feeding(events), || {}, Duration::from_secs(5), &mut out, &mut notes);
        (result, String::from_utf8(out).unwrap(), String::from_utf8(notes).unwrap())
    }

    fn exited(cancelled: bool) -> ChatEvent {
        ChatEvent::Exited { run_id: run_id(), exit_code: Some(0), cancelled }
    }

    fn text(delta: &str) -> ChatEvent {
        ChatEvent::Text { run_id: run_id(), delta: delta.to_owned() }
    }

    fn asked(words: &[&str]) -> Result<Vec<String>, String> {
        #[derive(clap::Parser)]
        struct Line {
            #[command(flatten)]
            args: AskArgs,
        }
        let line = <Line as clap::Parser>::try_parse_from([&["ask"], words].concat()).expect("flags");
        permission_flags(&line.args, ::harness::CLAUDE_HARNESS_ID)
    }

    #[test]
    fn connectors_need_an_editing_run_and_claude_then_runs_them_unasked() {
        assert!(asked(&["q"]).unwrap().is_empty());
        assert!(asked(&["--direct", "q"]).unwrap().is_empty());
        assert!(asked(&["--connectors", "q"]).unwrap_err().contains("--edit or --direct"));
        assert_eq!(asked(&["--connectors", "--direct", "q"]).unwrap(), ["--permission-mode", "bypassPermissions"]);
    }

    #[test]
    fn the_answer_streams_to_out_and_tools_go_to_the_notes() {
        let tool = ChatEvent::ToolStart {
            run_id: run_id(),
            tool_call_id: "t".into(),
            name: "read".into(),
            input: None,
            tool_kind: ::harness::ToolKind::Execute,
        };
        let (result, out, notes) = collect(vec![ChatEvent::Started { run_id: run_id() }, tool, text("Hel"), text("lo"), exited(false)]);
        assert_eq!(result.unwrap().text, "Hello");
        assert_eq!((out.as_str(), notes.as_str()), ("Hello", "· read\n"));
    }

    #[test]
    fn a_failed_run_reports_its_error_even_after_some_text() {
        let error = ChatEvent::Error { run_id: run_id(), message: "not signed in".into() };
        let (result, ..) = collect(vec![text("partial"), error, exited(false)]);
        assert_eq!(result.err().as_deref(), Some("not signed in"));
    }

    #[test]
    fn a_cancelled_run_and_one_with_no_text_are_not_answers() {
        assert!(collect(vec![text("x"), exited(true)]).0.is_err());
        assert!(collect(vec![exited(false)]).0.is_err());
    }

    #[test]
    fn a_silent_agent_is_reported_with_what_it_last_said() {
        let said = ChatEvent::Activity { run_id: run_id(), message: "Not logged in · Please run /login\n".into() };
        let (result, _, notes) = collect(vec![said, exited(false)]);
        assert_eq!(result.err().as_deref(), Some("the agent gave no answer; it said: Not logged in · Please run /login"));
        assert!(notes.contains("Not logged in"));
    }

    #[test]
    fn a_run_that_starts_badly_is_an_error_and_a_silent_one_is_stopped_at_the_limit() {
        let (mut out, mut notes) = (Vec::new(), Vec::new());
        let refused = collect_answer(|_| Err("unknown agent".into()), || {}, Duration::from_secs(1), &mut out, &mut notes);
        assert_eq!(refused.err().as_deref(), Some("unknown agent"));

        let stopped = Cell::new(false);
        let (keep_open_tx, keep_open_rx) = std::sync::mpsc::channel::<EventSink>();
        let silent = collect_answer(
            |sink| {
                keep_open_tx.send(sink).unwrap();
                Ok(())
            },
            || stopped.set(true),
            Duration::from_millis(50),
            &mut out,
            &mut notes,
        );
        assert!(silent.is_err() && stopped.get(), "the run is stopped when it outlives the limit");
        drop(keep_open_rx);
    }

    #[test]
    fn an_attached_note_in_an_older_encoding_is_converted() {
        let f = crate::cli::profile::fixture::fixture();
        let note = f.workspace.path().join("old.md");
        std::fs::write(&note, b"Le caf\xe9 pr\xe9f\xe9r\xe9").unwrap();
        let workspace = f.profile.locate(&note).unwrap().workspace_id;
        let attached = attached_files(&f.profile, &[note], &workspace).unwrap();
        assert_eq!(attached[0].text, "Le café préféré");
    }
}
