//! The words on an image card, picked from a note: its front matter first
//! (`category`, `title`, `author`, `subtitle`, `date`, with common other
//! names), then its first heading or file name. The export dialog does the
//! same in `cardContent.ts`; the two pick alike so a card reads the same from
//! the app and the command line.

use super::card::CardContent;

const EYEBROW: [&str; 5] = ["category", "eyebrow", "kicker", "section", "series"];
const TITLE: [&str; 1] = ["title"];
const AUTHOR: [&str; 3] = ["author", "authors", "by"];
const SUBTITLE: [&str; 4] = ["subtitle", "description", "summary", "abstract"];
const DATE: [&str; 3] = ["date", "year", "published"];

/// The card's words for `markdown`, a note named `file_stem`. A non-empty
/// `selection` is the quote; otherwise the quote is the first paragraph.
pub fn card_content_for(markdown: &str, file_stem: &str, selection: &str) -> CardContent {
    let (fields, body) = split_front_matter(markdown);
    let pick = |keys: &[&str]| keys.iter().find_map(|key| fields.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str()).filter(|value| !value.is_empty())).unwrap_or("").to_owned();
    let quote = match plain(&selection.split_whitespace().collect::<Vec<_>>().join(" ")) {
        selected if !selected.is_empty() => selected,
        _ => first_paragraph(body),
    };
    CardContent {
        eyebrow: pick(&EYEBROW),
        title: Some(pick(&TITLE)).filter(|title| !title.is_empty()).or_else(|| first_heading(body)).unwrap_or_else(|| file_stem.to_owned()),
        author: pick(&AUTHOR),
        subtitle: pick(&SUBTITLE),
        date: card_date(&pick(&DATE)),
        quote,
        body: body.to_owned(),
    }
}

/// The note's front matter as lowercase keys with one line of text each (lists
/// joined with commas), and the text after it. A note with none has no fields.
fn split_front_matter(markdown: &str) -> (Vec<(String, String)>, &str) {
    let markdown = markdown.trim_start_matches('\u{feff}');
    let Some(rest) = markdown.strip_prefix("---\n").or_else(|| markdown.strip_prefix("---\r\n")) else {
        return (Vec::new(), markdown);
    };
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        let text = line.trim_end_matches(['\r', '\n']);
        if text.trim_end() == "---" || text.trim_end() == "..." {
            return (fields, &rest[offset..]);
        }
        if let Some(item) = text.trim_start().strip_prefix("- ").filter(|_| text.starts_with([' ', '-'])) {
            if let Some((_, value)) = fields.last_mut() {
                append_item(value, item);
            }
        } else if !text.starts_with([' ', '\t']) {
            if let Some((key, value)) = text.split_once(':') {
                fields.push((key.trim().to_lowercase(), field_text(value.trim())));
            }
        }
    }
    (Vec::new(), markdown)
}

fn append_item(value: &mut String, item: &str) {
    let item = unquote(item.trim());
    if !value.is_empty() {
        value.push_str(", ");
    }
    value.push_str(item);
}

/// A scalar without its quotes, or a `[a, b]` list joined.
fn field_text(value: &str) -> String {
    match value.strip_prefix('[').and_then(|inner| inner.strip_suffix(']')) {
        Some(inner) => inner.split(',').map(|item| unquote(item.trim())).filter(|item| !item.is_empty()).collect::<Vec<_>>().join(", "),
        None => unquote(value).to_owned(),
    }
}

fn unquote(value: &str) -> &str {
    ['"', '\''].iter().find_map(|quote| value.strip_prefix(*quote)?.strip_suffix(*quote)).unwrap_or(value)
}

/// A date reads best on a card as its year, unless it is already words.
fn card_date(value: &str) -> String {
    let bytes = value.as_bytes();
    let iso = bytes.len() >= 10
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit);
    if iso { value[..4].to_owned() } else { value.to_owned() }
}

fn first_heading(body: &str) -> Option<String> {
    body.lines().find_map(|line| {
        let text = line.trim_start_matches('#');
        let hashes = line.len() - text.len();
        (1..=6).contains(&hashes).then(|| text.strip_prefix(' ')).flatten().map(|heading| plain(heading.trim())).filter(|heading| !heading.is_empty())
    })
}

/// The first paragraph of prose: not a heading, list, quote, table or fence.
fn first_paragraph(body: &str) -> String {
    let normalized = body.replace("\r\n", "\n");
    let found = normalized.split("\n\n").map(str::trim).find(|block| !block.is_empty() && !is_not_prose(block)).map(str::to_owned);
    found.map(|block| plain(&block.lines().map(str::trim).collect::<Vec<_>>().join(" "))).unwrap_or_default()
}

fn is_not_prose(block: &str) -> bool {
    let numbered = block.trim_start_matches(|c: char| c.is_ascii_digit());
    block.starts_with(['#', '>', '|'])
        || ["- ", "* ", "+ ", "```", "~~~", "---"].iter().any(|marker| block.starts_with(marker))
        || (numbered.len() < block.len() && numbered.starts_with(". "))
}

/// Markdown marks off a line of prose: images go, links and wiki links keep
/// their words, emphasis and code marks are dropped.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if let Some((skip, text)) = link_at(rest) {
            out.push_str(&text);
            rest = &rest[skip..];
        } else {
            if !matches!(c, '*' | '_' | '`' | '~') {
                out.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out.trim().to_owned()
}

/// If `text` starts with an image, link or wiki link: how much it takes, and
/// the words it leaves.
fn link_at(text: &str) -> Option<(usize, String)> {
    if let Some(inner) = text.strip_prefix("[[") {
        let end = inner.find("]]")?;
        let target = &inner[..end];
        let label = target.split_once('|').map_or(target, |(_, label)| label);
        return Some((end + 4, label.to_owned()));
    }
    let (is_image, open) = match text.strip_prefix("![") {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('[')?),
    };
    let label_end = open.find(']')?;
    let after = open[label_end + 1..].strip_prefix('(')?;
    let url_end = after.find(')')?;
    let skip = text.len() - (after.len() - url_end - 1);
    Some((skip, if is_image { String::new() } else { open[..label_end].to_owned() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_words_come_from_the_front_matter() {
        let note = [
            "---",
            "category: Graduate Mathematics",
            "title: Alpöge-Claude-Riemann Theorem",
            "author: [GPT-6.2 Astra]",
            "description: Prime sums, theta lifts, and zeros of Dirichlet L-functions",
            "date: 2026-03-14",
            "---",
            "# Something else",
            "",
            "The *first* paragraph.",
        ]
        .join("\n");
        let content = card_content_for(&note, "theorem", "");
        assert_eq!(content.eyebrow, "Graduate Mathematics");
        assert_eq!(content.title, "Alpöge-Claude-Riemann Theorem");
        assert_eq!(content.author, "GPT-6.2 Astra");
        assert_eq!(content.subtitle, "Prime sums, theta lifts, and zeros of Dirichlet L-functions");
        assert_eq!(content.date, "2026");
        assert_eq!(content.quote, "The first paragraph.");
        assert!(content.body.starts_with("# Something else"));
    }

    #[test]
    fn the_title_falls_back_to_the_first_heading_then_the_file_name() {
        let method = card_content_for("## Method\n\nText.", "a", "");
        assert_eq!((method.title.as_str(), method.eyebrow.as_str(), method.author.as_str()), ("Method", "", ""));
        assert_eq!(card_content_for("Just prose.", "Plan for May", "").title, "Plan for May");
    }

    #[test]
    fn a_byte_order_mark_does_not_hide_the_front_matter() {
        assert_eq!(card_content_for("\u{feff}---\ntitle: Plan\n---\nText.", "a", "").title, "Plan");
        assert_eq!(card_content_for("\u{feff}# Method\n\nText.", "a", "").title, "Method");
    }

    #[test]
    fn a_selection_is_the_quote_as_plain_words() {
        let quote = card_content_for("# T\n\nOther.", "a", "We **recruited**\nnurses by [purposive](x) sampling").quote;
        assert_eq!(quote, "We recruited nurses by purposive sampling");
    }

    #[test]
    fn the_quote_skips_headings_lists_and_fences() {
        assert_eq!(card_content_for("# T\n\n- a list\n\n```\ncode\n```\n\nThe real one.", "a", "").quote, "The real one.");
        assert_eq!(card_content_for("1. one\n\n> said\n\n| a | b |\n\nProse here.", "a", "").quote, "Prose here.");
    }

    #[test]
    fn front_matter_values_lose_their_quotes_and_lists_are_joined() {
        let note = "---\nTitle: \"Quoted: yes\"\nauthors:\n  - Ada\n  - 'Bo'\nby: [X, \"Y\"]\n---\nbody";
        let content = card_content_for(note, "n", "");
        assert_eq!(content.title, "Quoted: yes");
        assert_eq!(content.author, "Ada, Bo");
        assert_eq!(card_content_for("---\nby: [X, \"Y\"]\n---\n", "n", "").author, "X, Y");
    }

    #[test]
    fn text_that_only_looks_like_front_matter_is_prose() {
        let content = card_content_for("---\nno closing line\n\nText", "n", "");
        assert_eq!(content.title, "n");
        assert!(content.body.starts_with("---"));
    }

    #[test]
    fn links_images_and_wiki_links_keep_their_words() {
        let quote = card_content_for("![x](a.png) See [[Plan|the plan]] and [[Other]], `code` ~~gone~~.", "n", "").quote;
        assert_eq!(quote, "See the plan and Other, code gone.");
    }

    #[test]
    fn a_date_in_words_is_left_as_it_is() {
        assert_eq!(card_content_for("---\ndate: Spring 2026\n---\n", "n", "").date, "Spring 2026");
    }
}
