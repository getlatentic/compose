//! What a capture becomes: the text as typed, named after its first line.

use crate::files::new_note;

/// The name a capture gets when its first line gives none.
const FALLBACK_NAME: &str = "Quick note";

/// A capture's title: its first line that says something, without the Markdown
/// that dresses it (a heading's `#`s, a list, task or quote marker, links,
/// images and emphasis).
pub(crate) fn title(text: &str) -> Option<String> {
    text.lines()
        .map(|line| plain_text(without_markup(line)))
        .find(|line| !line.is_empty())
}

/// `line` as it reads: an image goes, a link or `[[wikilink]]` gives its text,
/// and code, strike and emphasis marks go. A `*` or `_` inside a word or
/// between spaces is text (`snake_case`, `2 * 3`), not emphasis.
fn plain_text(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < chars.len() {
        let rest = &chars[at..];
        if rest.starts_with(&['!', '[']) {
            if let Some(end) = link_end(&chars, at + 1) {
                at = end;
                continue;
            }
        }
        if rest.starts_with(&['[', '[']) {
            if let Some(close) = find(&chars, at + 2, &[']', ']']) {
                let inner: String = chars[at + 2..close].iter().collect();
                out.push_str(inner.rsplit('|').next().unwrap_or(&inner));
                at = close + 2;
                continue;
            }
        }
        if rest[0] == '[' {
            if let Some(end) = link_end(&chars, at) {
                let close = find(&chars, at + 1, &[']']).unwrap_or(at);
                out.extend(&chars[at + 1..close]);
                at = end;
                continue;
            }
        }
        match rest[0] {
            '`' => at += 1,
            '~' if rest.starts_with(&['~', '~']) => at += 2,
            '*' | '_' if is_emphasis(&chars, at) => at += 1,
            c => {
                out.push(c);
                at += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where `needle` first occurs in `chars` from `from`.
fn find(chars: &[char], from: usize, needle: &[char]) -> Option<usize> {
    (from..chars.len()).find(|&at| chars[at..].starts_with(needle))
}

/// The index after a `[text](target)` that starts at `open`, if there is one.
fn link_end(chars: &[char], open: usize) -> Option<usize> {
    let close = find(chars, open + 1, &[']'])?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    find(chars, close + 2, &[')']).map(|end| end + 1)
}

/// Whether the `*` or `_` at `at` opens or closes emphasis: it touches a word
/// on exactly one side.
fn is_emphasis(chars: &[char], at: usize) -> bool {
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let before = at.checked_sub(1).and_then(|i| chars.get(i));
    let after = chars.get(at + 1);
    let doubled = before == Some(&chars[at]) || after == Some(&chars[at]);
    doubled || word(before) != word(after)
}

fn without_markup(line: &str) -> &str {
    let line = line.trim_start().trim_start_matches('#').trim_start();
    let line = ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "> "]
        .iter()
        .find_map(|marker| line.strip_prefix(marker))
        .unwrap_or(line)
        .trim();
    // A marker with nothing after it, as when a list was only started.
    if matches!(line, "-" | "*" | "+" | ">" | "- [ ]" | "- [x]" | "[ ]" | "[x]") {
        ""
    } else {
        line
    }
}

/// The file name a capture is saved under, without its extension.
pub(super) fn file_stem(text: &str) -> String {
    title(text)
        .and_then(|title| new_note::file_stem(&title))
        .unwrap_or_else(|| FALLBACK_NAME.to_owned())
}

/// What the note holds: the capture as typed, ending in one newline like every
/// file the editor writes.
pub(super) fn content(text: &str) -> String {
    format!("{}\n", text.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_that_says_something_names_the_note() {
        assert_eq!(title("\n\n  Call the printer\nabout the proofs").as_deref(), Some("Call the printer"));
    }

    #[test]
    fn markup_is_not_part_of_the_name() {
        assert_eq!(title("## Book idea").as_deref(), Some("Book idea"));
        assert_eq!(title("- [ ] renew passport").as_deref(), Some("renew passport"));
        assert_eq!(title("> a quote worth keeping").as_deref(), Some("a quote worth keeping"));
        assert_eq!(title("#hashtag").as_deref(), Some("hashtag"));
    }

    #[test]
    fn an_image_is_not_part_of_the_name_and_a_link_gives_its_text() {
        assert_eq!(title("Image draft one ![pic](images/pasted.png)").as_deref(), Some("Image draft one"));
        assert_eq!(title("![pic](images/pasted.png)\nTrip notes").as_deref(), Some("Trip notes"));
        assert_eq!(title("Read [the paper](https://example.com/a.pdf) today").as_deref(), Some("Read the paper today"));
        assert_eq!(title("See [[Other note]] soon").as_deref(), Some("See Other note soon"));
        assert_eq!(file_stem("![pic](images/pasted.png)"), "Quick note");
        assert_eq!(file_stem("Image draft one ![pic](images/pasted.png)"), "Image draft one");
    }

    #[test]
    fn emphasis_and_code_marks_are_not_part_of_the_name() {
        assert_eq!(title("**Launch** plan for `v2` and ~~old~~ _ideas_").as_deref(), Some("Launch plan for v2 and old ideas"));
        assert_eq!(title("snake_case_name stays").as_deref(), Some("snake_case_name stays"));
        assert_eq!(title("2 * 3 = 6").as_deref(), Some("2 * 3 = 6"));
    }

    #[test]
    fn a_capture_of_nothing_but_markup_has_no_title_but_still_a_name() {
        assert_eq!(title("#\n- \n"), None);
        assert_eq!(file_stem("#\n- \n"), "Quick note");
        assert_eq!(file_stem("???"), "Quick note");
    }

    #[test]
    fn a_name_is_made_safe_for_the_file_system() {
        assert_eq!(file_stem("Q3: plans/ideas"), "Q3 plans ideas");
    }

    #[test]
    fn the_note_keeps_what_was_typed_and_ends_in_one_newline() {
        assert_eq!(content("# Idea\n\nsome **bold** text\n\n\n"), "# Idea\n\nsome **bold** text\n");
        assert_eq!(content("  indented"), "  indented\n");
    }
}
