//! HTML of a note in its export.
//!
//! Nothing here can clean HTML, so none of it goes in as written: the front end
//! cleans it as it does for the editor and hands over a `{ source → html }` map.
//! HTML that has no entry is shown as its source. A comment, and a tag in the
//! text with no entry, is left out.

use std::collections::HashMap;

use comrak::nodes::{AstNode, NodeValue};

/// What HTML is looked up by, the same as `htmlDrawn.ts`. The spaces in front
/// of its lines are kept: in `<pre>` they are seen.
fn key_of(html: &str) -> String {
    let html = html.replace("\r\n", "\n").replace('\r', "\n");
    html.trim_matches([' ', '\t', '\n']).to_owned()
}

/// Whether all of `html` is one comment.
fn is_comment(html: &str) -> bool {
    let html = html.trim();
    html.starts_with("<!--") && html.find("-->") == Some(html.len().saturating_sub(3))
}

/// Put `drawn` in the place of the HTML under `root`.
pub(super) fn put_html_drawn<'a>(root: &'a AstNode<'a>, drawn: &HashMap<String, String>) {
    for node in root.descendants() {
        let mut data = node.data.borrow_mut();
        let shown = match &data.value {
            NodeValue::HtmlBlock(block) => match drawn.get(&key_of(&block.literal)) {
                Some(html) => Some(format!("{html}\n")),
                None if is_comment(&block.literal) => None,
                None => Some(source_block(&block.literal) + "\n"),
            },
            NodeValue::HtmlInline(tag) => drawn.get(&key_of(tag)).cloned(),
            _ => None,
        };
        if let Some(html) = shown {
            data.value = NodeValue::Raw(html);
        }
    }
}

fn source_block(html: &str) -> String {
    format!("<pre><code class=\"language-html\">{}</code></pre>", super::escape_html(html))
}
