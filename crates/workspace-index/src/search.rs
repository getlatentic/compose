//! Matching and ranking: which documents a query finds, and in what order.
//!
//! [`SearchQuery`] judges one document at a time, so a caller holding the whole
//! workspace ([`search_snapshot`]) and one reading candidates out of an index
//! rank them identically.

use std::cmp::Ordering;

use crate::{strip_markdown_extension, IndexedDocument, SearchHit, SourceRange, WorkspaceIndexSnapshot};

/// Most content ranges a hit carries, and so the most its content can score.
const MAX_RANGES: usize = 6;
const RANGE_SCORE: f32 = 10.0;

/// A query with something to look for.
pub struct SearchQuery<'q> {
    text: &'q str,
    terms: Vec<&'q str>,
}

impl<'q> SearchQuery<'q> {
    /// `None` for a query that can find nothing: blank, or punctuation only.
    pub fn parse(query: &'q str) -> Option<Self> {
        let text = query.trim();
        let terms = query_terms(text);
        (!terms.is_empty()).then_some(Self { text, terms })
    }

    /// The terms, lowercased. A document matches exactly when each of them is
    /// somewhere in its lowercased content, title or path.
    pub fn lowercase_terms(&self) -> Vec<String> {
        self.terms.iter().map(|term| term.to_lowercase()).collect()
    }

    /// The most a document with this title and path could score, whatever its
    /// content.
    pub fn score_ceiling(&self, title: &str, path: &str) -> f32 {
        MAX_RANGES as f32 * RANGE_SCORE + self.name_score(title, path)
    }

    /// The hit for `document`, or `None` when it does not match.
    pub fn hit(&self, document: &IndexedDocument) -> Option<SearchHit> {
        let (query, terms) = (self.text, self.terms.as_slice());
        let ranges = query_ranges(&document.content, query, terms);
        // A doc matches when every query term lands in *some* field
        // (content, title, or path) — this catches a query mixing a
        // filename word with a body concept (`chapter 02 hcf`), where no
        // single field holds every term. The cheap field signals and a
        // single-term content hit decide most queries before the
        // cross-field scan lowercases the whole body.
        let matched = all_terms_contained(&document.title, query, terms)
            || all_terms_contained(&document.path, query, terms)
            || (terms.len() == 1 && !ranges.is_empty())
            || all_terms_covered(document, terms);
        if !matched {
            return None;
        }
        // Content ranges stay the dominant signal.
        let score = ranges.len() as f32 * RANGE_SCORE + self.name_score(&document.title, &document.path);
        Some(SearchHit {
            doc_id: document.doc_id.clone(),
            path: document.path.clone(),
            snippet: snippet_for(&document.content, ranges.first()),
            ranges,
            score,
            title: document.title.clone(),
        })
    }

    /// What the title and path add to a score.
    fn name_score(&self, title: &str, path: &str) -> f32 {
        let mut score = 0.0;
        if all_terms_contained(title, self.text, &self.terms) {
            score += 8.0;
        }
        // A per-term filename match scores high enough that a filename query
        // surfaces the file even when none of those words appear in the body.
        if all_terms_contained(path, self.text, &self.terms) {
            score += 4.0;
        }
        // Typing a filename is a high-precision signal: when the query
        // reads as a contiguous, in-order run at the *start* of the
        // basename it must outrank docs that merely accumulate incidental
        // substring hits (a memo whose body says "Chapter 2", or `02`
        // landing inside a `2026` path). The boost clears the realistic
        // content-range ceiling so the named file leads; a mid-name run
        // earns a smaller, content-comparable bump.
        score + filename_match_boost(path, &self.terms)
    }
}

/// The order of two hits, each as `(score, path)`: best score first, then path.
pub fn rank_order(a: (f32, &str), b: (f32, &str)) -> Ordering {
    b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal).then_with(|| a.1.cmp(b.1))
}

/// Search a snapshot for `query`, returning up to `limit` ranked hits.
pub fn search_snapshot(
    snapshot: &WorkspaceIndexSnapshot,
    query: &str,
    limit: usize,
) -> Vec<SearchHit> {
    let Some(query) = SearchQuery::parse(query) else {
        return Vec::new();
    };
    let mut hits: Vec<SearchHit> = snapshot.documents.iter().filter_map(|document| query.hit(document)).collect();
    hits.sort_by(|a, b| rank_order((a.score, &a.path), (b.score, &b.path)));
    hits.truncate(limit);
    hits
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
    let mut ranges = exact_ranges(content, query, MAX_RANGES);
    if ranges.is_empty() {
        for term in terms {
            for range in term_ranges(content, term, 3) {
                if ranges.len() >= MAX_RANGES {
                    break;
                }
                if !ranges.iter().any(|existing| existing == &range) {
                    ranges.push(range);
                }
            }
        }
    }
    if ranges.is_empty() && query.is_ascii() {
        ranges = ascii_case_insensitive_ranges(content, query, MAX_RANGES);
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_file_name_search_ignores_every_markdown_extension() {
        assert_eq!(filename_match_boost("notes/alpha.md", &["md"]), 0.0);
        assert_eq!(filename_match_boost("notes/alpha.mdown", &["mdown"]), 0.0);
    }
}
