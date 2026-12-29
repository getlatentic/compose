//! Reviewing what an editing agent run changed, from `compose ask --edit`.
//!
//! The run works on a copy of the workspace, so nothing in the real notes has
//! moved yet. Each change is shown as a diff and then applied or left out. The
//! copy belongs to the process that made it, so the review happens in the same
//! command as the run: there is no separate `review` command to come back to.

use std::io::{BufRead, Write};

use super::line_diff::unified;
use super::profile::Profile;
use crate::files::diff::{FileChange, FileChangeKind};
use crate::files::respell::{respell, Renamed};
use crate::review::{apply_review_change, review_diff, snapshot_diff, Accepted, AcceptedChange, RealFolders, ReviewSessionStore};

/// Review the changes a `--edit` run made on its copy of the workspace, and
/// apply the ones `policy` picks to the real notes.
pub fn review_clone_run(
    profile: &Profile,
    reviews: &ReviewSessionStore,
    run_id: &str,
    policy: Applying,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<Reviewed, String> {
    let found = review_diff(reviews, run_id)?;
    // The command's runs are over one folder.
    let workspace_id = found.first().map(|found| found.workspace_id.clone()).unwrap_or_default();
    let changes: Vec<FileChange> = found.into_iter().map(|found| found.change).collect();
    let apply = |change: &FileChange| {
        let accepted = AcceptedChange {
            workspace_id: workspace_id.clone(),
            relative_path: change.relative_path.clone(),
        };
        let rename = |workspace_id: &str, renamed: &Renamed| {
            respell(&profile.registry, &profile.metadata, workspace_id, renamed).map_err(|error| error.to_string())
        };
        let real = RealFolders { registry: &profile.registry, metadata: &profile.metadata, rename: &rename, change: &|_, _, work| work() };
        apply_review_change(reviews, &real, run_id, &accepted)
    };
    review(&changes, policy, input, out, apply)
}

/// List the changes a `--direct` run already made to the real notes.
pub fn list_direct_run(profile: &Profile, reviews: &ReviewSessionStore, run_id: &str, out: &mut dyn Write) -> Result<String, String> {
    let changes = snapshot_diff(reviews, &profile.metadata, run_id)?;
    for change in &changes {
        show(change, out)?;
    }
    Ok(if changes.is_empty() {
        "the agent changed no notes".to_owned()
    } else {
        format!("{} note(s) changed in place; `compose versions <note>` lists the earlier versions and `compose restore` brings one back", changes.len())
    })
}

/// How the changes are decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applying {
    /// Ask about each change.
    Ask,
    /// Apply every change except those the writer edited during the run.
    All,
    /// Show the changes and apply none.
    Nothing,
}

impl Applying {
    /// `--apply` applies; otherwise a person at a terminal is asked, and a
    /// script gets the diff and no change to its notes.
    pub fn choose(apply_flag: bool, at_a_terminal: bool) -> Self {
        match (apply_flag, at_a_terminal) {
            (true, _) => Self::All,
            (false, true) => Self::Ask,
            (false, false) => Self::Nothing,
        }
    }
}

/// How a review went.
#[derive(Debug, PartialEq, Eq)]
pub struct Reviewed {
    pub summary: String,
    /// A change that was to be applied could not be.
    pub has_failed: bool,
}

impl Reviewed {
    fn well(summary: String) -> Self {
        Self { summary, has_failed: false }
    }
}

/// Show `changes` and apply the ones the policy picks, through `apply`.
/// One that cannot be applied is told, and the rest go on.
pub fn review(
    changes: &[FileChange],
    policy: Applying,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    mut apply: impl FnMut(&FileChange) -> Result<Accepted, String>,
) -> Result<Reviewed, String> {
    if changes.is_empty() {
        return Ok(Reviewed::well("the agent changed no notes".to_owned()));
    }
    let (mut applied, mut left, mut failed) = (0usize, 0usize, 0usize);
    let mut rest_all = false;
    let mut stopped = false;
    for change in changes {
        show(change, out)?;
        // It may be the other half of a move that is not done.
        let is_held = change.kind == FileChangeKind::Deleted && left + failed > 0;
        let take = match (policy, stopped) {
            (_, true) | (Applying::Nothing, _) => false,
            (Applying::All, _) if is_held => {
                writeln!(out, "kept: {}: what was left out may be the new copy of it", change.relative_path)
                    .map_err(|error| error.to_string())?;
                false
            }
            (Applying::All, _) => !change.stale,
            (Applying::Ask, _) if rest_all && !change.stale && !is_held => true,
            (Applying::Ask, _) => match question(change, input, out)? {
                Answer::Yes => true,
                Answer::No => false,
                Answer::All => {
                    rest_all = true;
                    !change.stale
                }
                Answer::Quit => {
                    stopped = true;
                    false
                }
            },
        };
        let problem = match take.then(|| apply(change)) {
            None => {
                left += 1;
                continue;
            }
            Some(Ok(Accepted::Applied { .. })) => {
                applied += 1;
                continue;
            }
            Some(Ok(Accepted::ChangedSince { .. })) => "it was changed or moved since it was shown".to_owned(),
            Some(Err(error)) => error,
        };
        failed += 1;
        writeln!(out, "not applied: {}: {problem}", change.relative_path).map_err(|error| error.to_string())?;
    }
    let mut told = summary(applied, left, policy);
    if failed > 0 {
        told.push_str(&format!("; {failed} could not be applied"));
    }
    Ok(Reviewed { summary: told, has_failed: failed > 0 })
}

fn summary(applied: usize, left: usize, policy: Applying) -> String {
    match (applied, left, policy) {
        (0, left, Applying::Nothing) => format!("{left} change(s) shown, none applied; run with --apply, or in a terminal, to apply them"),
        (applied, 0, _) => format!("applied {applied} change(s)"),
        (applied, left, _) => format!("applied {applied} change(s), left {left} out"),
    }
}

enum Answer {
    Yes,
    No,
    All,
    Quit,
}

fn question(change: &FileChange, input: &mut dyn BufRead, out: &mut dyn Write) -> Result<Answer, String> {
    loop {
        let warning = if change.stale { " (changed since the run began; applying overwrites that)" } else { "" };
        write!(out, "apply {}{warning}? [y]es [n]o [a]ll [q]uit ", change.relative_path).map_err(|error| error.to_string())?;
        out.flush().map_err(|error| error.to_string())?;
        let mut line = String::new();
        if input.read_line(&mut line).map_err(|error| error.to_string())? == 0 {
            return Ok(Answer::Quit);
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => return Ok(Answer::Yes),
            "n" | "no" => return Ok(Answer::No),
            "a" | "all" => return Ok(Answer::All),
            "q" | "quit" => return Ok(Answer::Quit),
            _ => {}
        }
    }
}

/// Print one change: a heading, then its diff, or its sizes when a text diff is
/// not possible (binary or large files).
pub fn show(change: &FileChange, out: &mut dyn Write) -> Result<(), String> {
    let kind = match change.kind {
        FileChangeKind::Created => "new",
        FileChangeKind::Modified => "changed",
        FileChangeKind::Deleted => "deleted",
    };
    let stale = if change.stale { "  (changed since the run began)" } else { "" };
    let body = if change.preview_omitted {
        format!("  {} bytes -> {} bytes, too large or not text to show", change.original_size, change.new_size)
    } else {
        unified(change.original_text.as_deref().unwrap_or(""), change.new_text.as_deref().unwrap_or(""))
    };
    let renamed = change.renamed_from.as_ref().map(|from| format!("  (renamed from {from})")).unwrap_or_default();
    writeln!(out, "\n{kind} {}{renamed}{stale}\n{body}", change.relative_path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, kind: FileChangeKind, old: &str, new: &str, stale: bool) -> FileChange {
        FileChange {
            renamed_from: None,
            relative_path: path.to_owned(),
            kind,
            original_text: (kind != FileChangeKind::Created).then(|| old.to_owned()),
            new_text: (kind != FileChangeKind::Deleted).then(|| new.to_owned()),
            preview_omitted: false,
            stale,
            original_size: old.len() as u64,
            new_size: new.len() as u64,
        }
    }

    fn run(changes: &[FileChange], policy: Applying, typed: &str) -> (Result<String, String>, Vec<String>, String) {
        let (mut applied, mut out) = (Vec::new(), Vec::new());
        let result = review(changes, policy, &mut typed.as_bytes(), &mut out, |change| {
            applied.push(change.relative_path.clone());
            Ok(Accepted::Applied { renamed: Vec::new() })
        });
        (result.map(|reviewed| reviewed.summary), applied, String::from_utf8(out).unwrap())
    }

    fn three() -> Vec<FileChange> {
        vec![
            change("a.md", FileChangeKind::Modified, "x\n", "y\n", false),
            change("b.md", FileChangeKind::Created, "", "new\n", false),
            change("c.md", FileChangeKind::Modified, "p\n", "q\n", true),
        ]
    }

    #[test]
    fn the_policy_follows_the_flag_and_whether_someone_can_answer() {
        assert_eq!(Applying::choose(true, false), Applying::All);
        assert_eq!(Applying::choose(true, true), Applying::All);
        assert_eq!(Applying::choose(false, true), Applying::Ask);
        assert_eq!(Applying::choose(false, false), Applying::Nothing);
    }

    #[test]
    fn apply_all_skips_a_note_the_writer_changed_during_the_run() {
        let (result, applied, out) = run(&three(), Applying::All, "");
        assert_eq!(applied, ["a.md", "b.md"]);
        assert_eq!(result.unwrap(), "applied 2 change(s), left 1 out");
        assert!(out.contains("changed c.md  (changed since the run began)"));
    }

    #[test]
    fn apply_all_deletes_nothing_while_another_change_is_left_out() {
        let changes = [change("b.md", FileChangeKind::Modified, "x", "y", true), change("a.md", FileChangeKind::Deleted, "x", "", false)];
        assert!(run(&changes, Applying::All, "").1.is_empty());
        assert_eq!(run(&changes[1..], Applying::All, "").1, ["a.md"]);
    }

    #[test]
    fn all_asks_again_before_it_deletes_what_may_have_moved() {
        let changes = [
            change("sub/a.md", FileChangeKind::Created, "", "x", true),
            change("a.md", FileChangeKind::Deleted, "x", "", false),
        ];
        assert!(run(&changes, Applying::Ask, "a\nn\n").1.is_empty());
        assert_eq!(run(&changes, Applying::Ask, "a\ny\n").1, ["a.md"]);
    }

    #[test]
    fn nothing_is_applied_without_a_flag_or_a_terminal_but_the_diff_is_shown() {
        let (result, applied, out) = run(&three(), Applying::Nothing, "");
        assert!(applied.is_empty());
        assert!(result.unwrap().contains("none applied"));
        assert!(out.contains("- x\n+ y") && out.contains("new b.md\n+ new"));
    }

    #[test]
    fn each_answer_decides_one_change_and_all_takes_the_rest_but_not_a_stale_one() {
        let (result, applied, _) = run(&three(), Applying::Ask, "n\na\nn\n");
        assert_eq!(applied, ["b.md"]);
        assert_eq!(result.unwrap(), "applied 1 change(s), left 2 out");
        let (_, applied, out) = run(&three(), Applying::Ask, "y\ny\ny\n");
        assert_eq!(applied, ["a.md", "b.md", "c.md"], "a stale change is applied when asked about and confirmed");
        assert!(out.contains("applying overwrites that"));
    }

    #[test]
    fn quit_and_end_of_input_stop_without_applying_the_rest() {
        let (_, applied, _) = run(&three(), Applying::Ask, "y\nq\n");
        assert_eq!(applied, ["a.md"]);
        let (_, applied, _) = run(&three(), Applying::Ask, "");
        assert!(applied.is_empty());
    }

    #[test]
    fn an_unclear_answer_is_asked_again() {
        let (_, applied, out) = run(&three()[..1], Applying::Ask, "maybe\ny\n");
        assert_eq!(applied, ["a.md"]);
        assert_eq!(out.matches("apply a.md").count(), 2);
    }

    #[test]
    fn one_that_cannot_be_applied_is_told_and_the_rest_go_on() {
        let mut out = Vec::new();
        let reviewed = review(&three(), Applying::Ask, &mut "y\ny\ny\n".as_bytes(), &mut out, |change| match change.relative_path.as_str() {
            "a.md" => Err("disk full".to_owned()),
            "b.md" => Ok(Accepted::ChangedSince { renamed: Vec::new() }),
            _ => Ok(Accepted::Applied { renamed: Vec::new() }),
        })
        .unwrap();
        assert_eq!(reviewed, Reviewed { summary: "applied 1 change(s); 2 could not be applied".to_owned(), has_failed: true });
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("not applied: a.md: disk full") && out.contains("not applied: b.md: it was changed or moved"));
    }

    #[test]
    fn no_changes_and_unshowable_files_are_said_plainly() {
        assert_eq!(run(&[], Applying::All, "").0.unwrap(), "the agent changed no notes");
        let mut binary = change("img.png", FileChangeKind::Modified, "", "", false);
        binary.preview_omitted = true;
        binary.original_size = 10;
        binary.new_size = 12;
        let mut out = Vec::new();
        show(&binary, &mut out).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("10 bytes -> 12 bytes"));
    }
}
