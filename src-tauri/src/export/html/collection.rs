//! Several notes as one document: each note is its own section, starting on a
//! new page and carrying its title as a heading.

use std::collections::HashMap;
use std::path::Path;

use super::{escape_html, inline_local_images, markdown_to_body, wrap_document};
use crate::export::typeface::ExportTypefaces;

/// One note of a combined document.
pub struct Section<'a> {
    /// The heading used when the note does not open with its own.
    pub title: &'a str,
    pub markdown: &'a str,
    /// The folder the note lives in; its relative images resolve against it.
    pub dir: &'a Path,
}

/// The notes, in the order given, as one self-contained HTML document titled
/// `title`.
pub fn render_collection(title: &str, sections: &[Section<'_>], typefaces: &ExportTypefaces) -> String {
    let body: String = sections.iter().map(render_section).collect();
    wrap_document(title, &body, typefaces)
}

fn render_section(section: &Section<'_>) -> String {
    let body = inline_local_images(&markdown_to_body(section.markdown, HashMap::new()), section.dir);
    let heading = if body.trim_start().starts_with("<h1") {
        String::new()
    } else {
        format!("<h1>{}</h1>\n", escape_html(section.title))
    };
    format!("<section class=\"note\">\n{heading}{body}</section>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(sections: &[Section<'_>]) -> String {
        render_collection("Folder", sections, &ExportTypefaces::default())
    }

    fn section<'a>(title: &'a str, markdown: &'a str) -> Section<'a> {
        Section { title, markdown, dir: Path::new(".") }
    }

    #[test]
    fn every_note_is_a_section_in_the_order_given() {
        let html = render(&[section("b", "# Beta\n\nsecond"), section("a", "# Alpha\n\nfirst")]);
        assert_eq!(html.matches("<section class=\"note\">").count(), 2);
        assert!(html.find("Beta").unwrap() < html.find("Alpha").unwrap());
    }

    #[test]
    fn a_note_without_a_title_gets_its_file_name() {
        let html = render(&[section("Shopping & Plans", "just a paragraph")]);
        assert!(html.contains("<h1>Shopping &amp; Plans</h1>"), "{html}");
    }

    #[test]
    fn a_note_with_its_own_title_is_not_titled_twice() {
        let html = render(&[section("file-name", "# Real title\n\ntext")]);
        assert!(!html.contains("file-name</h1>"), "{html}");
        assert_eq!(html.matches("<h1").count(), 1);
    }

    #[test]
    fn front_matter_is_not_a_title() {
        let html = render(&[section("note", "---\ntags: x\n---\n\nbody")]);
        assert!(html.contains("<h1>note</h1>"), "{html}");
        assert!(!html.contains("tags"), "{html}");
    }

    #[test]
    fn the_document_carries_the_collection_title() {
        assert!(render(&[]).contains("<title>Folder</title>"));
    }
}
