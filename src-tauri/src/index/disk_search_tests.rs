//! The cached search against a search of every note read afresh, and the
//! counts that keep it from reading or scoring more than it must.

use super::*;
use crate::db;
use crate::files::other_encodings::{read_text, FileText};
use std::fs;
use std::path::Path;
use workspace_index::{search_snapshot, title_from_markdown, IndexedDocument};

struct Notes {
    workspace: tempfile::TempDir,
    cache: tempfile::TempDir,
}

impl Notes {
    fn new() -> Self {
        Self { workspace: tempfile::tempdir().unwrap(), cache: tempfile::tempdir().unwrap() }
    }

    fn write(&self, relative: &str, text: impl AsRef<[u8]>) {
        let path = self.workspace.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn remove(&self, relative: &str) {
        fs::remove_file(self.workspace.path().join(relative)).unwrap();
    }

    fn cache_path(&self) -> std::path::PathBuf {
        self.cache.path().join("search.db")
    }

    fn outcome(&self, query: &str, folder: &str, limit: usize) -> Outcome {
        let doc_ids = HashMap::new();
        let cache = self.cache_path();
        let request = Request { root: self.workspace.path(), cache: &cache, query, folder, limit, doc_ids: &doc_ids };
        search_notes(&request).unwrap()
    }

    fn found(&self, query: &str) -> Vec<String> {
        self.outcome(query, "", 50).hits.into_iter().map(|hit| hit.path).collect()
    }

    /// What reading every note and searching them all finds.
    fn reference(&self, query: &str, folder: &str, limit: usize) -> Vec<SearchHit> {
        let mut documents = Vec::new();
        for entry in scan_markdown_files(self.workspace.path()).unwrap() {
            let absolute = self.workspace.path().join(&entry.relative_path);
            if entry.size_bytes > crate::files::LARGEST_WHOLE_FILE {
                continue;
            }
            let Ok(FileText { text: content, .. }) = read_text(&absolute) else { continue };
            let path = entry.relative_path;
            let title = title_from_markdown(&content).or_else(|| db::title_from_path(&path)).unwrap_or_else(|| path.clone());
            documents.push(IndexedDocument::new(path.clone(), path, title, String::new(), content));
        }
        let snapshot = workspace_index::build_snapshot("w".into(), documents, 0, 0);
        let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
        let mut hits = search_snapshot(&snapshot, query, usize::MAX);
        hits.retain(|hit| hit.path.starts_with(&prefix));
        hits.truncate(limit);
        hits
    }
}

/// Notes chosen to reach every way a query can match: across fields, short
/// terms, accents and capitals, punctuation, a NUL, names and many ties.
fn mixed_notes() -> Notes {
    let notes = Notes::new();
    notes.write("garden.md", "# Gardening\n\nTomatoes need sun. TOMATOES again.\n");
    notes.write("textbook/Chapter 02 - Highest common factor.md", "# Chapter 2\n\nThe HCF and LCM.\n");
    notes.write("textbook/Chapter 03 - Binary.md", "Base two, see chapter 02 first.\n");
    notes.write("café/Résumé.md", "# Résumé\n\nCafé ÉCOLE İstanbul ΟΔΟΣ straße\n");
    notes.write("code/num_ctx.md", "set num_ctx and read-me 100% of C++ \"quoted\" a.b\n");
    notes.write("nul.md", "before\0after zebra\n");
    notes.write("empty.md", "");
    notes.write("binary.md", [0xff, 0xfe, b'z', b'e', b'b', b'r', b'a']);
    notes.write("plan.markdown", "qz plan\n");
    notes.write("no-title/untitled thing.md", "plain words only\n");
    for n in 0..30 {
        notes.write(&format!("many/note{n:02}.md"), "common ".repeat(n % 9));
    }
    notes
}

const QUERIES: &[&str] = &[
    "tomatoes", "Tomatoes need", "need sun", "sun tomatoes", "chapter 02", "Chapter 02 -", "chapter 02 hcf", "02",
    "2", "a", "of", "qz", "hcf lcm", "résumé", "RÉSUMÉ", "école", "İstanbul", "οδος", "ΟΔΟΣ", "straße", "num_ctx",
    "read-me", "100%", "C++", "\"quoted\"", "a.b", "zebra", "before after", "common", "untitled thing", "md",
    "note0", "many common", "!!!", "  ", "", "nothingmatchesthis", "textbook binary",
];

#[test]
fn every_query_finds_what_a_search_of_every_note_finds() {
    let notes = mixed_notes();
    for query in QUERIES {
        for (folder, limit) in [("", 100), ("", 3), ("many", 5), ("textbook", 100), ("", 0)] {
            let got = notes.outcome(query, folder, limit).hits;
            assert_eq!(got, notes.reference(query, folder, limit), "{query:?} in {folder:?}, {limit}");
        }
    }
}

#[test]
fn a_note_in_an_older_encoding_is_found_by_its_own_letters() {
    let notes = Notes::new();
    notes.write("latin.md", b"# Menu\n\nLe caf\xe9 pr\xe9f\xe9r\xe9");
    notes.write("utf16.md", "déjà vu".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
    notes.write("image.md", b"\xff\0\0");
    assert_eq!(notes.found("café préféré"), ["latin.md"]);
    assert_eq!(notes.found("déjà"), ["utf16.md"]);
    assert_eq!(notes.outcome("café", "", 20).notes_read, 0, "a file that is not text is not read again");
}

#[test]
fn a_cache_from_before_older_encodings_were_read_is_rebuilt() {
    let notes = Notes::new();
    notes.write("latin.md", b"Le caf\xe9 pr\xe9f\xe9r\xe9");
    assert_eq!(notes.found("café"), ["latin.md"]);
    let cache = Connection::open(notes.cache_path()).unwrap();
    cache.execute_batch("update notes set content = null; delete from grams; pragma user_version = 1;").unwrap();
    drop(cache);
    assert_eq!(notes.found("café"), ["latin.md"]);
}

#[test]
fn unchanged_notes_are_not_read_again() {
    let notes = mixed_notes();
    let first = notes.outcome("tomatoes", "", 20);
    assert!(first.notes_read > 30, "{}", first.notes_read);
    assert_eq!(notes.outcome("tomatoes", "", 20).notes_read, 0);
    assert_eq!(notes.outcome("another query", "", 20).notes_read, 0);
}

#[test]
fn only_changed_and_new_notes_are_read() {
    let notes = mixed_notes();
    notes.outcome("x", "", 1);
    notes.write("garden.md", "# Gardening\n\nNow about marrows.\n");
    notes.write("fresh.md", "marrows too");
    assert_eq!(notes.outcome("marrows", "", 20).notes_read, 2);
    assert_eq!(notes.found("marrows"), ["fresh.md", "garden.md"]);
    assert!(notes.found("tomatoes").is_empty());
}

#[test]
fn a_deleted_or_renamed_note_leaves_the_results() {
    let notes = mixed_notes();
    assert_eq!(notes.found("tomatoes"), ["garden.md"]);
    fs::rename(notes.workspace.path().join("garden.md"), notes.workspace.path().join("veg.md")).unwrap();
    assert_eq!(notes.found("tomatoes"), ["veg.md"]);
    notes.remove("veg.md");
    assert!(notes.found("tomatoes").is_empty());
}

#[test]
fn an_edit_that_keeps_size_and_modified_time_is_still_seen() {
    let notes = Notes::new();
    notes.write("a.md", "alpha");
    let path = notes.workspace.path().join("a.md");
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    assert_eq!(notes.found("alpha"), ["a.md"]);
    notes.write("a.md", "omega");
    fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
    assert_eq!(notes.found("omega"), ["a.md"]);
}

#[test]
fn a_note_grown_past_what_is_read_whole_is_dropped() {
    let notes = Notes::new();
    notes.write("a.md", "alpha");
    assert_eq!(notes.found("alpha"), ["a.md"]);
    notes.write("a.md", "alpha ".repeat(400_000));
    assert!(notes.found("alpha").is_empty());
}

#[test]
fn a_rare_word_scores_only_the_notes_holding_it() {
    let notes = mixed_notes();
    assert_eq!(notes.outcome("tomatoes", "", 20).notes_scored, 1);
    assert_eq!(notes.outcome("nothingmatchesthis", "", 20).notes_scored, 0);
}

#[test]
fn a_common_word_stops_once_no_other_note_can_rank_higher() {
    let notes = Notes::new();
    for n in 0..100 {
        notes.write(&format!("note{n:03}.md"), "plan ".repeat(8));
    }
    let outcome = notes.outcome("plan", "", 5);
    assert_eq!(outcome.notes_scored, 5);
    assert_eq!(outcome.hits, notes.reference("plan", "", 5));
}

#[test]
fn a_damaged_cache_is_rebuilt() {
    let notes = mixed_notes();
    fs::write(notes.cache_path(), "this is not a database, not even close to one".repeat(200)).unwrap();
    assert_eq!(notes.found("tomatoes"), ["garden.md"]);
    assert_eq!(notes.outcome("tomatoes", "", 20).notes_read, 0, "the new cache is kept");
}

#[test]
fn a_cache_that_cannot_be_written_still_searches() {
    let notes = mixed_notes();
    let doc_ids = HashMap::new();
    let cache = Path::new("/dev/null/search.db");
    let request =
        Request { root: notes.workspace.path(), cache, query: "tomatoes", folder: "", limit: 20, doc_ids: &doc_ids };
    assert_eq!(search_notes(&request).unwrap().hits.len(), 1);
}

#[test]
fn searches_running_at_once_all_find_the_note() {
    let notes = mixed_notes();
    std::thread::scope(|scope| {
        let searches: Vec<_> = (0..4).map(|_| scope.spawn(|| notes.found("tomatoes"))).collect();
        for search in searches {
            assert_eq!(search.join().unwrap(), ["garden.md"]);
        }
    });
}
