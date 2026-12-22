//! Holds an Ask run to reading.
//!
//! `RunMode::Ask` alone does not: Claude and Codex take their permissions from
//! the flags a host passes and, failing those, from the user's own settings.

use harness::{CLAUDE_HARNESS_ID, CODEX_HARNESS_ID};

/// Claude's built-ins a question may use: none writes or runs anything.
/// `AskUserQuestion` draws the chat's answer chips.
const CLAUDE_TOOLS: &str = "Read,Glob,Grep,WebSearch,WebFetch,AskUserQuestion";
/// Those it may use unasked. An attached note can sit outside the workspace,
/// so reading is not held to the run's folder.
const CLAUDE_ALLOWED: &str = "Read,Glob,Grep,WebSearch,WebFetch";

/// Rewrite a run's extra flags so an agent asked a question can only read.
pub fn restrict(harness_id: &str, extra_args: &mut Vec<String>) {
    if harness_id == CLAUDE_HARNESS_ID {
        without(extra_args, &["--permission-mode", "--tools", "--allowedTools", "--allowed-tools"]);
        extra_args.retain(|arg| !arg.contains("dangerously-skip-permissions"));
        // `dontAsk` refuses whatever would prompt: a headless run has no one to
        // answer, and the user's own default mode would otherwise apply.
        let ours = ["--tools", CLAUDE_TOOLS, "--permission-mode", "dontAsk", "--allowedTools", CLAUDE_ALLOWED];
        extra_args.extend(ours.map(str::to_owned));
    } else if harness_id == CODEX_HARNESS_ID {
        without(extra_args, &["--sandbox", "-s"]);
        extra_args.retain(|arg| arg != "--full-auto" && arg != "--dangerously-bypass-approvals-and-sandbox");
        extra_args.extend(["-c".to_owned(), "sandbox_mode=\"read-only\"".to_owned()]);
    }
}

/// Drop each of `flags` with its values, in either spelling (`--x a b`, `--x=a`).
fn without(args: &mut Vec<String>, flags: &[&str]) {
    let mut in_value = false;
    args.retain(|arg| {
        if arg.starts_with('-') {
            let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
            let dropped = flags.contains(&name);
            in_value = dropped && !arg.contains('=');
            return !dropped;
        }
        !in_value
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restricted(harness: &str, given: &[&str]) -> Vec<String> {
        let mut args = given.iter().map(|arg| (*arg).to_owned()).collect();
        restrict(harness, &mut args);
        args
    }

    fn value<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
        args.windows(2).filter(|pair| pair[0] == flag).map(|pair| pair[1].as_str()).collect()
    }

    #[test]
    fn claude_gets_only_reading_tools_and_refuses_the_rest() {
        let args = restricted(CLAUDE_HARNESS_ID, &["--permission-mode", "bypassPermissions"]);
        assert_eq!(value(&args, "--permission-mode"), ["dontAsk"]);
        assert_eq!(value(&args, "--tools"), ["Read,Glob,Grep,WebSearch,WebFetch,AskUserQuestion"]);
        assert_eq!(value(&args, "--allowedTools"), ["Read,Glob,Grep,WebSearch,WebFetch"]);
    }

    #[test]
    fn no_flag_a_host_sends_can_widen_a_claude_question() {
        let given = [
            "--permission-mode=acceptEdits",
            "--dangerously-skip-permissions",
            "--tools",
            "default",
            "--allowedTools",
            "Bash,mcp__compose",
            "--verbose",
        ];
        let args = restricted(CLAUDE_HARNESS_ID, &given);
        let all = args.join(" ");
        assert!(!all.contains("acceptEdits") && !all.contains("dangerously") && !all.contains("Bash"), "{all}");
        assert_eq!(value(&args, "--tools").len(), 1);
        assert!(args.contains(&"--verbose".to_owned()));
    }

    #[test]
    fn codex_is_held_to_its_read_only_sandbox() {
        let args = restricted(CODEX_HARNESS_ID, &["--full-auto", "--dangerously-bypass-approvals-and-sandbox"]);
        assert_eq!(args, ["-c", "sandbox_mode=\"read-only\""]);
    }

    #[test]
    fn other_agents_keep_their_flags() {
        assert_eq!(restricted("bob", &["--x"]), ["--x"]);
    }
}
