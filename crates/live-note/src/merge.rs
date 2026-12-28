//! Another program's change to a file, moved over the edits made here since.

use std::ops::Range;
use std::time::{Duration, Instant};

use similar::{capture_diff_slices_deadline, Algorithm, DiffTag};

/// Two texts with little in common take long to compare well. Past this the
/// comparison is coarser, and still right.
const LONGEST_COMPARISON: Duration = Duration::from_millis(300);

/// `insert` in place of whole lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineChange {
    pub lines: Range<usize>,
    pub insert: String,
}

/// Lines `old` of one text that are lines `new` of another.
struct Hunk {
    old: Range<usize>,
    new: Range<usize>,
}

/// What turns `mine` into a text with both changes to `ancestor`. `None` when
/// they changed the same lines in different ways.
pub(crate) fn merge(ancestor: &str, theirs: &str, mine: &str) -> Option<Vec<LineChange>> {
    let [ancestor, theirs, mine] = [ancestor, theirs, mine].map(lines);
    let their_hunks = compare(&ancestor, &theirs);
    let my_hunks = compare(&ancestor, &mine);
    let mut changes = Vec::new();
    for their_hunk in their_hunks {
        let new_lines = &theirs[their_hunk.new.clone()];
        let made_here = |hunk: &Hunk| hunk.old == their_hunk.old && &mine[hunk.new.clone()] == new_lines;
        if my_hunks.iter().any(made_here) {
            continue;
        }
        if my_hunks.iter().any(|hunk| same_place(&hunk.old, &their_hunk.old)) {
            return None;
        }
        // Lines of the ancestor that did not change here have only moved, by as
        // much as the changes above them made the text longer or shorter.
        let above = my_hunks.iter().take_while(|hunk| hunk.old.end <= their_hunk.old.start);
        let start = above.last().map_or(their_hunk.old.start, |hunk| hunk.new.end + their_hunk.old.start - hunk.old.end);
        changes.push(LineChange { lines: start..start + their_hunk.old.len(), insert: new_lines.concat() });
    }
    Some(changes)
}

/// Whether no place of `ancestor` changed in both, not even in the same way.
pub(crate) fn changed_apart(ancestor: &str, a: &str, b: &str) -> bool {
    let [ancestor, a, b] = [ancestor, a, b].map(lines);
    let others = compare(&ancestor, &b);
    compare(&ancestor, &a).iter().all(|hunk| !others.iter().any(|other| same_place(&hunk.old, &other.old)))
}

/// The lines both texts have, by their number in each.
pub(crate) fn same_lines(a: &str, b: &str) -> Vec<(usize, usize)> {
    let [a, b] = [a, b].map(lines);
    let deadline = Some(Instant::now() + LONGEST_COMPARISON);
    capture_diff_slices_deadline(Algorithm::Myers, &a, &b, deadline)
        .iter()
        .map(|operation| operation.as_tag_tuple())
        .filter(|(tag, ..)| *tag == DiffTag::Equal)
        .flat_map(|(_, a, b)| a.zip(b))
        .collect()
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Changes to neighbouring lines are to different places. Lines put in right
/// beside a change are not: either could be meant to come first.
fn same_place(a: &Range<usize>, b: &Range<usize>) -> bool {
    if a.is_empty() || b.is_empty() {
        a.start <= b.end && b.start <= a.end
    } else {
        a.start < b.end && b.start < a.end
    }
}

fn compare(old: &[&str], new: &[&str]) -> Vec<Hunk> {
    let deadline = Some(Instant::now() + LONGEST_COMPARISON);
    let mut hunks: Vec<Hunk> = Vec::new();
    for operation in capture_diff_slices_deadline(Algorithm::Myers, old, new, deadline) {
        let (tag, old, new) = operation.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        match hunks.last_mut() {
            Some(last) if last.old.end == old.start && last.new.end == new.start => {
                last.old.end = old.end;
                last.new.end = new.end;
            }
            _ => hunks.push(Hunk { old, new }),
        }
    }
    hunks
}
