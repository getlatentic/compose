//! `compose search` and `compose index`: the workspace index the app searches,
//! built from the notes on disk.
//!
//! The index is built in memory by one pass over the notes, as the app does on
//! launch; nothing is kept between commands, so each call reads every note.
//! `search` only reads: it writes nothing to the app's metadata store.

use std::path::PathBuf;

use super::profile::{Located, Profile};
use crate::index::{build_workspace_snapshot, mirror_snapshot, read_only_snapshot, SearchHit, WorkspaceIndexSnapshot};
use workspace_index::search_snapshot;

#[derive(Debug, clap::Args)]
pub struct SearchArgs {
    /// A workspace folder, or a folder inside one to search only there.
    pub folder: PathBuf,
    pub query: String,
    /// Most hits to print.
    #[arg(short, long, default_value_t = 20)]
    pub limit: usize,
    /// Print one JSON array instead of one line per hit.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, clap::Args)]
pub struct IndexArgs {
    /// A folder in the workspace to index.
    pub folder: PathBuf,
}

pub fn search(profile: &Profile, args: &SearchArgs) -> Result<String, String> {
    let located = profile.locate(&args.folder)?;
    let snapshot = read_only_snapshot(&profile.registry, &profile.metadata, located.workspace_id.clone())?;
    let hits = hits_under(&snapshot, &args.query, &located.relative, args.limit);
    if args.json {
        return serde_json::to_string_pretty(&hits).map_err(|error| error.to_string());
    }
    Ok(hits.iter().map(hit_line).collect::<Vec<_>>().join("\n"))
}

/// Rebuild the index, write its links, tags and front matter to the app's
/// metadata store, and report the counts.
pub fn index(profile: &Profile, args: &IndexArgs) -> Result<String, String> {
    let located = profile.locate(&args.folder)?;
    let snapshot = snapshot_of(profile, &located)?;
    mirror_snapshot(&profile.metadata, &snapshot);
    Ok(format!(
        "{} notes, {} links, {} tags, {} front matter fields, indexed in {} ms",
        snapshot.indexed_document_count,
        snapshot.graph_edges.len(),
        snapshot.tags.len(),
        snapshot.frontmatter.len(),
        snapshot.duration_ms
    ))
}

fn snapshot_of(profile: &Profile, located: &Located) -> Result<WorkspaceIndexSnapshot, String> {
    build_workspace_snapshot(&profile.registry, &profile.metadata, located.workspace_id.clone())
}

/// The best `limit` hits for `query` among the notes under `folder` (a
/// workspace-relative path; empty for all of them).
fn hits_under(snapshot: &WorkspaceIndexSnapshot, query: &str, folder: &str, limit: usize) -> Vec<SearchHit> {
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let mut hits = search_snapshot(snapshot, query, snapshot.documents.len());
    hits.retain(|hit| hit.path.starts_with(&prefix));
    hits.truncate(limit);
    hits
}

fn hit_line(hit: &SearchHit) -> String {
    let snippet = hit.snippet.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}\t{}\t{snippet}", hit.path, hit.title)
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::{fixture, Fixture};
    use super::*;
    use std::fs;

    fn note(f: &Fixture, relative: &str, text: &str) {
        let path = f.workspace.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn search_args(f: &Fixture, folder: &str, query: &str) -> SearchArgs {
        SearchArgs { folder: f.workspace.path().join(folder), query: query.into(), limit: 20, json: false }
    }

    #[test]
    fn search_finds_notes_by_their_text_with_path_and_title() {
        let f = fixture();
        note(&f, "a.md", "# Gardening\n\nTomatoes need sun.");
        note(&f, "b.md", "# Cooking\n\nBoil water.");
        let found = search(&f.profile, &search_args(&f, "", "tomatoes")).unwrap();
        assert_eq!(found.lines().count(), 1, "{found}");
        assert!(found.starts_with("a.md\tGardening\t"), "{found}");
        assert!(search(&f.profile, &search_args(&f, "", "zzzzqqq")).unwrap().is_empty());
    }

    #[test]
    fn search_writes_nothing_to_the_metadata_store_but_index_does() {
        let f = fixture();
        note(&f, "a.md", "findable text");
        let id = f.profile.locate(f.workspace.path()).unwrap().workspace_id;
        search(&f.profile, &search_args(&f, "", "findable")).unwrap();
        assert!(f.profile.metadata.document_ids_by_path(&id).unwrap().is_empty());
        index(&f.profile, &IndexArgs { folder: f.workspace.path().to_path_buf() }).unwrap();
        assert_eq!(f.profile.metadata.document_ids_by_path(&id).unwrap().len(), 1);
    }

    #[test]
    fn a_note_the_store_knows_keeps_its_id_in_search_results() {
        let f = fixture();
        note(&f, "a.md", "findable text");
        index(&f.profile, &IndexArgs { folder: f.workspace.path().to_path_buf() }).unwrap();
        let id = f.profile.locate(f.workspace.path()).unwrap().workspace_id;
        let known = f.profile.metadata.document_ids_by_path(&id).unwrap()["a.md"].clone();
        let mut args = search_args(&f, "", "findable");
        args.json = true;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&search(&f.profile, &args).unwrap()).unwrap();
        assert_eq!(rows[0]["docId"], known);
    }

    #[test]
    fn a_folder_limits_the_search_to_notes_inside_it() {
        let f = fixture();
        note(&f, "in/a.md", "shared word");
        note(&f, "out/b.md", "shared word");
        note(&f, "inner.md", "shared word");
        let found = search(&f.profile, &search_args(&f, "in", "shared")).unwrap();
        assert_eq!(found.lines().count(), 1, "{found}");
        assert!(found.starts_with("in/a.md"), "{found}");
    }

    #[test]
    fn the_limit_caps_the_hits_and_json_carries_the_ranges() {
        let f = fixture();
        for name in ["a", "b", "c"] {
            note(&f, &format!("{name}.md"), "common term");
        }
        let mut args = search_args(&f, "", "common");
        args.limit = 2;
        assert_eq!(search(&f.profile, &args).unwrap().lines().count(), 2);
        args.json = true;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&search(&f.profile, &args).unwrap()).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0]["ranges"].is_array());
    }

    #[test]
    fn index_counts_notes_links_and_tags() {
        let f = fixture();
        note(&f, "a.md", "---\ntags: [x]\n---\n\nSee [[b]] and #inline");
        note(&f, "b.md", "# B");
        let report = index(&f.profile, &IndexArgs { folder: f.workspace.path().to_path_buf() }).unwrap();
        assert!(report.starts_with("2 notes, 1 links, "), "{report}");
        assert!(!report.contains(" 0 tags"), "{report}");
    }

    #[test]
    fn a_folder_outside_every_workspace_is_refused() {
        let f = fixture();
        let elsewhere = tempfile::tempdir().unwrap();
        let args = SearchArgs { folder: elsewhere.path().to_path_buf(), query: "x".into(), limit: 5, json: false };
        assert!(search(&f.profile, &args).is_err());
    }
}
