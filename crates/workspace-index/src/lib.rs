//! Pure markdown workspace index + search core.
//!
//! This crate owns the *logic* of building a workspace index (parsing
//! headings, tags, frontmatter, and links into a snapshot) and searching
//! it. It deliberately has **no** Tauri, filesystem, or SQLite
//! dependency, so it compiles to both:
//!
//!   * **native** — consumed by `src-tauri`, which scans the real folder
//!     off disk, calls [`build_snapshot`], mirrors records into SQLite,
//!     and caches the snapshot; and
//!   * **WASM** — consumed by the browser via the `workspace-index-wasm`
//!     wrapper, which feeds in the virtual-workspace file contents.
//!
//! Both frontends run the *same* code over the same `{path, content}`
//! input, which is the whole point: one implementation, no TS-fallback
//! drift. This mirrors `bob-rs`'s "pure, reusable" discipline.
//!
//! Two inputs that depend on the host are passed *in* rather than
//! computed here, so the core stays clock-free and fs-free (and so it
//! never calls `SystemTime::now()`, which panics on `wasm32`):
//! `duration_ms` and `indexed_at_ms`. Likewise `content_hash` is the
//! caller's choice — native uses the SHA-256 the rest of the app uses;
//! [`IndexedDocument::from_content`] supplies a cheap stable hash for
//! callers that don't care.

mod markdown_path;

pub use markdown_path::{
    is_markdown_path, markdown_extension, strip_markdown_extension, MARKDOWN_EXTENSIONS,
};

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A half-open `[start, end)` UTF-8 byte range into a document's source.
///
/// The single coordinate type shared across the index, comment, and
/// search wire formats. Persisted positions are always byte offsets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceRange {
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceIndexSnapshot {
    pub backlinks: Vec<BacklinkRecord>,
    pub documents: Vec<IndexedDocument>,
    pub duration_ms: u128,
    pub frontmatter: Vec<FrontmatterRecord>,
    pub graph_edges: Vec<GraphEdgeRecord>,
    pub indexed_at_ms: i64,
    pub indexed_document_count: usize,
    pub tags: Vec<TagRecord>,
    pub workspace_id: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IndexedDocument {
    pub content_hash: String,
    pub doc_id: String,
    pub path: String,
    pub title: String,
    #[serde(skip_serializing)]
    content: String,
}

impl IndexedDocument {
    /// Construct from fully-resolved fields. The native command uses this
    /// with the app's SHA-256 `content_hash` and its own title logic, so
    /// the desktop snapshot is byte-for-byte what it was before.
    pub fn new(
        doc_id: String,
        path: String,
        title: String,
        content_hash: String,
        content: String,
    ) -> Self {
        Self {
            content_hash,
            doc_id,
            path,
            title,
            content,
        }
    }

    /// Convenience for callers (the WASM wrapper) that just have
    /// `{doc_id, path, content}`: derives the title from the first
    /// heading (then the path stem) and a cheap stable content hash.
    pub fn from_content(doc_id: String, path: String, content: String) -> Self {
        let title = title_from_markdown(&content)
            .or_else(|| title_from_path(&path))
            .unwrap_or_else(|| path.clone());
        let content_hash = hash_content(&content);
        Self {
            content_hash,
            doc_id,
            path,
            title,
            content,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BacklinkRecord {
    pub kind: LinkKind,
    pub label: String,
    pub source_doc_id: String,
    pub source_path: String,
    pub source_range: SourceRange,
    pub target_doc_id: Option<String>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdgeRecord {
    pub from_doc_id: String,
    pub from_path: String,
    pub kind: LinkKind,
    pub source_range: SourceRange,
    pub to_doc_id: Option<String>,
    pub to_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TagRecord {
    pub doc_id: String,
    pub kind: TagKind,
    pub path: String,
    pub source_range: SourceRange,
    pub tag: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FrontmatterRecord {
    pub doc_id: String,
    pub key: String,
    pub path: String,
    pub source_range: SourceRange,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LinkKind {
    Markdown,
    Wikilink,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TagKind {
    Frontmatter,
    Inline,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub doc_id: String,
    pub path: String,
    pub ranges: Vec<SourceRange>,
    pub score: f32,
    pub snippet: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MarkdownLink {
    kind: LinkKind,
    label: String,
    range: SourceRange,
    target_path: String,
}

/// A parsed frontmatter field: `(key, value, byte range of the value)`.
type FrontmatterField = (String, String, SourceRange);
/// A parsed tag: `(tag text, kind, byte range)`.
type ParsedTag = (String, TagKind, SourceRange);

struct DocumentParseResult {
    frontmatter: Vec<FrontmatterField>,
    links: Vec<MarkdownLink>,
    tags: Vec<ParsedTag>,
}

/// Build a workspace index snapshot from already-loaded documents.
///
/// `duration_ms` and `indexed_at_ms` are supplied by the host (the core
/// has no clock) so this stays deterministic and `wasm32`-safe.
pub fn build_snapshot(
    workspace_id: String,
    documents: Vec<IndexedDocument>,
    duration_ms: u128,
    indexed_at_ms: i64,
) -> WorkspaceIndexSnapshot {
    let lookup = DocumentLookup::new(&documents);
    let mut backlinks = Vec::new();
    let mut frontmatter = Vec::new();
    let mut graph_edges = Vec::new();
    let mut tags = Vec::new();

    for document in &documents {
        let parsed = parse_markdown_document(&document.path, &document.content, &lookup);
        for (key, value, source_range) in parsed.frontmatter {
            frontmatter.push(FrontmatterRecord {
                doc_id: document.doc_id.clone(),
                key,
                path: document.path.clone(),
                source_range,
                value,
            });
        }
        for (tag, kind, source_range) in parsed.tags {
            tags.push(TagRecord {
                doc_id: document.doc_id.clone(),
                kind,
                path: document.path.clone(),
                source_range,
                tag,
            });
        }
        for link in parsed.links {
            let target_doc_id = lookup.doc_id_by_path.get(&link.target_path).cloned();
            backlinks.push(BacklinkRecord {
                kind: link.kind,
                label: link.label.clone(),
                source_doc_id: document.doc_id.clone(),
                source_path: document.path.clone(),
                source_range: link.range.clone(),
                target_doc_id: target_doc_id.clone(),
                target_path: link.target_path.clone(),
            });
            graph_edges.push(GraphEdgeRecord {
                from_doc_id: document.doc_id.clone(),
                from_path: document.path.clone(),
                kind: link.kind,
                source_range: link.range,
                to_doc_id: target_doc_id,
                to_path: link.target_path,
            });
        }
    }

    backlinks.sort_by(|a, b| {
        a.target_path
            .cmp(&b.target_path)
            .then_with(|| a.source_path.cmp(&b.source_path))
            .then_with(|| a.source_range.start.cmp(&b.source_range.start))
    });
    frontmatter.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| a.key.cmp(&b.key))
            .then_with(|| a.source_range.start.cmp(&b.source_range.start))
    });
    graph_edges.sort_by(|a, b| {
        a.from_path
            .cmp(&b.from_path)
            .then_with(|| a.to_path.cmp(&b.to_path))
            .then_with(|| a.source_range.start.cmp(&b.source_range.start))
    });
    tags.sort_by(|a, b| {
        a.tag
            .cmp(&b.tag)
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.source_range.start.cmp(&b.source_range.start))
    });

    WorkspaceIndexSnapshot {
        backlinks,
        indexed_document_count: documents.len(),
        documents,
        duration_ms,
        frontmatter,
        graph_edges,
        indexed_at_ms,
        tags,
        workspace_id,
    }
}

/// Search a snapshot for `query`, returning up to `limit` ranked hits.
pub fn search_snapshot(
    snapshot: &WorkspaceIndexSnapshot,
    query: &str,
    limit: usize,
) -> Vec<SearchHit> {
    let query = query.trim();
    if query.is_empty() || limit == 0 {
        return Vec::new();
    }
    let terms = query_terms(query);
    let mut hits = Vec::new();

    for document in &snapshot.documents {
        let ranges = query_ranges(&document.content, query, &terms);
        let title_match = all_terms_contained(&document.title, query, &terms);
        let path_match = all_terms_contained(&document.path, query, &terms);
        // A doc matches when every query term lands in *some* field
        // (content, title, or path) — this catches a query mixing a
        // filename word with a body concept (`chapter 02 hcf`), where no
        // single field holds every term. The cheap field signals and a
        // single-term content hit decide most queries before the
        // cross-field scan lowercases the whole body.
        let single_term_in_content = terms.len() == 1 && !ranges.is_empty();
        let matched = title_match
            || path_match
            || single_term_in_content
            || all_terms_covered(document, &terms);
        if !matched {
            continue;
        }
        // Content ranges stay the dominant signal; a per-term filename
        // match scores high enough that a filename query surfaces the
        // file even when none of those words appear in the body.
        let mut score = (ranges.len() as f32) * 10.0;
        if title_match {
            score += 8.0;
        }
        if path_match {
            score += 4.0;
        }
        // Typing a filename is a high-precision signal: when the query
        // reads as a contiguous, in-order run at the *start* of the
        // basename it must outrank docs that merely accumulate incidental
        // substring hits (a memo whose body says "Chapter 2", or `02`
        // landing inside a `2026` path). The boost clears the realistic
        // content-range ceiling so the named file leads; a mid-name run
        // earns a smaller, content-comparable bump.
        score += filename_match_boost(&document.path, &terms);
        hits.push(SearchHit {
            doc_id: document.doc_id.clone(),
            path: document.path.clone(),
            ranges: ranges.clone(),
            score,
            snippet: snippet_for(&document.content, ranges.first()),
            title: document.title.clone(),
        });
    }

    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.path.cmp(&b.path))
    });
    hits.truncate(limit);
    hits
}

/// First Markdown heading text, if the document opens with one.
pub fn title_from_markdown(content: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') {
            return None;
        }
        let heading_marks = trimmed.chars().take_while(|ch| *ch == '#').count();
        if !(1..=6).contains(&heading_marks) {
            return None;
        }
        let title = trimmed[heading_marks..].trim();
        (!title.is_empty()).then(|| title.to_owned())
    })
}

/// Title fallback: the file stem of a relative path.
pub fn title_from_path(relative_path: &str) -> Option<String> {
    Path::new(relative_path)
        .file_stem()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
}

// ---- Parsing ---------------------------------------------------------------

fn parse_markdown_document(
    source_path: &str,
    content: &str,
    lookup: &DocumentLookup,
) -> DocumentParseResult {
    let (frontmatter, frontmatter_tags, frontmatter_end) = parse_frontmatter(content);
    let mut tags = frontmatter_tags;
    tags.extend(parse_inline_tags(content, frontmatter_end));

    let mut links = parse_wikilinks(source_path, content, lookup);
    links.extend(parse_markdown_links(source_path, content, lookup));
    links.sort_by_key(|a| a.range.start);

    DocumentParseResult {
        frontmatter,
        links,
        tags,
    }
}

fn parse_frontmatter(content: &str) -> (Vec<FrontmatterField>, Vec<ParsedTag>, usize) {
    let Some(first_line_end) = content.find('\n') else {
        return (Vec::new(), Vec::new(), 0);
    };
    if content[..first_line_end].trim_end_matches('\r') != "---" {
        return (Vec::new(), Vec::new(), 0);
    }

    let mut fields = Vec::new();
    let mut tags = Vec::new();
    let mut in_tags_list = false;
    let mut offset = first_line_end + 1;
    while offset < content.len() {
        let next_line_end = content[offset..]
            .find('\n')
            .map(|relative| offset + relative + 1)
            .unwrap_or(content.len());
        let line = &content[offset..next_line_end];
        let line_without_newline = line.trim_end_matches(['\r', '\n']);
        let trimmed = line_without_newline.trim();
        if trimmed == "---" || trimmed == "..." {
            return (fields, tags, next_line_end);
        }

        let leading = line_without_newline.len() - line_without_newline.trim_start().len();
        let trimmed_start = line_without_newline.trim_start();
        if in_tags_list && trimmed_start.starts_with("- ") {
            let value_offset = offset + leading + 2;
            let value = trimmed_start[2..].trim();
            tags.extend(tags_from_frontmatter_value(
                value,
                byte_range(value_offset, value),
            ));
            offset = next_line_end;
            continue;
        }

        in_tags_list = false;
        if let Some(colon_index) = trimmed_start.find(':') {
            let key = trimmed_start[..colon_index].trim();
            let value = trimmed_start[colon_index + 1..].trim();
            if !key.is_empty() {
                let range = byte_range(offset + leading, trimmed_start.trim_end());
                fields.push((key.to_owned(), value.to_owned(), range.clone()));
                if key.eq_ignore_ascii_case("tags") {
                    if value.is_empty() {
                        in_tags_list = true;
                    } else {
                        let value_offset = offset
                            + leading
                            + colon_index
                            + 1
                            + leading_trim_count(&trimmed_start[colon_index + 1..]);
                        tags.extend(tags_from_frontmatter_value(
                            value,
                            byte_range(value_offset, value),
                        ));
                    }
                }
            }
        }
        offset = next_line_end;
    }

    (Vec::new(), Vec::new(), 0)
}

fn tags_from_frontmatter_value(
    value: &str,
    source_range: SourceRange,
) -> Vec<(String, TagKind, SourceRange)> {
    value
        .trim_matches(|ch| ch == '[' || ch == ']')
        .split([',', ' '])
        .map(|item| {
            item.trim()
                .trim_matches(|ch| ch == '"' || ch == '\'' || ch == '#')
        })
        .filter(|item| !item.is_empty())
        .map(|item| {
            (
                normalize_tag(item),
                TagKind::Frontmatter,
                source_range.clone(),
            )
        })
        .collect()
}

fn parse_inline_tags(content: &str, start_offset: usize) -> Vec<ParsedTag> {
    let mut tags = Vec::new();
    let mut index = start_offset;
    while index < content.len() {
        let Some(relative) = content[index..].find('#') else {
            break;
        };
        let hash = index + relative;
        let after_hash = hash + 1;
        if after_hash >= content.len() {
            break;
        }
        if is_heading_marker(content, hash) || is_embedded_in_word(content, hash) {
            index = after_hash;
            continue;
        }
        let mut end = after_hash;
        for (relative_index, ch) in content[after_hash..].char_indices() {
            if !is_tag_char(ch) {
                break;
            }
            end = after_hash + relative_index + ch.len_utf8();
        }
        if end > after_hash {
            let tag = normalize_tag(&content[after_hash..end]);
            tags.push((
                tag,
                TagKind::Inline,
                SourceRange {
                    start: hash as i64,
                    end: end as i64,
                },
            ));
        }
        index = end.max(after_hash);
    }
    tags
}

fn parse_wikilinks(
    source_path: &str,
    content: &str,
    lookup: &DocumentLookup,
) -> Vec<MarkdownLink> {
    let mut links = Vec::new();
    let mut index = 0;
    while index < content.len() {
        let Some(relative_start) = content[index..].find("[[") else {
            break;
        };
        let start = index + relative_start;
        let body_start = start + 2;
        let Some(relative_end) = content[body_start..].find("]]") else {
            break;
        };
        let body_end = body_start + relative_end;
        let body = &content[body_start..body_end];
        let (target, label) = wikilink_target_and_label(body);
        if !target.is_empty() {
            links.push(MarkdownLink {
                kind: LinkKind::Wikilink,
                label: label.to_owned(),
                range: SourceRange {
                    start: start as i64,
                    end: (body_end + 2) as i64,
                },
                target_path: resolve_document_target(source_path, target, lookup),
            });
        }
        index = body_end + 2;
    }
    links
}

fn parse_markdown_links(
    source_path: &str,
    content: &str,
    lookup: &DocumentLookup,
) -> Vec<MarkdownLink> {
    let mut links = Vec::new();
    let mut index = 0;
    while index < content.len() {
        let Some(close_label_relative) = content[index..].find("](") else {
            break;
        };
        let close_label = index + close_label_relative;
        let Some(open_label) = content[..close_label].rfind('[') else {
            index = close_label + 2;
            continue;
        };
        if open_label > 0 && content.as_bytes()[open_label - 1] == b'!' {
            index = close_label + 2;
            continue;
        }
        let target_start = close_label + 2;
        let Some(target_end_relative) = content[target_start..].find(')') else {
            break;
        };
        let target_end = target_start + target_end_relative;
        let raw_target = content[target_start..target_end].trim();
        if should_index_markdown_target(raw_target) {
            let label = content[open_label + 1..close_label].trim();
            links.push(MarkdownLink {
                kind: LinkKind::Markdown,
                label: if label.is_empty() { raw_target } else { label }.to_owned(),
                range: SourceRange {
                    start: open_label as i64,
                    end: (target_end + 1) as i64,
                },
                target_path: resolve_document_target(source_path, raw_target, lookup),
            });
        }
        index = target_end + 1;
    }
    links
}

// ---- Search helpers --------------------------------------------------------

/// Split a query into search terms. `_`/`-` are kept so intra-word
/// punctuation survives (`num_ctx`, `read-me`), but a term carrying *no*
/// alphanumeric character is dropped: a lone `-` from `Chapter 02 -` would
/// otherwise be a near-universal substring that inflates every doc's range
/// count and lets punctuation alone satisfy a match.
fn query_terms(query: &str) -> Vec<&str> {
    query
        .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '-')
        .filter(|term| term.chars().any(char::is_alphanumeric))
        .collect()
}

fn query_ranges(content: &str, query: &str, terms: &[&str]) -> Vec<SourceRange> {
    let mut ranges = exact_ranges(content, query, 6);
    if ranges.is_empty() {
        for term in terms {
            for range in term_ranges(content, term, 3) {
                if ranges.len() >= 6 {
                    break;
                }
                if !ranges.iter().any(|existing| existing == &range) {
                    ranges.push(range);
                }
            }
        }
    }
    if ranges.is_empty() && query.is_ascii() {
        ranges = ascii_case_insensitive_ranges(content, query, 6);
    }
    ranges
}

/// Byte ranges of a single term in content, case-insensitively for ASCII
/// terms (so a `hcf` query still snippets a body `HCF`). ASCII
/// lowercasing preserves byte offsets; non-ASCII terms stay exact to keep
/// the returned offsets valid against the original content.
fn term_ranges(content: &str, term: &str, limit: usize) -> Vec<SourceRange> {
    if term.is_ascii() {
        ascii_case_insensitive_ranges(content, term, limit)
    } else {
        exact_ranges(content, term, limit)
    }
}

fn exact_ranges(content: &str, needle: &str, limit: usize) -> Vec<SourceRange> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let mut offset = 0;
    while offset < content.len() && ranges.len() < limit {
        let Some(relative) = content[offset..].find(needle) else {
            break;
        };
        let start = offset + relative;
        let end = start + needle.len();
        ranges.push(SourceRange {
            start: start as i64,
            end: end as i64,
        });
        offset = end;
    }
    ranges
}

fn ascii_case_insensitive_ranges(content: &str, needle: &str, limit: usize) -> Vec<SourceRange> {
    if needle.is_empty() || !needle.is_ascii() {
        return Vec::new();
    }
    let haystack = content.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    exact_ranges(&haystack, &needle, limit)
}

fn snippet_for(content: &str, first_range: Option<&SourceRange>) -> String {
    let Some(range) = first_range else {
        return content
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
    };
    let start = previous_char_boundary(content, (range.start as usize).saturating_sub(48));
    let end = next_char_boundary(content, ((range.end as usize) + 96).min(content.len()));
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.push_str(content[start..end].trim());
    if end < content.len() {
        snippet.push('…');
    }
    snippet.replace('\n', " ")
}

// ---- Link resolution -------------------------------------------------------

fn wikilink_target_and_label(body: &str) -> (&str, &str) {
    let mut parts = body.splitn(2, '|');
    let target = parts.next().unwrap_or("").trim();
    let label = parts.next().unwrap_or(target).trim();
    (target, if label.is_empty() { target } else { label })
}

fn should_index_markdown_target(target: &str) -> bool {
    if target.is_empty() || target.starts_with('#') {
        return false;
    }
    if target.contains("://") || target.starts_with("mailto:") {
        return false;
    }
    let without_fragment = target.split('#').next().unwrap_or(target);
    let name = without_fragment.rsplit('/').next().unwrap_or(without_fragment);
    is_markdown_path(without_fragment) || !name.contains('.')
}

/// The workspace's documents as links look them up: by exact path, and by the
/// name a link may call them (see [`path_stem_matches`]). Built once per
/// snapshot, so resolving a link costs a lookup, not a pass over every path.
struct DocumentLookup {
    doc_id_by_path: HashMap<String, String>,
    /// Paths by the slug of their name with and without folders.
    paths_by_slug: HashMap<String, Vec<String>>,
}

impl DocumentLookup {
    fn new(documents: &[IndexedDocument]) -> Self {
        let mut paths_by_slug: HashMap<String, Vec<String>> = HashMap::new();
        for document in documents {
            let path = &document.path;
            let stem = strip_markdown_extension(path);
            let basename = stem.rsplit('/').next().unwrap_or(stem);
            let (stem_slug, basename_slug) = (slug_key(stem), slug_key(basename));
            if stem_slug != basename_slug {
                paths_by_slug.entry(stem_slug).or_default().push(path.clone());
            }
            paths_by_slug.entry(basename_slug).or_default().push(path.clone());
        }
        let doc_id_by_path = documents
            .iter()
            .map(|document| (document.path.clone(), document.doc_id.clone()))
            .collect();
        Self { doc_id_by_path, paths_by_slug }
    }

    /// The paths a link written as `name` can mean.
    fn paths_named(&self, name: &str) -> &[String] {
        self.paths_by_slug.get(&slug_key(name)).map_or(&[], Vec::as_slice)
    }
}

fn resolve_document_target(
    source_path: &str,
    raw_target: &str,
    lookup: &DocumentLookup,
) -> String {
    let target = raw_target
        .split('#')
        .next()
        .unwrap_or(raw_target)
        .trim()
        .replace('\\', "/");
    if target.is_empty() {
        return target;
    }

    // A link that names its extension means that file; one that doesn't could
    // be a note under any Markdown extension, `.md` first.
    let spellings: Vec<String> = if is_markdown_path(&target) {
        vec![target.clone()]
    } else {
        MARKDOWN_EXTENSIONS
            .iter()
            .map(|extension| format!("{target}.{extension}"))
            .collect()
    };

    let mut candidates = Vec::new();
    if target.contains('/') || target.starts_with('.') {
        let source_parent = Path::new(source_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        candidates.extend(spellings.iter().map(|spelling| normalize_path(source_parent.join(spelling))));
        candidates.extend(spellings.iter().map(|spelling| normalize_path(PathBuf::from(spelling))));
    } else {
        candidates.extend(spellings.iter().cloned());
        let named_extension = markdown_extension(&target);
        let name = strip_markdown_extension(&target);
        let mut by_name: Vec<&String> = lookup
            .paths_named(name)
            .iter()
            .filter(|path| {
                named_extension.is_none_or(|named| {
                    markdown_extension(path).is_some_and(|extension| extension.eq_ignore_ascii_case(named))
                })
            })
            .collect();
        by_name.sort_by_key(|path| (markdown_extension_rank(path), path.as_str()));
        candidates.extend(by_name.into_iter().cloned());
    }

    candidates
        .iter()
        .find(|candidate| lookup.doc_id_by_path.contains_key(*candidate))
        .unwrap_or(&candidates[0])
        .clone()
}

/// Where a path's extension falls in [`MARKDOWN_EXTENSIONS`], so that of two
/// notes answering to the same name the `.md` one is chosen, every time.
fn markdown_extension_rank(path: &str) -> usize {
    markdown_extension(path)
        .and_then(|extension| {
            MARKDOWN_EXTENSIONS
                .iter()
                .position(|known| extension.eq_ignore_ascii_case(known))
        })
        .unwrap_or(MARKDOWN_EXTENSIONS.len())
}

/// The rule [`DocumentLookup::paths_named`] indexes, written out per path; the
/// test below holds the index to it.
#[cfg(test)]
fn path_stem_matches(path: &str, target: &str) -> bool {
    let path_without_extension = strip_markdown_extension(path);
    let basename = path_without_extension
        .rsplit('/')
        .next()
        .unwrap_or(path_without_extension);
    path_without_extension.eq_ignore_ascii_case(target)
        || basename.eq_ignore_ascii_case(target)
        || slug_key(path_without_extension) == slug_key(target)
        || slug_key(basename) == slug_key(target)
}

fn slug_key(value: &str) -> String {
    value
        .chars()
        .filter_map(|ch| {
            if ch.is_alphanumeric() {
                Some(ch.to_ascii_lowercase())
            } else if matches!(ch, ' ' | '-' | '_' | '/') {
                Some('-')
            } else {
                None
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn normalize_path(path: PathBuf) -> String {
    let mut segments: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                segments.pop();
            }
            Component::Normal(value) => segments.push(value.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => {}
        }
    }
    segments.join("/")
}

// ---- Small pure helpers ----------------------------------------------------

fn is_heading_marker(content: &str, hash_index: usize) -> bool {
    let line_start = content[..hash_index]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    content[line_start..hash_index].trim().is_empty()
        && content[hash_index..].starts_with('#')
        && content[hash_index..]
            .chars()
            .nth(1)
            .map(|ch| ch == ' ' || ch == '#')
            .unwrap_or(false)
}

fn is_embedded_in_word(content: &str, hash_index: usize) -> bool {
    content[..hash_index]
        .chars()
        .next_back()
        .map(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-')
        .unwrap_or(false)
}

fn is_tag_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '/')
}

fn normalize_tag(tag: &str) -> String {
    tag.trim().trim_start_matches('#').to_owned()
}

/// True when the haystack (a path or title) matches the query the way
/// content does: every query *term* appears as a case-insensitive
/// substring. A whole-query substring test would miss filenames whose
/// words are non-contiguous or reordered (`chapter 02 hcf` vs
/// `Chapter 02 - Highest common factor…`); the term split is shared with
/// content scoring via `query_terms`.
fn all_terms_contained(haystack: &str, query: &str, terms: &[&str]) -> bool {
    if terms.is_empty() {
        return false;
    }
    let haystack = haystack.to_lowercase();
    if haystack.contains(&query.to_lowercase()) {
        return true;
    }
    terms
        .iter()
        .all(|term| haystack.contains(&term.to_lowercase()))
}

/// True when every query term appears in at least one of the document's
/// fields (content, title, or path) — terms may be split across fields,
/// which catches `chapter 02 hcf` where the path holds the chapter words
/// and the body holds `hcf`. The body is lowercased once and reused for
/// all terms; callers gate this behind cheaper field checks so it only
/// runs for genuinely cross-field queries.
fn all_terms_covered(document: &IndexedDocument, terms: &[&str]) -> bool {
    if terms.is_empty() {
        return false;
    }
    let title = document.title.to_lowercase();
    let path = document.path.to_lowercase();
    let content = document.content.to_lowercase();
    terms.iter().all(|term| {
        let term = term.to_lowercase();
        title.contains(&term) || path.contains(&term) || content.contains(&term)
    })
}

/// Score bump when the query names the file. Both sides are reduced to a
/// "shape" — lowercased, every run of non-alphanumerics collapsed to one
/// space — so `Chapter 02 -`, `chapter_02`, and `Chapter   02` all line up
/// with the basename `Chapter 02 - …`. Matching on the shape's *terms*
/// also means the trailing `-` and the `02`/`2026` near-misses can't fake
/// a hit: the run must be contiguous and in order.
///
/// A prefix (the query opens the basename) is the strongest "I typed this
/// file" signal and earns a boost above the content-range ceiling; a run
/// elsewhere in the name earns a smaller, content-comparable bump.
fn filename_match_boost(path: &str, terms: &[&str]) -> f32 {
    if terms.is_empty() {
        return 0.0;
    }
    let needle = shape(&terms.join(" "));
    if needle.is_empty() {
        return 0.0;
    }
    let haystack = shape(path_basename(path));
    if haystack == needle || haystack.starts_with(&format!("{needle} ")) {
        120.0
    } else if shape_contains_run(&haystack, &needle) {
        40.0
    } else {
        0.0
    }
}

/// The filename, extension stripped, for shape comparison.
fn path_basename(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    strip_markdown_extension(name)
}

/// Lowercased, with every maximal run of non-alphanumeric characters
/// collapsed to a single ASCII space and the ends trimmed.
fn shape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_gap = false;
    for ch in value.chars() {
        if ch.is_alphanumeric() {
            if in_gap && !out.is_empty() {
                out.push(' ');
            }
            in_gap = false;
            out.extend(ch.to_lowercase());
        } else {
            in_gap = true;
        }
    }
    out
}

/// True when `needle` appears in `haystack` as a whole-token run: it sits
/// at a token boundary on both ends, so `chapter 2` does not match inside
/// `chapter 20`. Both inputs are already `shape`d (single-space delimited).
fn shape_contains_run(haystack: &str, needle: &str) -> bool {
    let mut from = 0;
    while let Some(relative) = haystack[from..].find(needle) {
        let start = from + relative;
        let end = start + needle.len();
        let left_ok = start == 0 || haystack.as_bytes()[start - 1] == b' ';
        let right_ok = end == haystack.len() || haystack.as_bytes()[end] == b' ';
        if left_ok && right_ok {
            return true;
        }
        from = start + 1;
    }
    false
}

fn byte_range(start: usize, value: &str) -> SourceRange {
    SourceRange {
        start: start as i64,
        end: (start + value.len()) as i64,
    }
}

fn leading_trim_count(value: &str) -> usize {
    value.len() - value.trim_start().len()
}

fn previous_char_boundary(content: &str, mut index: usize) -> usize {
    while index > 0 && !content.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn next_char_boundary(content: &str, mut index: usize) -> usize {
    while index < content.len() && !content.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// Cheap, stable, dependency-free FNV-1a hash for the convenience
/// [`IndexedDocument::from_content`] constructor. Not cryptographic —
/// the native path uses the app's SHA-256 instead.
fn hash_content(content: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in content.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_map(paths: &[(&str, &str)]) -> DocumentLookup {
        let documents: Vec<IndexedDocument> = paths.iter().map(|(path, doc_id)| document(path, doc_id, "")).collect();
        DocumentLookup::new(&documents)
    }

    fn document(path: &str, doc_id: &str, content: &str) -> IndexedDocument {
        IndexedDocument::from_content(doc_id.to_owned(), path.to_owned(), content.to_owned())
    }

    #[test]
    fn tags_are_read_from_a_yaml_list_as_well_as_an_inline_one() {
        // Obsidian writes both forms and users mix them freely. Reading only
        // the inline form loses every tag in a list-style document, which
        // presents as "this note has no tags" rather than as a parse failure.
        let (_, inline, _) = parse_frontmatter("---\ntags: alpha, beta\n---\nbody\n");
        let names: Vec<&str> = inline.iter().map(|(tag, _, _)| tag.as_str()).collect();
        assert_eq!(names, ["alpha", "beta"], "inline");

        let listed = "---\ntags:\n  - alpha\n  - beta\n---\nbody\n";
        let (_, tags, _) = parse_frontmatter(listed);
        let names: Vec<&str> = tags.iter().map(|(tag, _, _)| tag.as_str()).collect();
        assert_eq!(names, ["alpha", "beta"], "list");
    }

    #[test]
    fn a_key_after_a_tag_list_ends_the_list() {
        // Without closing the list, every later value would be read as a tag —
        // an author's `title:` would become one.
        // The trailing list item is the point: if the list is never closed it
        // is read as a tag, so an author's bulleted `summary` becomes tags.
        let doc = "---\ntags:\n  - alpha\ntitle: My Note\nsummary:\n  - not a tag\n---\nbody\n";
        let (fields, tags, _) = parse_frontmatter(doc);
        let names: Vec<&str> = tags.iter().map(|(tag, _, _)| tag.as_str()).collect();
        assert_eq!(names, ["alpha"], "only the tags list contributes tags");
        assert!(
            fields.iter().any(|(k, v, _)| k == "title" && v == "My Note"),
            "the following key is still a field: {fields:?}",
        );
    }

    #[test]
    fn frontmatter_that_never_closes_indexes_nothing() {
        // A stray `---` at the top of a note would otherwise swallow the whole
        // document as metadata, and its prose would vanish from search.
        let (fields, tags, end) = parse_frontmatter("---\ntitle: never closed\nbody text\n");
        assert!(fields.is_empty() && tags.is_empty());
        assert_eq!(end, 0, "no content is consumed");

        // And a document that merely starts with a rule is not frontmatter.
        let (fields, _, _) = parse_frontmatter("not frontmatter\n---\ntitle: x\n---\n");
        assert!(fields.is_empty());
    }

    #[test]
    fn only_links_that_could_be_notes_become_graph_edges() {
        // The graph is between documents in the workspace. Indexing anything
        // else fills it with edges to targets that can never resolve.
        assert!(should_index_markdown_target("Some Note.md"));
        assert!(should_index_markdown_target("folder/note"), "extensionless is a note");
        assert!(should_index_markdown_target("note.md#heading"), "a fragment is still a note");

        assert!(!should_index_markdown_target(""), "empty");
        assert!(!should_index_markdown_target("#heading"), "same-document anchor");
        // A dotted host is rejected by the extension rule below regardless, so
        // it cannot show that the scheme check works. A dotless one can.
        assert!(!should_index_markdown_target("https://localhost"), "external, no dot");
        assert!(!should_index_markdown_target("https://example.com"), "external");
        assert!(!should_index_markdown_target("mailto:someone"), "mail, no dot");
        assert!(!should_index_markdown_target("image.png"), "not a document");
    }

    #[test]
    fn a_search_with_no_terms_boosts_nothing() {
        // The boost multiplies a score. Returning anything but zero for an
        // empty query would rank files by name alone.
        // Both guards answer this; the first is an early-out that skips the
        // join and the shaping, not a separate correctness rule.
        assert_eq!(filename_match_boost("notes/alpha.md", &[]), 0.0);
        assert_eq!(filename_match_boost("notes/alpha.md", &[""]), 0.0);
        assert_eq!(filename_match_boost("notes/alpha.md", &["  ", "!!"]), 0.0);
        assert!(
            filename_match_boost("notes/alpha.md", &["alpha"]) > 0.0,
            "a real term still boosts its own file",
        );
    }

    #[test]
    fn search_hits_return_utf8_byte_ranges() {
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![document(
                "notes/cafe.md",
                "doc-1",
                "# Café\n\nRésumé notes for Café Bob.",
            )],
            3,
            0,
        );

        let hits = search_snapshot(&snapshot, "Résumé", 10);

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].ranges, vec![SourceRange { start: 9, end: 17 }]);
        assert!(hits[0].snippet.contains("Résumé notes"));
    }

    #[test]
    fn wikilinks_resolve_to_existing_documents_and_create_graph_edges() {
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![
                document(
                    "notes/source.md",
                    "doc-source",
                    "See [[Target note|target]] next.",
                ),
                document("research/target-note.md", "doc-target", "# Target note"),
            ],
            2,
            0,
        );

        assert_eq!(snapshot.backlinks.len(), 1);
        assert_eq!(
            snapshot.backlinks[0].target_doc_id.as_deref(),
            Some("doc-target")
        );
        assert_eq!(snapshot.backlinks[0].target_path, "research/target-note.md");
        assert_eq!(snapshot.graph_edges[0].kind, LinkKind::Wikilink);
    }

    #[test]
    fn markdown_links_resolve_relative_paths() {
        let paths = doc_map(&[
            ("notes/source.md", "doc-source"),
            ("research/target.md", "doc-target"),
        ]);
        let links = parse_markdown_links(
            "notes/source.md",
            "Read [target](../research/target.md).",
            &paths,
        );

        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target_path, "research/target.md");
        assert_eq!(links[0].range, SourceRange { start: 5, end: 36 });
    }

    #[test]
    fn tags_and_frontmatter_are_indexed_with_source_ranges() {
        let content = "---\ntags: [alpha, beta]\nowner: Bob\n---\n# Note\n\nBody #gamma and a heading below.\n## Not a tag\n";
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![document("note.md", "doc-1", content)],
            1,
            0,
        );

        assert_eq!(
            snapshot
                .tags
                .iter()
                .map(|tag| (&tag.tag, tag.kind))
                .collect::<Vec<_>>(),
            vec![
                (&"alpha".to_owned(), TagKind::Frontmatter),
                (&"beta".to_owned(), TagKind::Frontmatter),
                (&"gamma".to_owned(), TagKind::Inline),
            ],
        );
        assert_eq!(snapshot.frontmatter.len(), 2);
        assert_eq!(snapshot.frontmatter[0].key, "owner");
        assert_eq!(
            snapshot.frontmatter[0].source_range,
            SourceRange { start: 24, end: 34 }
        );
    }

    #[test]
    fn filename_search_is_case_insensitive_and_per_term() {
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![
                document(
                    "textbook/Chapter 02 - Highest common factor and lowest common multiple.md",
                    "doc-2",
                    "# Highest common factor\n\nThe HCF (and the LCM) of two numbers.",
                ),
                document(
                    "textbook/Chapter 03 - Binary numbers.md",
                    "doc-3",
                    "# Binary numbers\n\nBase two arithmetic and place value.",
                ),
            ],
            2,
            0,
        );

        let finds_chapter_two = |query: &str| {
            search_snapshot(&snapshot, query, 10)
                .iter()
                .any(|hit| hit.doc_id == "doc-2")
        };

        // Differently-cased, reordered, and non-contiguous terms all
        // resolve to the file via its path even though "hcf"/"02" never
        // appear together in the body.
        assert!(finds_chapter_two("chapter 02"));
        assert!(finds_chapter_two("CHAPTER 02"));
        assert!(finds_chapter_two("02 chapter"));
        assert!(finds_chapter_two("lowest common multiple"));
        assert!(finds_chapter_two("chapter highest factor"));

        // Cross-field: "chapter 02" lives only in the path, "hcf" only in
        // the body — neither field alone holds every term.
        let hits = search_snapshot(&snapshot, "chapter 02 hcf", 10);
        let hit = hits
            .iter()
            .find(|hit| hit.doc_id == "doc-2")
            .expect("cross-field query should match the chapter");
        assert!(
            !hit.ranges.is_empty(),
            "the body term should still produce a content range for the snippet",
        );
    }

    #[test]
    fn content_relevance_outranks_a_bare_filename_match() {
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![
                document(
                    "guides/binary.md",
                    "doc-body",
                    "Binary is base two. Binary digits are bits; binary math underpins computers.",
                ),
                document("topics/Chapter 99 - binary trivia.md", "doc-name", "Misc."),
            ],
            2,
            0,
        );

        let hits = search_snapshot(&snapshot, "binary", 10);
        assert_eq!(
            hits.first().map(|hit| hit.doc_id.as_str()),
            Some("doc-body"),
            "a document with repeated content hits should outrank a filename-only match",
        );
        assert!(hits.iter().any(|hit| hit.doc_id == "doc-name"));
    }

    #[test]
    fn filename_prefix_outranks_incidental_chapter_mentions() {
        // The reported bug: the memos say "Chapter 2" in prose and live
        // under a `…-2026` path (so `02` matches inside the year), while
        // the textbook file's heading reads "Chapter 2:" (not "02"). A
        // `Chapter 02 -` query must still lead with the file whose *name*
        // it spells, not the prose hits.
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![
                document(
                    "textbook/Chapter 02 - Highest common factor and lowest common multiple.md",
                    "doc-target",
                    "# Chapter 2: Highest common factor\n\nThe HCF and LCM of two numbers.",
                ),
                document(
                    "archive/version-april-2026/chapter2_update_memo.md",
                    "doc-memo",
                    "# Chapter 2 Update Memo\n\nChapter 2 should add an adaptive-learning strand. \
                     Chapter 2 already covers ITS, knowledge tracing, and personalisation.",
                ),
                document(
                    "archive/version-april-2026/chapter6_revised_evaluation_scaffold.md",
                    "doc-scaffold",
                    "# Chapter 6\n\nEvaluation scaffold for chapter 2 alignment, revised 2026.",
                ),
            ],
            3,
            0,
        );

        let top_doc = |query: &str| {
            search_snapshot(&snapshot, query, 10)
                .first()
                .map(|hit| hit.doc_id.clone())
        };

        // The trailing `-` is dropped, not turned into a junk term that
        // every hyphen-rich memo "matches"; the named file still leads.
        assert_eq!(top_doc("Chapter 02 -").as_deref(), Some("doc-target"));
        assert_eq!(top_doc("Chapter 02").as_deref(), Some("doc-target"));
        assert_eq!(top_doc("chapter 02 highest").as_deref(), Some("doc-target"));

        // `02` inside the memo's `…-2026` path must not, on its own, pull a
        // memo above the file the query names.
        let hits = search_snapshot(&snapshot, "Chapter 02", 10);
        let target_rank = hits.iter().position(|h| h.doc_id == "doc-target");
        let memo_rank = hits.iter().position(|h| h.doc_id == "doc-memo");
        assert_eq!(target_rank, Some(0));
        assert!(
            memo_rank.is_none_or(|memo| memo > 0),
            "the year-`2026` `02` substring must not outrank the named file",
        );
    }

    #[test]
    fn punctuation_only_query_terms_are_dropped() {
        assert_eq!(query_terms("Chapter 02 -"), vec!["Chapter", "02"]);
        assert_eq!(query_terms("read-me num_ctx"), vec!["read-me", "num_ctx"]);
        assert!(query_terms("- _ /").is_empty());
    }

    #[test]
    fn filename_run_match_respects_token_boundaries() {
        // `02` is a token in the shaped name, not a substring of `2026`;
        // the run boost only fires when the query spans whole name tokens.
        let stem = "chapter 02 - highest";
        assert!(shape_contains_run(&shape(stem), &shape("chapter 02")));
        assert!(!shape_contains_run(&shape("version april 2026"), &shape("02")));
        assert!(!shape_contains_run(&shape("chapter 20 review"), &shape("chapter 2")));
    }

    #[test]
    fn whitespace_only_query_matches_nothing() {
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![document("note.md", "doc-1", "# Note\n\nBody text.")],
            1,
            0,
        );
        assert!(search_snapshot(&snapshot, "...", 10).is_empty());
    }

    #[test]
    fn unresolved_links_keep_target_path_for_future_backlinks() {
        let paths = doc_map(&[("notes/source.md", "doc-source")]);
        let links = parse_wikilinks("notes/source.md", "See [[Missing Note]].", &paths);

        assert_eq!(links[0].target_path, "Missing Note.md");
    }

    #[test]
    fn a_link_to_any_markdown_spelling_is_a_note_link() {
        assert!(should_index_markdown_target("Some Note.markdown"));
        assert!(should_index_markdown_target("folder/note.MKD#part"));
        assert!(!should_index_markdown_target("notes.txt"), "a text file is not a note");
    }

    #[test]
    fn a_wikilink_finds_a_note_saved_under_another_markdown_extension() {
        let snapshot = build_snapshot(
            "workspace-1".to_owned(),
            vec![
                document("notes/source.md", "doc-source", "See [[plan]]."),
                document("research/plan.markdown", "doc-plan", "# Plan"),
            ],
            2,
            0,
        );

        assert_eq!(snapshot.backlinks[0].target_path, "research/plan.markdown");
        assert_eq!(snapshot.backlinks[0].target_doc_id.as_deref(), Some("doc-plan"));
    }

    #[test]
    fn a_relative_link_without_an_extension_finds_any_markdown_spelling() {
        let paths = doc_map(&[
            ("notes/source.md", "doc-source"),
            ("research/target.mkd", "doc-target"),
        ]);
        let links = parse_markdown_links("notes/source.md", "Read [target](../research/target).", &paths);

        assert_eq!(links[0].target_path, "research/target.mkd");
    }

    #[test]
    fn a_link_that_names_its_extension_is_taken_at_its_word() {
        let paths = doc_map(&[
            ("notes/source.md", "doc-source"),
            ("notes/plan.md", "doc-md"),
            ("notes/plan.mdown", "doc-mdown"),
        ]);
        let links = parse_markdown_links("notes/source.md", "[a](plan.mdown) [b](plan)", &paths);

        assert_eq!(links[0].target_path, "notes/plan.mdown");
        assert_eq!(links[1].target_path, "notes/plan.md", ".md wins when the link does not say");
    }

    #[test]
    fn a_wikilink_that_names_its_extension_finds_the_note_in_any_folder() {
        let paths = doc_map(&[("notes/source.md", "doc-source"), ("research/plan.md", "doc-plan")]);
        let links = parse_wikilinks("notes/source.md", "See [[plan.md]].", &paths);

        assert_eq!(links[0].target_path, "research/plan.md");
    }

    #[test]
    fn a_parent_relative_link_without_an_extension_is_still_a_note_link() {
        assert!(should_index_markdown_target("../research/target"));
        assert!(!should_index_markdown_target("../assets/diagram.png"));
    }

    #[test]
    fn a_file_name_search_ignores_every_markdown_extension() {
        assert_eq!(filename_match_boost("notes/alpha.md", &["md"]), 0.0);
        assert_eq!(filename_match_boost("notes/alpha.mdown", &["mdown"]), 0.0);
    }

    #[test]
    fn the_name_index_finds_exactly_the_paths_the_per_path_rule_matches() {
        let paths = [
            "Plan.md", "notes/Plan.md", "notes/plan.mkd", "My Note.md", "my-note.md", "a/b/My_Note.md", "Ünï.md",
            "2026 Q1/Review.md", "!!!.md", "x/!!!.md", "plan b.md", "plan-b/index.md",
        ];
        let documents: Vec<IndexedDocument> = paths.iter().map(|path| document(path, path, "")).collect();
        let lookup = DocumentLookup::new(&documents);
        for name in ["plan", "Plan", "my note", "MY-NOTE", "my_note", "a/b/my note", "ünï", "2026 q1/review", "???", "plan b", "plan-b/index", "nope"] {
            let mut indexed: Vec<&str> = lookup.paths_named(name).iter().map(String::as_str).collect();
            let mut expected: Vec<&str> = paths.iter().copied().filter(|path| path_stem_matches(path, name)).collect();
            indexed.sort_unstable();
            expected.sort_unstable();
            assert_eq!(indexed, expected, "{name}");
        }
    }

    /// Resolving a bare `[[name]]` link must not scan every path: at this size
    /// that scan took half a minute in a debug build, the index under a second.
    #[test]
    fn a_large_workspace_of_linked_notes_indexes_quickly() {
        let documents: Vec<IndexedDocument> = (0..3000)
            .map(|n| document(&format!("folder{}/note{n}.md", n % 30), &format!("id{n}"), &format!("# Note {n}\n\nSee [[note{}]].", (n + 1) % 3000)))
            .collect();
        let started = std::time::Instant::now();
        let snapshot = build_snapshot("w".to_owned(), documents, 0, 0);
        assert_eq!(snapshot.graph_edges.len(), 3000);
        assert!(snapshot.graph_edges.iter().all(|edge| edge.to_doc_id.is_some()), "every link resolves");
        assert!(started.elapsed() < std::time::Duration::from_secs(8), "{:?}", started.elapsed());
    }
}
