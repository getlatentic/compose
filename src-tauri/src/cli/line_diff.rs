//! A line diff for the terminal: what changed between two texts, with a few
//! lines of context around each change.

/// Lines of unchanged text shown on each side of a change.
const CONTEXT: usize = 2;
/// The middle section (after the shared start and end are cut off) is compared
/// line by line only up to this many table cells; beyond it the whole section
/// is shown as replaced, which keeps the cost bounded.
const MAX_CELLS: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op<'a> {
    Same(&'a str),
    Removed(&'a str),
    Added(&'a str),
}

/// `old` against `new` as `-`/`+` lines, unchanged lines kept as context and
/// longer unchanged stretches collapsed to `…`. Empty when the texts are equal.
pub fn unified(old: &str, new: &str) -> String {
    let (old_lines, new_lines): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let ops = diff(&old_lines, &new_lines);
    if ops.iter().all(|op| matches!(op, Op::Same(_))) {
        return String::new();
    }
    render(&ops)
}

fn diff<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Op<'a>> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (old_mid, new_mid) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);

    let mut ops: Vec<Op> = old[..head].iter().map(|line| Op::Same(line)).collect();
    ops.extend(middle(old_mid, new_mid));
    ops.extend(old[old.len() - tail..].iter().map(|line| Op::Same(line)));
    ops
}

/// Longest-common-subsequence diff of the lines between the shared start and end.
fn middle<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Op<'a>> {
    if old.is_empty() || new.is_empty() || old.len().saturating_mul(new.len()) > MAX_CELLS {
        let removed = old.iter().map(|line| Op::Removed(line));
        return removed.chain(new.iter().map(|line| Op::Added(line))).collect();
    }
    let width = new.len() + 1;
    let mut common = vec![0u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = if old[i] == new[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::new();
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            ops.push(Op::Same(old[i]));
            i += 1;
            j += 1;
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            ops.push(Op::Removed(old[i]));
            i += 1;
        } else {
            ops.push(Op::Added(new[j]));
            j += 1;
        }
    }
    ops.extend(old[i..].iter().map(|line| Op::Removed(line)));
    ops.extend(new[j..].iter().map(|line| Op::Added(line)));
    ops
}

fn render(ops: &[Op<'_>]) -> String {
    let near_a_change: Vec<bool> = (0..ops.len())
        .map(|at| {
            let from = at.saturating_sub(CONTEXT);
            let to = (at + CONTEXT + 1).min(ops.len());
            ops[from..to].iter().any(|op| !matches!(op, Op::Same(_)))
        })
        .collect();
    let mut lines: Vec<String> = Vec::new();
    let mut skipping = false;
    for (op, keep) in ops.iter().zip(&near_a_change) {
        if !keep {
            if !skipping {
                lines.push("  …".to_owned());
            }
            skipping = true;
            continue;
        }
        skipping = false;
        lines.push(match op {
            Op::Same(line) => format!("  {line}"),
            Op::Removed(line) => format!("- {line}"),
            Op::Added(line) => format!("+ {line}"),
        });
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_texts_have_no_diff() {
        assert_eq!(unified("a\nb\n", "a\nb\n"), "");
        assert_eq!(unified("", ""), "");
    }

    #[test]
    fn a_changed_line_shows_as_removed_then_added_between_its_context() {
        assert_eq!(unified("one\ntwo\nthree\n", "one\n2\nthree\n"), "  one\n- two\n+ 2\n  three");
    }

    #[test]
    fn insertions_and_deletions_keep_the_lines_in_between_aligned() {
        let old = "a\nb\nc\nd\n";
        let new = "a\nc\nd\ne\n";
        assert_eq!(unified(old, new), "  a\n- b\n  c\n  d\n+ e");
    }

    #[test]
    fn long_unchanged_stretches_collapse_to_one_ellipsis_each_side() {
        let old: Vec<String> = (0..30).map(|n| format!("line {n}")).collect();
        let mut new = old.clone();
        new[15] = "changed".to_owned();
        let shown = unified(&old.join("\n"), &new.join("\n"));
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(lines.first(), Some(&"  …"));
        assert_eq!(lines.last(), Some(&"  …"));
        assert!(shown.contains("- line 15\n+ changed"));
        assert_eq!(lines.len(), 2 + 2 * CONTEXT + 2);
    }

    #[test]
    fn a_new_file_is_all_additions_and_a_removed_one_all_removals() {
        assert_eq!(unified("", "x\ny\n"), "+ x\n+ y");
        assert_eq!(unified("x\ny\n", ""), "- x\n- y");
    }

    #[test]
    fn a_comparison_too_big_to_align_shows_the_middle_as_replaced() {
        let old: Vec<String> = (0..3000).map(|n| format!("a{n}")).collect();
        let new: Vec<String> = (0..3000).map(|n| format!("b{n}")).collect();
        let shown = unified(&old.join("\n"), &new.join("\n"));
        assert_eq!(shown.lines().filter(|l| l.starts_with("- ")).count(), 3000);
        assert_eq!(shown.lines().filter(|l| l.starts_with("+ ")).count(), 3000);
    }
}
