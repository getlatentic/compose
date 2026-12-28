//! What comes before a note's body in its file: a byte order mark and the front
//! matter, with the blank lines after it. It is kept exactly as written.
//!
//! The editor shows the body only, and counts from its start. So this is the one
//! place that says where the body starts: a window that decided for itself, and
//! differed, would put every edit in the wrong place.

const BYTE_ORDER_MARK: char = '\u{feff}';

/// `file_text` as its head and its body.
pub(crate) fn split(file_text: &str) -> (&str, &str) {
    let unmarked = file_text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(file_text);
    let mark = file_text.len() - unmarked.len();
    file_text.split_at(mark + front_matter_length(unmarked))
}

/// Whether all of `text` is a head, with no body after it.
pub(crate) fn is_head(text: &str) -> bool {
    split(text).1.is_empty()
}

/// Up to the first line of the body: a `---` line, lines of fields, a line that
/// starts with `---`, and the breaks after that. Zero when there is no such block.
fn front_matter_length(text: &str) -> usize {
    let mut lines = text.split_inclusive('\n');
    let Some(fence) = lines.next().filter(|line| is_fence(line)) else { return 0 };
    let mut length = fence.len();
    let mut fields = false;
    for line in lines {
        if line.starts_with("---") {
            let closed = length + "---".len();
            return if fields { closed + breaks_length(&text[closed..]) } else { 0 };
        }
        fields = fields || is_field(line);
        if !fields && !is_blank_or_comment(line) {
            return 0;
        }
        length += line.len();
    }
    0
}

fn is_fence(line: &str) -> bool {
    line == "---\n" || line == "---\r\n"
}

/// `key: value`. Two rules around a paragraph are a block with none, and stay in
/// the body.
fn is_field(line: &str) -> bool {
    let line = line.trim_end();
    let Some((key, value)) = line.split_once(':') else { return false };
    !key.is_empty() && !key.starts_with([' ', '\t', '-', '#']) && (value.is_empty() || value.starts_with([' ', '\t']))
}

fn is_blank_or_comment(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with('#')
}

fn breaks_length(text: &str) -> usize {
    let mut rest = text;
    while let Some(after) = rest.strip_prefix('\n').or_else(|| rest.strip_prefix("\r\n")) {
        rest = after;
    }
    text.len() - rest.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_starts_after_the_front_matter_and_its_blank_lines() {
        for (head, body) in [
            ("", "# Plan\n"),
            ("---\ntitle: Plan\n---\n\n", "# Plan\n"),
            ("---\r\ntitle: Plan\r\n---\r\n\r\n", "# Plan\r\n"),
            ("\u{feff}", "# Plan\n"),
            ("\u{feff}---\ntags:\n  - a\n---\n", "# Plan\n"),
            ("---\n# a note\n\ntitle: x\n---", ""),
            ("---\ntitle: x\n---", " after"),
        ] {
            assert_eq!(split(&format!("{head}{body}")), (head, body));
        }
    }

    #[test]
    fn two_rules_are_not_front_matter() {
        for text in ["---\nA paragraph.\n---\n", "---\n---\ntext", "---\n\n---\n", "---\ntitle: x\n", "--- \ntitle: x\n---\n", "a\n---\nb: c\n---\n"] {
            assert_eq!(split(text), ("", text));
        }
    }
}
