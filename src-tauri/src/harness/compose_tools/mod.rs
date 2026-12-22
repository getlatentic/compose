//! What chat agents can ask of Compose beyond their own file tools: search,
//! version history, past chats, comments, and PDF export. The harness serves
//! them as one tool server, named `compose`, scoped to the run's workspace.
//!
//! Every path an agent gives or gets is relative to that workspace. A full path
//! would let an agent in a review run reach the real note instead of its copy.

mod export;
mod reads;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ::harness::{FnTool, ToolServer};
use serde_json::{json, Value};

use crate::cli::profile::Profile;
use crate::export::main_thread::MainThread;
use crate::workspace::sanitize_relative_path;

pub const SERVER: &str = "compose";
/// The most one result carries, so no call can fill the model's context.
const MAX_RESULT_BYTES: usize = 24_000;

/// What the process running the chat provides.
#[derive(Clone)]
pub struct ToolHost {
    pub profile_dir: PathBuf,
    /// PDF pages are drawn on the main thread; without it there is no export.
    pub main_thread: Option<MainThread>,
}

/// One run's workspace.
pub struct ToolScope {
    pub host: ToolHost,
    pub workspace_id: String,
    /// The workspace's own folder.
    pub root: PathBuf,
    /// The folder the agent works in: the root, or its copy in a review run.
    pub view: PathBuf,
}

impl ToolScope {
    fn profile(&self) -> Result<Profile, String> {
        Profile::open(&self.host.profile_dir)
    }

    /// `relative` under `base`; an empty name is `base` itself. Nothing outside
    /// it can be named, through `..`, a full path or a link.
    fn within(base: &Path, relative: &str) -> Result<PathBuf, String> {
        let relative = relative.trim().trim_matches('/');
        if relative.is_empty() || relative == "." {
            return Ok(base.to_path_buf());
        }
        let path = base.join(sanitize_relative_path(relative)?);
        let outside = |path: &Path| path.canonicalize().ok().zip(base.canonicalize().ok()).is_some_and(|(p, b)| !p.starts_with(b));
        if outside(&path) {
            return Err(format!("{relative} is outside the workspace"));
        }
        Ok(path)
    }
}

/// A tool's arguments, read by name.
struct Args(Value);

impl Args {
    fn text(&self, key: &str) -> Option<&str> {
        self.0[key].as_str()
    }

    fn required(&self, key: &str) -> Result<&str, String> {
        self.text(key).filter(|value| !value.trim().is_empty()).ok_or_else(|| format!("give {key:?}"))
    }

    fn number(&self, key: &str) -> Option<usize> {
        self.0[key].as_u64().and_then(|n| usize::try_from(n).ok())
    }
}

/// `result` cut to what one call may carry, saying that it was cut.
fn capped(result: String) -> String {
    if result.len() <= MAX_RESULT_BYTES {
        return result;
    }
    let end = (0..=MAX_RESULT_BYTES).rev().find(|&i| result.is_char_boundary(i)).unwrap_or(0);
    format!("{}\n[cut: {} more bytes; ask for less]", &result[..end], result.len() - end)
}

type Run = fn(&ToolScope, &Args) -> Result<String, String>;

struct Tool {
    name: &'static str,
    description: &'static str,
    /// The schema's properties, and which of them must be given.
    params: fn() -> (Value, &'static [&'static str]),
    run: Run,
}

/// The server offering `scope`'s workspace to one run.
///
/// Every tool counts as read-only, export included: it adds a new file and
/// changes no note, so a read-only chat may still be asked for a PDF.
pub fn server(scope: ToolScope) -> ToolServer {
    let export = scope.host.main_thread.is_some().then_some(export::TOOL);
    let scope = Arc::new(scope);
    reads::TOOLS.iter().chain(export.as_ref()).fold(ToolServer::new(SERVER), |server, tool| {
        let (properties, required) = (tool.params)();
        let schema = json!({ "type": "object", "properties": properties, "required": required });
        let (scope, run) = (Arc::clone(&scope), tool.run);
        server.with_tool(FnTool::new(tool.name, tool.description, schema, move |args| run(&scope, &Args(args)).map(capped)).as_read_only())
    })
}

/// Claude Code asks before calling a host's tool, and a chat run has nobody to
/// ask. These only look, or add a new file, so they are allowed up front.
pub fn allow_in_claude(extra_args: &mut Vec<String>) {
    let ours = format!("mcp__{}", SERVER);
    match extra_args.iter().position(|arg| arg == "--allowedTools").and_then(|at| extra_args.get_mut(at + 1)) {
        Some(allowed) => *allowed = format!("{allowed},{ours}"),
        None => extra_args.extend(["--allowedTools".to_owned(), ours]),
    }
}
