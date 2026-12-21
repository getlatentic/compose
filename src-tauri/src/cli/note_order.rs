//! The order the file tree lists notes in: within a folder, sub-folders first,
//! then notes, each by name ignoring case. Walking the tree top to bottom reads
//! the notes in this order, so a combined document follows what the writer sees.

use std::cmp::Ordering;

/// One path segment's place: sub-folders (`false`) before notes (`true`), then
/// by name ignoring case, then by exact name so the order is total.
type SegmentKey = (bool, String, String);

fn tree_key(relative_path: &str) -> Vec<SegmentKey> {
    let segments: Vec<&str> = relative_path.split('/').filter(|segment| !segment.is_empty()).collect();
    let last = segments.len().saturating_sub(1);
    segments
        .iter()
        .enumerate()
        .map(|(index, name)| (index == last, name.to_lowercase(), (*name).to_owned()))
        .collect()
}

pub fn compare_in_tree(a: &str, b: &str) -> Ordering {
    tree_key(a).cmp(&tree_key(b))
}

/// `relative_paths` (forward slashes) in file-tree order.
pub fn sort_in_tree_order(relative_paths: &mut [String]) {
    relative_paths.sort_by(|a, b| compare_in_tree(a, b));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(paths: &[&str]) -> Vec<String> {
        let mut owned: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
        sort_in_tree_order(&mut owned);
        owned
    }

    #[test]
    fn folders_come_before_notes_at_every_level() {
        assert_eq!(
            sorted(&["a.md", "zeta/one.md", "beta/two.md", "b.md"]),
            ["beta/two.md", "zeta/one.md", "a.md", "b.md"]
        );
    }

    #[test]
    fn a_folder_is_read_through_before_the_next_sibling() {
        assert_eq!(
            sorted(&["b/z.md", "a/y.md", "a/inner/x.md", "a/w.md"]),
            ["a/inner/x.md", "a/w.md", "a/y.md", "b/z.md"]
        );
    }

    #[test]
    fn names_ignore_case() {
        assert_eq!(sorted(&["Banana.md", "apple.md", "Cherry.md"]), ["apple.md", "Banana.md", "Cherry.md"]);
    }

    #[test]
    fn a_note_and_a_folder_of_the_same_name_keep_the_folder_first() {
        assert_eq!(sorted(&["a.md", "a/b.md"]), ["a/b.md", "a.md"]);
    }

    #[test]
    fn names_that_differ_only_in_case_have_one_order() {
        assert_eq!(sorted(&["a.md", "A.md"]), sorted(&["A.md", "a.md"]));
    }
}
