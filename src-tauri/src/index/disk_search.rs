//! Search over the notes on disk for a process that holds no snapshot: the
//! command line and the agents' search tool. The same matching and ranking as
//! the app's [`workspace_index::search_snapshot`], over a cache that only
//! rereads what changed, so a search does not cost more as notes accumulate
//! text it has no need to look at.

use super::{file_error_message, grams, note_cache};
use crate::db::MetadataStore;
use crate::files::scan_markdown_files;
use crate::workspace::WorkspaceRegistry;
use rusqlite::{Connection, ErrorCode, TransactionBehavior};
use std::collections::HashMap;
use std::path::Path;
use workspace_index::{rank_order, IndexedDocument, SearchHit, SearchQuery};

pub(crate) struct Request<'a> {
    pub root: &'a Path,
    /// The cache's file; need not exist.
    pub cache: &'a Path,
    pub query: &'a str,
    /// Workspace-relative folder to search under; empty for all of it.
    pub folder: &'a str,
    pub limit: usize,
    /// Document ids by path; a note without one goes by its path.
    pub doc_ids: &'a HashMap<String, String>,
}

// The counts are what tests hold the cache to; the app has no use for them.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Outcome {
    pub hits: Vec<SearchHit>,
    /// Files read to bring the cache up to date.
    pub notes_read: usize,
    /// Notes whose text was looked through for the query.
    pub notes_scored: usize,
}

/// The best `limit` hits for `query` among `workspace_id`'s notes under
/// `folder`. Writes only the search cache.
pub(crate) fn search_workspace(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    query: &str,
    folder: &str,
    limit: usize,
) -> Result<Vec<SearchHit>, String> {
    let root = registry.workspace_root(workspace_id)?;
    let cache = metadata.search_cache_path(workspace_id)?;
    let doc_ids = metadata.document_ids_by_path(workspace_id).unwrap_or_default();
    let request = Request { root: &root, cache: &cache, query, folder, limit, doc_ids: &doc_ids };
    Ok(search_notes(&request)?.hits)
}

pub(crate) fn search_notes(request: &Request) -> Result<Outcome, String> {
    let Some(query) = SearchQuery::parse(request.query).filter(|_| request.limit > 0) else {
        return Ok(Outcome { hits: Vec::new(), notes_read: 0, notes_scored: 0 });
    };
    // The inner result is the folder's: the outer one is the cache's, and a
    // failing cache is worked around.
    let search_in = |mut connection: Connection| -> rusqlite::Result<Result<Outcome, String>> {
        let known = note_cache::stamps(&connection)?;
        let entries = match scan_markdown_files(request.root) {
            Ok(entries) => entries,
            Err(error) => return Ok(Err(file_error_message(error))),
        };
        let notes_read = note_cache::refresh(&mut connection, known, request.root, &entries)?;
        let (hits, notes_scored) = ranked(&mut connection, request, &query)?;
        Ok(Ok(Outcome { hits, notes_read, notes_scored }))
    };
    let attempt = || note_cache::open(request.cache).and_then(search_in);
    let mut outcome = attempt();
    if outcome.as_ref().is_err_and(is_damaged) {
        discard(request.cache);
        outcome = attempt();
    }
    // A full disk or a folder that cannot be written costs speed, not results.
    outcome
        .or_else(|error| {
            eprintln!("search cache unavailable, searching without it: {error}");
            note_cache::open_in_memory().and_then(search_in)
        })
        .map_err(|error| format!("could not search: {error}"))?
}

fn is_damaged(error: &rusqlite::Error) -> bool {
    matches!(error.sqlite_error_code(), Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt))
}

fn discard(cache: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut file = cache.as_os_str().to_owned();
        file.push(suffix);
        if let Err(error) = std::fs::remove_file(&file) {
            if error.kind() != std::io::ErrorKind::NotFound {
                eprintln!("search cache: could not remove {}: {error}", Path::new(&file).display());
            }
        }
    }
}

/// A note that may match, and the most it could score.
struct Candidate {
    id: i64,
    path: String,
    title: String,
    ceiling: f32,
}

/// The hits, best first, and how many notes' text was read to find them.
/// Candidates are scored from the highest ceiling down, until none left could
/// displace the last hit kept.
fn ranked(
    connection: &mut Connection,
    request: &Request,
    query: &SearchQuery,
) -> rusqlite::Result<(Vec<SearchHit>, usize)> {
    // One view of the cache throughout, whatever another search writes.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Deferred)?;
    let candidates = candidates(&transaction, request.folder, query)?;
    let mut content = transaction.prepare("select content from notes where id = ?1")?;
    let mut hits: Vec<SearchHit> = Vec::new();
    let mut scored = 0;
    for candidate in candidates {
        let full = hits.len() == request.limit;
        if full && hits.last().is_some_and(|last| cannot_displace(&candidate, last)) {
            break;
        }
        let text: String = content.query_row([candidate.id], |row| row.get(0))?;
        scored += 1;
        let doc_id = request.doc_ids.get(&candidate.path).unwrap_or(&candidate.path).clone();
        let document = IndexedDocument::new(doc_id, candidate.path, candidate.title, String::new(), text);
        if let Some(hit) = query.hit(&document) {
            let at = hits.partition_point(|kept| rank_order((kept.score, &kept.path), (hit.score, &hit.path)).is_lt());
            hits.insert(at, hit);
            hits.truncate(request.limit);
        }
    }
    Ok((hits, scored))
}

fn cannot_displace(candidate: &Candidate, last: &SearchHit) -> bool {
    rank_order((last.score, &last.path), (candidate.ceiling, &candidate.path)).is_lt()
}

/// The notes under `folder` holding every gram of the query, in the order they
/// are worth scoring: highest ceiling first, then path, as hits are ranked.
fn candidates(connection: &Connection, folder: &str, query: &SearchQuery) -> rusqlite::Result<Vec<Candidate>> {
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let mut statement = connection.prepare(
        "select notes.id, notes.path, notes.title from grams
         join notes on notes.id = grams.rowid
         where grams match ?1",
    )?;
    let rows = statement.query_map([grams::match_expression(&query.lowercase_terms())], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
    })?;
    let mut candidates = Vec::new();
    for row in rows {
        let (id, path, title) = row?;
        if path.starts_with(&prefix) {
            let ceiling = query.score_ceiling(&title, &path);
            candidates.push(Candidate { id, path, title, ceiling });
        }
    }
    candidates.sort_by(|a, b| rank_order((a.ceiling, &a.path), (b.ceiling, &b.path)));
    Ok(candidates)
}

#[cfg(test)]
#[path = "disk_search_tests.rs"]
mod tests;
