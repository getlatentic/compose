//! Workspace index — the Tauri-side shell.
//!
//! The *logic* (parsing headings/tags/frontmatter/links, building the
//! snapshot, searching it) lives in the pure `workspace-index` crate so
//! the browser can run the exact same code compiled to WASM. This module
//! is the platform shell: it scans the real folder off disk, calls the
//! core, mirrors the result into SQLite for durable search metadata, and
//! caches the snapshot in memory for `workspace_search_index`. A process
//! without that snapshot searches through [`search_workspace`], which keeps a
//! cache on disk.

mod build;
mod disk_search;
mod grams;
mod note_cache;

pub(crate) use build::{build_workspace_snapshot, sync_inventory};
pub(crate) use disk_search::search_workspace;

use crate::db::{
    MetadataStore, SearchBacklinkRecord, SearchFrontmatterRecord, SearchGraphEdgeRecord,
    SearchIndexRecords, SearchTagRecord,
};
use crate::workspace::WorkspaceRegistry;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};
use tauri::State;
use workspace_index::search_snapshot;

// Re-export the index/search types so `crate::index::Foo` keeps resolving
// from one place — they now live in the shared `workspace-index` crate.
pub use workspace_index::{
    BacklinkRecord, FrontmatterRecord, GraphEdgeRecord, IndexedDocument, LinkKind, SearchHit,
    TagKind, TagRecord, WorkspaceIndexSnapshot,
};

#[derive(Default)]
pub struct WorkspaceIndexStore {
    /// Shared, not copied, out to readers: a snapshot holds every note's text.
    snapshots: Mutex<HashMap<String, Arc<WorkspaceIndexSnapshot>>>,
    building: Mutex<HashSet<String>>,
    /// A build ended.
    built: Condvar,
}

/// Releases a workspace's build slot when the rebuild leaves scope — success,
/// error, or panic all free the slot, so a failed build can't lock a
/// workspace out of indexing until restart.
struct BuildSlot<'store> {
    store: &'store WorkspaceIndexStore,
    workspace_id: String,
}

impl Drop for BuildSlot<'_> {
    fn drop(&mut self) {
        if let Ok(mut building) = self.store.building.lock() {
            building.remove(&self.workspace_id);
        }
        self.store.built.notify_all();
    }
}

#[tauri::command(async)]
pub fn workspace_rebuild_index(
    workspace_id: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    store: State<'_, WorkspaceIndexStore>,
) -> Result<WorkspaceIndexSnapshot, String> {
    // Single-flight per workspace: rebuilds are triggered from many
    // places (every save/rename/delete, watcher events, opening search) and a
    // crawl over a big vault takes real time — concurrent rebuilds multiply
    // the I/O and contend on the metadata store that history and saves need. A
    // page asks for one at a time, so this waits only for another window's.
    let _slot = store.begin_build(&workspace_id)?;
    let snapshot = build::build_workspace_snapshot(&registry, &metadata, workspace_id)?;
    // Cache the in-memory snapshot FIRST — search reads this, not the SQLite
    // mirror — so a mirror-write failure can't leave search disabled.
    store.insert(snapshot.clone())?;
    mirror_snapshot(&metadata, &snapshot);
    Ok(snapshot)
}

/// Write the snapshot's links, tags and front matter to the SQLite mirror. A
/// failure is logged, not returned: search reads the in-memory snapshot.
pub(crate) fn mirror_snapshot(metadata: &MetadataStore, snapshot: &WorkspaceIndexSnapshot) {
    if let Err(error) = metadata.replace_search_index_records(
        &snapshot.workspace_id,
        metadata_records_for_snapshot(snapshot),
    ) {
        eprintln!(
            "workspace index ({}): search-metadata mirror write failed: {error}",
            snapshot.workspace_id
        );
    }
}

#[tauri::command(async)]
pub fn workspace_index_snapshot(
    workspace_id: String,
    store: State<'_, WorkspaceIndexStore>,
) -> Result<Option<WorkspaceIndexSnapshot>, String> {
    Ok(store.get(&workspace_id)?.map(Arc::unwrap_or_clone))
}

#[tauri::command(async)]
pub fn workspace_search_index(
    workspace_id: String,
    query: String,
    limit: Option<usize>,
    store: State<'_, WorkspaceIndexStore>,
) -> Result<Vec<SearchHit>, String> {
    let snapshot = store
        .get(&workspace_id)?
        .ok_or_else(|| "workspace index has not been built".to_owned())?;
    Ok(search_snapshot(&snapshot, &query, limit.unwrap_or(20)))
}

impl WorkspaceIndexStore {
    /// Claim the workspace's build slot, once the build that holds it has ended.
    fn begin_build(&self, workspace_id: &str) -> Result<BuildSlot<'_>, String> {
        let poisoned = |_| "workspace index lock was poisoned".to_owned();
        let building = self.building.lock().map_err(poisoned)?;
        let mut building = self.built.wait_while(building, |building| building.contains(workspace_id)).map_err(poisoned)?;
        building.insert(workspace_id.to_owned());
        Ok(BuildSlot {
            store: self,
            workspace_id: workspace_id.to_owned(),
        })
    }

    fn insert(&self, snapshot: WorkspaceIndexSnapshot) -> Result<(), String> {
        self.snapshots
            .lock()
            .map_err(|_| "workspace index lock was poisoned".to_owned())?
            .insert(snapshot.workspace_id.clone(), Arc::new(snapshot));
        Ok(())
    }

    fn get(&self, workspace_id: &str) -> Result<Option<Arc<WorkspaceIndexSnapshot>>, String> {
        Ok(self
            .snapshots
            .lock()
            .map_err(|_| "workspace index lock was poisoned".to_owned())?
            .get(workspace_id)
            .cloned())
    }
}

/// Map a snapshot into the flat SQLite mirror DTOs. This is the only part
/// that knows about the persistence layer, which is why it stays here and
/// not in the pure core.
fn metadata_records_for_snapshot(snapshot: &WorkspaceIndexSnapshot) -> SearchIndexRecords {
    SearchIndexRecords {
        backlinks: snapshot
            .backlinks
            .iter()
            .map(|backlink| SearchBacklinkRecord {
                kind: link_kind_name(backlink.kind).to_owned(),
                label: backlink.label.clone(),
                source_doc_id: backlink.source_doc_id.clone(),
                source_path: backlink.source_path.clone(),
                source_range: backlink.source_range.clone(),
                target_doc_id: backlink.target_doc_id.clone(),
                target_path: backlink.target_path.clone(),
            })
            .collect(),
        frontmatter: snapshot
            .frontmatter
            .iter()
            .map(|frontmatter| SearchFrontmatterRecord {
                doc_id: frontmatter.doc_id.clone(),
                key: frontmatter.key.clone(),
                path: frontmatter.path.clone(),
                source_range: frontmatter.source_range.clone(),
                value: frontmatter.value.clone(),
            })
            .collect(),
        graph_edges: snapshot
            .graph_edges
            .iter()
            .map(|edge| SearchGraphEdgeRecord {
                from_doc_id: edge.from_doc_id.clone(),
                from_path: edge.from_path.clone(),
                kind: link_kind_name(edge.kind).to_owned(),
                source_range: edge.source_range.clone(),
                to_doc_id: edge.to_doc_id.clone(),
                to_path: edge.to_path.clone(),
            })
            .collect(),
        tags: snapshot
            .tags
            .iter()
            .map(|tag| SearchTagRecord {
                doc_id: tag.doc_id.clone(),
                kind: tag_kind_name(tag.kind).to_owned(),
                path: tag.path.clone(),
                source_range: tag.source_range.clone(),
                tag: tag.tag.clone(),
            })
            .collect(),
    }
}

fn link_kind_name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Markdown => "markdown",
        LinkKind::Wikilink => "wikilink",
    }
}

fn tag_kind_name(kind: TagKind) -> &'static str {
    match kind {
        TagKind::Frontmatter => "frontmatter",
        TagKind::Inline => "inline",
    }
}

fn file_error_message(error: crate::files::FileError) -> String {
    match error {
        crate::files::FileError::AlreadyExists { message }
        | crate::files::FileError::Message { message }
        | crate::files::FileError::NotFound { message } => message,
        crate::files::FileError::Conflict {
            latest_last_modified_ms,
        } => format!("file changed on disk at {latest_last_modified_ms}"),
        other @ (crate::files::FileError::TooLarge { .. } | crate::files::FileError::NotUtf8 | crate::files::FileError::Outdated) => other.to_string(),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    use workspace_index::{
        BacklinkRecord, FrontmatterRecord, GraphEdgeRecord, SourceRange, TagRecord,
        WorkspaceIndexSnapshot,
    };

    fn range(start: i64) -> SourceRange {
        SourceRange { start, end: start + 1 }
    }

    /// A snapshot whose records are individually identifiable — each names the
    /// collection and the field it came from.
    ///
    /// Wiring a whole block to the wrong collection is a type error, so that
    /// much is free. What is not: every record carries several `String` fields
    /// with interchangeable types, so reading `target_path` where `source_path`
    /// belongs compiles perfectly and points search at the wrong document.
    fn snapshot() -> WorkspaceIndexSnapshot {
        WorkspaceIndexSnapshot {
            backlinks: vec![BacklinkRecord {
                kind: LinkKind::Wikilink,
                label: "from-backlinks".to_owned(),
                source_doc_id: "b-src".to_owned(),
                source_path: "backlinks.md".to_owned(),
                source_range: range(1),
                target_doc_id: Some("b-dst".to_owned()),
                target_path: "target.md".to_owned(),
            }],
            documents: Vec::new(),
            duration_ms: 0,
            frontmatter: vec![FrontmatterRecord {
                doc_id: "f-doc".to_owned(),
                key: "from-frontmatter".to_owned(),
                path: "frontmatter.md".to_owned(),
                source_range: range(2),
                value: "v".to_owned(),
            }],
            graph_edges: vec![GraphEdgeRecord {
                from_doc_id: "g-from".to_owned(),
                from_path: "graph.md".to_owned(),
                kind: LinkKind::Markdown,
                source_range: range(3),
                to_doc_id: Some("g-to".to_owned()),
                to_path: "to.md".to_owned(),
            }],
            indexed_at_ms: 0,
            indexed_document_count: 0,
            tags: vec![TagRecord {
                doc_id: "t-doc".to_owned(),
                kind: TagKind::Inline,
                path: "tags.md".to_owned(),
                source_range: range(4),
                tag: "from-tags".to_owned(),
            }],
            workspace_id: "ws-1".to_owned(),
        }
    }

    #[test]
    fn each_collection_is_indexed_from_its_own_source() {
        // Search reads these records, and a link that names the wrong end sends
        // the reader to the wrong document. The paths differ per collection and
        // per end, so a swapped same-typed field shows up here.
        let records = metadata_records_for_snapshot(&snapshot());

        assert_eq!(records.backlinks.len(), 1);
        assert_eq!(records.backlinks[0].label, "from-backlinks");
        assert_eq!(records.backlinks[0].source_path, "backlinks.md");

        assert_eq!(records.frontmatter.len(), 1);
        assert_eq!(records.frontmatter[0].key, "from-frontmatter");
        assert_eq!(records.frontmatter[0].path, "frontmatter.md");

        assert_eq!(records.graph_edges.len(), 1);
        assert_eq!(records.graph_edges[0].from_path, "graph.md");
        assert_eq!(records.graph_edges[0].to_path, "to.md");

        assert_eq!(records.tags.len(), 1);
        assert_eq!(records.tags[0].tag, "from-tags");
        assert_eq!(records.tags[0].path, "tags.md");
    }

    #[test]
    fn nothing_is_dropped_on_the_way_into_the_index() {
        // The mapper is the only step between a built snapshot and what search
        // can find. A filter slipping into any of the four collections makes
        // documents quietly unsearchable rather than failing.
        let mut snap = snapshot();
        snap.tags = (0..25)
            .map(|i| TagRecord {
                doc_id: format!("d{i}"),
                kind: if i % 2 == 0 { TagKind::Inline } else { TagKind::Frontmatter },
                path: format!("{i}.md"),
                source_range: range(i),
                tag: format!("t{i}"),
            })
            .collect();

        let records = metadata_records_for_snapshot(&snap);
        assert_eq!(records.tags.len(), 25, "every tag reaches the index");
    }

    #[test]
    fn the_kind_names_are_the_ones_the_index_stores() {
        // These strings are persisted and queried by kind, so renaming one is
        // not a refactor — it silently stops matching every row already written
        // under the old name.
        assert_eq!(link_kind_name(LinkKind::Markdown), "markdown");
        assert_eq!(link_kind_name(LinkKind::Wikilink), "wikilink");
        assert_eq!(tag_kind_name(TagKind::Frontmatter), "frontmatter");
        assert_eq!(tag_kind_name(TagKind::Inline), "inline");
    }

    #[test]
    fn a_second_build_waits_for_the_first() {
        let store = Arc::new(WorkspaceIndexStore::default());
        let slot = store.begin_build("ws-1").expect("first build claims");
        let (began, begins) = std::sync::mpsc::channel();
        let second = std::thread::spawn({
            let store = Arc::clone(&store);
            move || {
                let _slot = store.begin_build("ws-1").expect("second build claims");
                began.send(()).expect("told");
            }
        });
        assert!(begins.recv_timeout(std::time::Duration::from_millis(50)).is_err(), "it began beside the first");
        drop(slot);
        begins.recv_timeout(std::time::Duration::from_secs(5)).expect("it begins when the first ends");
        second.join().expect("second build");
    }

    #[test]
    fn a_search_shares_the_cached_snapshot_instead_of_copying_it() {
        let store = WorkspaceIndexStore::default();
        store.insert(snapshot()).expect("caches");
        let read = || store.get("ws-1").expect("reads").expect("cached");
        assert!(std::sync::Arc::ptr_eq(&read(), &read()));
    }

    #[test]
    fn workspaces_build_independently() {
        let store = WorkspaceIndexStore::default();
        let _one = store.begin_build("ws-1").expect("ws-1 claims");
        store
            .begin_build("ws-2")
            .expect("another workspace is unaffected");
    }

    #[test]
    fn a_panicking_build_frees_its_slot() {
        let store = std::sync::Arc::new(WorkspaceIndexStore::default());
        let for_thread = store.clone();
        let _ = std::thread::spawn(move || {
            let _slot = for_thread.begin_build("ws-1").expect("claims");
            panic!("build blew up");
        })
        .join();
        store
            .begin_build("ws-1")
            .expect("slot released despite the panic");
    }
}
