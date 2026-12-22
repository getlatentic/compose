//! Styled text for a terminal: runs of text with a look, measured in screen
//! columns and wrapped to a width.

use std::rc::Rc;

/// How a run of text looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub dim: bool,
    /// An ANSI foreground colour code, such as 36 for cyan.
    pub colour: Option<u8>,
}

impl Style {
    fn codes(self) -> Vec<u8> {
        let flags = [(self.bold, 1), (self.dim, 2), (self.italic, 3), (self.underline, 4), (self.strike, 9)];
        flags.iter().filter(|(on, _)| *on).map(|(_, code)| *code).chain(self.colour).collect()
    }

    /// `text` dressed in this style, or as it is when colour is off.
    pub fn paint(self, text: &str, colour: bool) -> String {
        let codes = self.codes();
        if !colour || codes.is_empty() || text.is_empty() {
            return text.to_owned();
        }
        let codes: Vec<String> = codes.iter().map(u8::to_string).collect();
        format!("\x1b[{}m{text}\x1b[0m", codes.join(";"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// The address a terminal opens when this text is clicked.
    pub link: Option<Rc<str>>,
}

impl Span {
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self { text: text.into(), style, link: None }
    }

    /// The text dressed for a terminal: styled, and clickable if it is a link.
    fn paint(&self, colour: bool) -> String {
        let painted = self.style.paint(&self.text, colour);
        match &self.link {
            Some(url) if colour => format!("\x1b]8;;{url}\x1b\\{painted}\x1b]8;;\x1b\\"),
            _ => painted,
        }
    }
}

/// A span with a newline as its whole text forces a line break.
pub const BREAK: &str = "\n";

/// Note text as it may safely reach a terminal: tabs become spaces and every
/// other control character goes, so a note cannot send the terminal commands.
/// The emoji selector goes too: terminals disagree on whether it widens the
/// symbol before it, which would break a table's border.
pub fn clean(text: &str) -> String {
    let kept = |c: &char| (!c.is_control() || *c == '\n') && *c != '\u{fe0f}';
    text.replace('\t', "    ").chars().filter(kept).collect()
}

/// `url` as a terminal can be given it, or none when it is not a web or mail
/// address: a note must not make a click open a file or run a program.
pub fn link_target(url: &str) -> Option<Rc<str>> {
    let scheme = url.split_once(':')?.0.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "mailto") {
        return None;
    }
    let mut out = String::with_capacity(url.len());
    for byte in url.bytes() {
        match byte {
            0x21..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    Some(out.into())
}

/// The columns a character takes: two for East Asian wide characters and emoji,
/// none for combining marks and joiners.
fn char_width(c: char) -> usize {
    match c as u32 {
        // Symbols below the astral planes that are drawn as emoji.
        0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 => 2,
        0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 => 2,
        0x26CE | 0x26D4 | 0x26EA | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B => 2,
        0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF => 2,
        0x2B1B..=0x2B1C | 0x2B50 | 0x2B55 => 2,
        0x0300..=0x036F | 0x200B..=0x200F | 0x20D0..=0x20FF | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F => 2,
        0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

pub fn width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// One wrapped line.
#[derive(Debug, Default, Clone)]
pub struct Line {
    pub spans: Vec<Span>,
    pub width: usize,
}

impl Line {
    /// Add `text`, dressed as `like` is.
    fn push(&mut self, text: &str, like: &Span) {
        self.width += width(text);
        match self.spans.last_mut() {
            Some(last) if last.style == like.style && last.link == like.link => last.text.push_str(text),
            _ => self.spans.push(Span { text: text.to_owned(), style: like.style, link: like.link.clone() }),
        }
    }

    pub fn paint(&self, colour: bool) -> String {
        self.spans.iter().map(|span| span.paint(colour)).collect()
    }
}

/// A word is a run of spans with no space between them: `**bold**,` is one.
struct Word {
    parts: Vec<Span>,
    width: usize,
    /// The space before it, when one is wanted.
    space: Option<Span>,
}

fn words(spans: &[Span]) -> Vec<Option<Word>> {
    let mut out: Vec<Option<Word>> = Vec::new();
    let mut space: Option<Span> = None;
    let mut open = false;
    for span in spans {
        if span.text == BREAK {
            out.push(None);
            (space, open) = (None, false);
            continue;
        }
        for (index, piece) in span.text.split(char::is_whitespace).enumerate() {
            if index > 0 {
                space = Some(Span { text: " ".to_owned(), ..span.clone() });
                open = false;
            }
            if piece.is_empty() {
                continue;
            }
            let part = Span { text: piece.to_owned(), ..span.clone() };
            match out.last_mut() {
                Some(Some(word)) if open => {
                    word.width += width(piece);
                    word.parts.push(part);
                }
                _ => out.push(Some(Word { width: width(piece), parts: vec![part], space: space.take() })),
            }
            open = true;
        }
    }
    out
}

/// `spans` as lines no wider than `limit` columns. A word longer than a whole
/// line is cut across lines.
pub fn wrap(spans: &[Span], limit: usize) -> Vec<Line> {
    let limit = limit.max(2);
    let mut lines = vec![Line::default()];
    for word in words(spans) {
        let Some(word) = word else {
            lines.push(Line::default());
            continue;
        };
        let line = lines.last_mut().expect("there is always a line");
        let gap = usize::from(line.width > 0 && word.space.is_some());
        if line.width > 0 && line.width + gap + word.width > limit {
            lines.push(Line::default());
        } else if let (1, Some(space)) = (gap, &word.space) {
            line.push(" ", space);
        }
        place(&mut lines, &word, limit);
    }
    lines
}

fn place(lines: &mut Vec<Line>, word: &Word, limit: usize) {
    for part in &word.parts {
        let mut buffer = [0; 4];
        for c in part.text.chars() {
            let line = lines.last_mut().expect("there is always a line");
            if line.width > 0 && line.width + char_width(c) > limit {
                lines.push(Line::default());
            }
            lines.last_mut().expect("there is always a line").push(c.encode_utf8(&mut buffer), part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Span {
        Span::new(text, Style::default())
    }

    fn lines(spans: &[Span], limit: usize) -> Vec<String> {
        wrap(spans, limit).iter().map(|line| line.paint(false)).collect()
    }

    #[test]
    fn words_wrap_at_the_limit_and_a_long_word_is_cut() {
        assert_eq!(lines(&[plain("one two three four")], 9), ["one two", "three", "four"]);
        assert_eq!(lines(&[plain("abcdefghij k")], 4), ["abcd", "efgh", "ij k"]);
    }

    #[test]
    fn spans_that_touch_stay_one_word() {
        let bold = Span::new("bold", Style { bold: true, ..Style::default() });
        assert_eq!(lines(&[plain("aaaa "), bold.clone(), plain(", end")], 6), ["aaaa", "bold,", "end"]);
        let painted = wrap(&[plain("a "), bold, plain(".")], 20)[0].paint(true);
        assert_eq!(painted, "a \x1b[1mbold\x1b[0m.");
    }

    #[test]
    fn a_break_starts_a_line_and_wide_characters_take_two_columns() {
        assert_eq!(lines(&[plain("a"), plain(BREAK), plain("b")], 10), ["a", "b"]);
        assert_eq!(width("漢字a"), 5);
        assert_eq!(lines(&[plain("漢字漢字")], 4), ["漢字", "漢字"]);
    }

    #[test]
    fn a_note_cannot_send_the_terminal_commands() {
        assert_eq!(clean("a\x1b]0;title\x07b\tc\nd\r"), "a]0;titleb    c\nd");
    }

    #[test]
    fn emoji_outside_the_astral_planes_take_two_columns() {
        for wide in ["✅", "❌", "⭐", "⚡", "❓", "⌛"] {
            assert_eq!(width(wide), 2, "{wide}");
        }
        assert_eq!(width("✓—→"), 3);
    }

    #[test]
    fn an_emoji_selector_is_dropped_so_every_terminal_measures_the_symbol_alike() {
        assert_eq!(clean("⚠\u{fe0f} hot"), "⚠ hot");
    }
}
