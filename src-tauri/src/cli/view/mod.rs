//! A note rendered for reading in a terminal: headings, lists, tables and
//! emphasis drawn with ANSI styles and box characters, wrapped to a width.

pub mod pager;
mod spans;
mod table;

use comrak::nodes::{AstNode, ListType, NodeValue};

use spans::{clean, link_target, width, wrap, Span, Style, BREAK};

const CYAN: u8 = 36;
const MAGENTA: u8 = 35;
const YELLOW: u8 = 33;
/// Containers never squeeze their content narrower than this.
const MIN_WIDTH: usize = 20;

/// `markdown` laid out `columns` wide. `colour` off keeps the layout and drops
/// every escape code.
pub fn render(markdown: &str, columns: usize, colour: bool) -> String {
    let mut options = comrak::Options::default();
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.footnotes = true;
    options.extension.alerts = true;
    options.extension.wikilinks_title_after_pipe = true;
    options.extension.front_matter_delimiter = Some("---".to_owned());
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, markdown, &options);
    Renderer { colour }.blocks(root, columns.max(MIN_WIDTH), true).join("\n")
}

/// The room left inside a quote's bar.
fn inside_quote(columns: usize) -> usize {
    columns.saturating_sub(2).max(MIN_WIDTH)
}

/// The name of an HTML tag, such as `br` for `<br />`.
fn html_tag(html: &str) -> Option<&str> {
    html.strip_prefix('<')?.split(['>', '/', ' ']).next()
}

fn without_comments(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some((before, comment)) = rest.split_once("<!--") {
        out.push_str(before);
        rest = comment.split_once("-->").map_or("", |(_, after)| after);
    }
    out + rest
}

struct Renderer {
    colour: bool,
}

impl Renderer {
    /// The child blocks of `node`, a blank line between them when `spaced`.
    fn blocks<'a>(&self, node: &'a AstNode<'a>, columns: usize, spaced: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for child in node.children() {
            let lines = self.block(child, columns);
            if lines.is_empty() {
                continue;
            }
            if spaced && !out.is_empty() {
                out.push(String::new());
            }
            out.extend(lines);
        }
        out
    }

    fn block<'a>(&self, node: &'a AstNode<'a>, columns: usize) -> Vec<String> {
        let value = &node.data.borrow().value;
        match value {
            NodeValue::Paragraph => self.wrapped(&self.inline(node, Style::default()), columns),
            NodeValue::Heading(heading) => self.heading(node, heading.level, columns),
            NodeValue::BlockQuote => self.quote(self.blocks(node, inside_quote(columns), true)),
            NodeValue::Alert(alert) => {
                let title = alert.title.clone().unwrap_or_else(|| alert.alert_type.default_title().to_owned());
                let style = Style { bold: true, colour: Some(MAGENTA), ..Style::default() };
                let mut body = vec![style.paint(&clean(&title), self.colour)];
                body.extend(self.blocks(node, inside_quote(columns), true));
                self.quote(body)
            }
            NodeValue::List(list) => {
                let start = (list.list_type == ListType::Ordered).then_some(list.start);
                self.list(node, start, list.tight, columns)
            }
            NodeValue::CodeBlock(code) => self.verbatim(&code.literal, Style { colour: Some(YELLOW), ..Style::default() }),
            NodeValue::HtmlBlock(html) => self.verbatim(&without_comments(&html.literal), Style { dim: true, ..Style::default() }),
            NodeValue::FrontMatter(front) => self.verbatim(front.trim().trim_matches('-'), Style { dim: true, ..Style::default() }),
            NodeValue::ThematicBreak => vec![Style { dim: true, ..Style::default() }.paint(&"─".repeat(columns), self.colour)],
            NodeValue::Table(_) => table::draw(&self.rows(node), columns, self.colour),
            NodeValue::FootnoteDefinition(note) => {
                let label = format!("[{}] ", clean(&note.name));
                self.hanging(&label, &" ".repeat(width(&label)), self.blocks(node, columns.saturating_sub(width(&label)), true))
            }
            _ => self.blocks(node, columns, true),
        }
    }

    fn wrapped(&self, spans: &[Span], columns: usize) -> Vec<String> {
        wrap(spans, columns).iter().map(|line| line.paint(self.colour)).collect()
    }

    /// The top two levels are underlined by the terminal, which sits against
    /// the words; a row of line characters leaves a gap. With no styles to tell
    /// a heading from a paragraph it keeps its `#`s.
    fn heading<'a>(&self, node: &'a AstNode<'a>, level: u8, columns: usize) -> Vec<String> {
        let colour = match level {
            1 => Some(MAGENTA),
            2 => Some(CYAN),
            _ => None,
        };
        let style = Style { bold: true, underline: level <= 2, colour, ..Style::default() };
        let mut spans = self.inline(node, style);
        if !self.colour {
            spans.insert(0, Span::new(format!("{} ", "#".repeat(level.into())), style));
        }
        self.wrapped(&spans, columns)
    }

    fn quote(&self, body: Vec<String>) -> Vec<String> {
        let bar = Style { dim: true, ..Style::default() }.paint("│", self.colour);
        body.iter()
            .map(|line| if line.is_empty() { bar.clone() } else { format!("{bar} {line}") })
            .collect()
    }

    fn list<'a>(&self, node: &'a AstNode<'a>, start: Option<usize>, tight: bool, columns: usize) -> Vec<String> {
        let mut out = Vec::new();
        for (index, item) in node.children().enumerate() {
            let number = start.map(|start| format!("{}. ", start + index));
            let marker = match &item.data.borrow().value {
                NodeValue::TaskItem(task) => {
                    let tick = if task.symbol.is_some() { "☑ " } else { "☐ " };
                    number.unwrap_or_default() + tick
                }
                _ => number.unwrap_or_else(|| "• ".to_owned()),
            };
            let indent = width(&marker);
            let body = self.blocks(item, columns.saturating_sub(indent).max(MIN_WIDTH), !tight);
            if !tight && !out.is_empty() {
                out.push(String::new());
            }
            out.extend(self.hanging(&marker, &" ".repeat(indent), body));
        }
        out
    }

    /// `body` with `first` before its first line and `rest` before the others.
    fn hanging(&self, first: &str, rest: &str, body: Vec<String>) -> Vec<String> {
        if body.is_empty() {
            return vec![first.trim_end().to_owned()];
        }
        body.iter()
            .enumerate()
            .map(|(index, line)| match (index, line.is_empty()) {
                (0, _) => format!("{first}{line}"),
                (_, true) => String::new(),
                (_, false) => format!("{rest}{line}"),
            })
            .collect()
    }

    /// Lines kept as written, indented; the terminal wraps any that are long.
    fn verbatim(&self, text: &str, style: Style) -> Vec<String> {
        clean(text.trim_matches('\n')).lines().map(|line| format!("    {}", style.paint(line, self.colour))).collect()
    }

    fn rows<'a>(&self, table: &'a AstNode<'a>) -> Vec<Vec<table::Cell>> {
        table.children().map(|row| row.children().map(|cell| self.inline(cell, Style::default())).collect()).collect()
    }

    fn inline<'a>(&self, node: &'a AstNode<'a>, style: Style) -> Vec<Span> {
        let mut spans = Vec::new();
        for child in node.children() {
            self.span(child, style, &mut spans);
        }
        spans
    }

    fn span<'a>(&self, node: &'a AstNode<'a>, style: Style, out: &mut Vec<Span>) {
        let push = |out: &mut Vec<Span>, text: &str, style: Style| out.push(Span::new(clean(text), style));
        let nested = |style: Style, out: &mut Vec<Span>| out.extend(self.inline(node, style));
        let dim = Style { dim: true, ..style };
        match &node.data.borrow().value {
            NodeValue::Text(text) => push(out, text, style),
            NodeValue::Code(code) => push(out, &code.literal, Style { colour: Some(YELLOW), ..style }),
            NodeValue::SoftBreak => push(out, " ", style),
            NodeValue::LineBreak => out.push(Span::new(BREAK, style)),
            NodeValue::Emph => nested(Style { italic: true, ..style }, out),
            NodeValue::Strong => nested(Style { bold: true, ..style }, out),
            NodeValue::Strikethrough => nested(Style { strike: true, ..style }, out),
            NodeValue::Link(link) => self.link(node, &link.url, style, out),
            NodeValue::Image(link) => {
                let alt: String = self.inline(node, style).into_iter().map(|span| span.text).collect();
                let label = if alt.is_empty() { "[image]".to_owned() } else { format!("[image: {alt}]") };
                let start = out.len();
                push(out, &label, style);
                push(out, " ", style);
                push(out, &format!("({})", link.url), dim);
                make_clickable(&mut out[start..], &link.url);
            }
            NodeValue::FootnoteReference(note) => push(out, &format!("[{}]", note.name), dim),
            NodeValue::HtmlInline(html) => match html_tag(html) {
                Some("br") => out.push(Span::new(BREAK, style)),
                _ => push(out, &without_comments(html), dim),
            },
            _ => nested(style, out),
        }
    }

    /// The link's words, then its address when the words do not already show it.
    fn link<'a>(&self, node: &'a AstNode<'a>, url: &str, style: Style, out: &mut Vec<Span>) {
        let start = out.len();
        out.extend(self.inline(node, Style { underline: true, colour: Some(CYAN), ..style }));
        let shown: String = out[start..].iter().map(|span| span.text.as_str()).collect();
        if !url.is_empty() && shown != url && url != format!("mailto:{shown}") {
            out.push(Span::new(" ", style));
            out.push(Span::new(clean(&format!("({url})")), Style { dim: true, ..style }));
        }
        make_clickable(&mut out[start..], url);
    }
}

/// Make every span open `url`, if it is an address a click may open.
fn make_clickable(spans: &mut [Span], url: &str) {
    if let Some(target) = link_target(url) {
        spans.iter_mut().for_each(|span| span.link = Some(target.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(markdown: &str) -> String {
        render(markdown, 40, false)
    }

    #[test]
    fn headings_paragraphs_and_marks_read_without_their_syntax() {
        assert_eq!(plain("# Title\n\nSome **bold** and *soft* `code`."), "# Title\n\nSome bold and soft code.");
    }

    #[test]
    fn a_heading_takes_one_line_and_the_top_two_are_underlined_by_the_terminal() {
        assert_eq!(render("# One", 40, true), "\x1b[1;4;35mOne\x1b[0m");
        assert_eq!(render("## Two", 40, true), "\x1b[1;4;36mTwo\x1b[0m");
        assert_eq!(render("### Three", 40, true), "\x1b[1mThree\x1b[0m");
        assert_eq!(plain("## Two\n### Three"), "## Two\n\n### Three");
    }

    #[test]
    fn lists_keep_their_markers_numbers_and_boxes() {
        assert_eq!(plain("- a\n- b\n  - c"), "• a\n• b\n  • c");
        assert_eq!(plain("3. x\n4. y"), "3. x\n4. y");
        assert_eq!(plain("- [ ] open\n- [x] done"), "☐ open\n☑ done");
        assert_eq!(plain("- one two three four five six seven eight nine"), "• one two three four five six seven\n  eight nine");
    }

    #[test]
    fn quotes_code_rules_links_and_images() {
        assert_eq!(plain("> said\n>\n> again"), "│ said\n│\n│ again");
        assert_eq!(plain("```\nlet a = 1;\n\n  b\n```"), "    let a = 1;\n    \n      b");
        assert_eq!(plain("a\n\n***\n\nb"), format!("a\n\n{}\n\nb", "─".repeat(40)));
        assert_eq!(plain("[docs](https://x.dev) <https://y.dev>"), "docs (https://x.dev) https://y.dev");
        assert_eq!(plain("![a cat](images/c.png)"), "[image: a cat] (images/c.png)");
        assert_eq!(plain("see [[Other note]] and [[Page|that page]]"), "see Other note and that page");
    }

    #[test]
    fn front_matter_is_set_apart_and_a_table_is_drawn() {
        assert_eq!(plain("---\ntags: a\n---\n\nBody"), "    tags: a\n\nBody");
        assert!(plain("| a | b |\n|---|---|\n| 1 | 2 |").starts_with("┌───┬───┐\n│ a │ b │\n├───┼───┤"));
    }

    #[test]
    fn colour_adds_escapes_and_none_come_from_the_note_itself() {
        assert!(render("**b**", 40, true).contains("\x1b[1mb\x1b[0m"));
        let hostile = "a\x1b[2Jb `\x1b]8;;x` \n\n```\n\x1b[31m\n```";
        assert!(!render(hostile, 40, false).contains('\x1b'));
    }

    #[test]
    fn a_numbered_checklist_keeps_its_numbers() {
        assert_eq!(plain("1. [ ] a\n2. [x] b"), "1. ☐ a\n2. ☑ b");
    }

    #[test]
    fn a_callout_is_named_instead_of_showing_its_tag() {
        assert_eq!(plain("> [!NOTE]\n> Mind this."), "│ Note\n│ Mind this.");
        assert_eq!(plain("> [!WARNING] Hot surface\n> Wait."), "│ Hot surface\n│ Wait.");
    }

    #[test]
    fn a_br_breaks_the_line_and_comments_stay_hidden() {
        assert_eq!(plain("one<br>two<br />three <!-- no -->"), "one\ntwo\nthree");
        assert_eq!(plain("<!-- hidden\nstill -->\n\nshown"), "shown");
    }

    fn opens(url: &str) -> String {
        format!("\x1b]8;;{url}\x1b\\")
    }

    const CLOSES: &str = "\x1b]8;;\x1b\\";

    #[test]
    fn the_words_and_the_address_of_a_web_link_both_open_it() {
        let drawn = render("[the **map**](https://x.dev/m)", 60, true);
        let open = opens("https://x.dev/m");
        assert_eq!(drawn.matches(&open).count(), drawn.matches(CLOSES).count());
        for shown in ["the ", "map", "(https://x.dev/m)"] {
            let before = &drawn[..drawn.find(shown).expect(shown)];
            assert!(before.rfind(&open) > before.rfind(CLOSES), "{shown} is not inside a link: {drawn:?}");
        }
        assert!(render("<https://y.dev> <a@b.co>", 60, true).contains(&opens("mailto:a@b.co")));
    }

    #[test]
    fn every_line_of_a_wrapped_address_opens_the_whole_page() {
        let url = "https://example.com/a/very/long/path/that/cannot/fit/on/one/line";
        let drawn = render(&format!("<{url}>"), 24, true);
        assert!(drawn.lines().count() > 1);
        assert!(drawn.lines().all(|line| line.contains(&opens(url)) && line.ends_with(CLOSES)), "{drawn:?}");
    }

    #[test]
    fn only_web_and_mail_addresses_are_made_clickable() {
        for note in ["[a](notes/b.md)", "[a](file:///etc/passwd)", "[a](javascript:alert(1))", "![i](c.png)"] {
            assert!(!render(note, 60, true).contains("\x1b]8"), "{note}");
        }
        assert!(!plain("[a](https://x.dev)").contains('\x1b'));
    }

    #[test]
    fn an_address_reaches_the_terminal_as_printable_ascii() {
        let drawn = render("[a](<https://x.dev/é b\u{9c}>)", 60, true);
        assert!(drawn.contains(&opens("https://x.dev/%C3%A9%20b%C2%9C")), "{drawn:?}");
    }
}
