//! What comes before a note's body in its file: a byte order mark and the front
//! matter, with the blank lines after it. It is kept exactly as written.
//!
//! The editor shows the body only, and counts from its start. So this is the one
//! place that says where the body starts: a window that decided for itself, and
//! differed, would put every edit in the wrong place.

const BYTE_ORDER_MARK: char = '\u{feff}';

/// `file_text` as its head and its body.
pub(crate) fn split(file_text: &str) -> (&str, &str) {
    let mark = mark_length(file_text);
    file_text.split_at(mark + front_matter_length(&file_text[mark..]))
}

fn mark_length(file_text: &str) -> usize {
    if file_text.starts_with(BYTE_ORDER_MARK) { BYTE_ORDER_MARK.len_utf8() } else { 0 }
}

/// Whether `text` can be put before any body and still be what `split` finds.
fn is_head(text: &str) -> bool {
    split(text).1.is_empty()
}

/// Whether a body right after `head` would run into its last line.
pub(crate) fn needs_break(head: &str) -> bool {
    head.ends_with("---")
}

/// A file's text, and where its body starts.
///
/// The place is found once, when the note is opened, and kept after that. The
/// user may type blank lines, or a whole block of fields, at the top of the body.
/// Reading the saved file afresh would count those to the head, and the next
/// change to the file would seem to be to other text than it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileText {
    text: String,
    head: usize,
    format: Format,
}

/// What a file's text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// It may start with front matter.
    Markdown,
    /// All of it is shown as written.
    PlainText,
}

impl FileText {
    pub(crate) fn read(format: Format, text: String) -> Self {
        let head = match format {
            Format::Markdown => split(&text).0.len(),
            Format::PlainText => mark_length(&text),
        };
        Self { text, head, format }
    }

    /// Another text of this file.
    pub(crate) fn with(&self, head: &str, body: &str) -> Self {
        Self { text: head.to_owned() + body, head: head.len(), format: self.format }
    }

    /// The same text, read as `format`.
    pub(crate) fn as_format(&self, format: Format) -> Self {
        Self::read(format, self.text.clone())
    }

    pub(crate) fn format(&self) -> Format {
        self.format
    }

    pub(crate) fn takes_head(&self, head: &str) -> bool {
        self.format == Format::Markdown && is_head(head)
    }

    /// A later `text` of this file, its body starting where this one's does.
    pub(crate) fn later(&self, text: String) -> Self {
        if self.format == Format::PlainText {
            return Self::read(self.format, text);
        }
        let found = split(&text).0;
        let head = if has_fields(self.head()) {
            let (fields, blank) = split_blank(found);
            // The break that ends the last fence is always the head's.
            let known = split_blank(self.head()).1.split_inclusive('\n').count().max(1);
            fields.len() + blank.split_inclusive('\n').take(known).map(str::len).sum::<usize>()
        } else if has_fields(split(&self.text).0) {
            // Fields typed in the body stay there.
            mark_length(found)
        } else {
            found.len()
        };
        Self { text, head, format: self.format }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn head(&self) -> &str {
        &self.text[..self.head]
    }

    pub(crate) fn body(&self) -> &str {
        &self.text[self.head..]
    }
}

fn has_fields(head: &str) -> bool {
    head.contains("---")
}

/// A head's fields, and the breaks after its last fence.
fn split_blank(head: &str) -> (&str, &str) {
    head.split_at(head.trim_end_matches(['\r', '\n']).len())
}

/// Up to the first line of the body: a `---` line, lines of fields, a `---`
/// line, and the empty lines after it. Zero when there is no such block.
fn front_matter_length(text: &str) -> usize {
    let mut lines = text.split_inclusive('\n');
    let Some(fence) = lines.next().filter(|line| matches!(*line, "---\n" | "---\r\n")) else { return 0 };
    let mut length = fence.len();
    let mut fields = false;
    for line in lines.by_ref() {
        length += line.len();
        if matches!(line, "---" | "---\n" | "---\r\n") {
            let blank = lines.take_while(|line| matches!(*line, "\n" | "\r\n"));
            return if fields { length + blank.map(str::len).sum::<usize>() } else { 0 };
        }
        fields = fields || is_field(line);
        if !fields && !is_blank_or_comment(line) {
            return 0;
        }
    }
    0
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
        ] {
            assert_eq!(split(&format!("{head}{body}")), (head, body));
        }
    }

    #[test]
    fn two_rules_are_not_front_matter() {
        for text in ["---\nA paragraph.\n---\n", "---\n---\ntext", "---\n\n---\n", "---\ntitle: x\n", "---\ntitle: x\n--- after\n", "--- \ntitle: x\n---\n", "a\n---\nb: c\n---\n"] {
            assert_eq!(split(text), ("", text));
        }
    }

    #[test]
    fn a_later_text_keeps_the_place_where_the_body_starts() {
        let head = "---\nk: 1\n---\n";
        let note = |text: &str| FileText::read(Format::Markdown, text.to_owned());
        let saved = note("").with(head, "\n\nbody\n");
        for (later, body) in [
            ("---\nk: 2\n---\n\n\nbody\n", "\n\nbody\n"),
            ("---\nk: 1\n---\n\nbody\n", "\nbody\n"),
            ("---\nk: 1\n---", ""),
            ("body\n", "body\n"),
        ] {
            assert_eq!(saved.later(later.to_owned()).body(), body, "{later}");
        }
        let typed = note("").with("", "---\nk: 1\n---\nbody\n");
        assert_eq!(typed.later("---\nk: 2\n---\nbody\n".to_owned()).head(), "");
        let none = note("body\n");
        assert_eq!(none.later(format!("{head}body\n")).head(), head);
    }
}
