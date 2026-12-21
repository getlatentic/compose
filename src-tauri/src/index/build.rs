//! Crawling a workspace into an index snapshot: scan the folder, sync the
//! document inventory, read every note, and hand the texts to the shared core.

use super::{file_error_message, now_ms};
use crate::db::{self, MetadataStore};
use crate::files::{
    document_inventory_for_entries, ensure_vault_metadata, icloud, scan_markdown_files, WorkspaceFileEntry,
};
use crate::workspace::WorkspaceRegistry;
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;
use workspace_index::{build_snapshot, title_from_markdown, IndexedDocument, WorkspaceIndexSnapshot};

/// What to do with a note the metadata store has no id for yet.
#[derive(Clone, Copy)]
enum MissingId {
    /// Leave it out; a later rebuild indexes it once the inventory has it.
    Skip,
    /// Index it under its path.
    UsePath,
}

/// The snapshot of `workspace_id`'s notes as they are on disk now. Also brings
/// the document inventory in the metadata store up to date, as the app's
/// rebuild does. Shared by the app's command and the command line.
pub(crate) fn build_workspace_snapshot(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: String,
) -> Result<WorkspaceIndexSnapshot, String> {
    let started = Instant::now();
    let (root, entries) = sync_inventory(registry, metadata, &workspace_id)?;
    let doc_ids = metadata.document_ids_by_path(&workspace_id)?;
    let documents = read_documents(&root, entries, &doc_ids, MissingId::Skip, &workspace_id);
    Ok(build_snapshot(workspace_id, documents, started.elapsed().as_millis(), now_ms()))
}

/// Scan the workspace and bring the document inventory in the metadata store
/// up to date: every note on disk has a document id afterwards. Returns the
/// root and the notes found.
pub(crate) fn sync_inventory(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
) -> Result<(std::path::PathBuf, Vec<WorkspaceFileEntry>), String> {
    let root = registry.workspace_root(workspace_id)?;
    let entries = scan_markdown_files(&root).map_err(file_error_message)?;
    ensure_vault_metadata(metadata, workspace_id, &root).map_err(file_error_message)?;
    let inventory = document_inventory_for_entries(&root, &entries);
    if !inventory.skipped.is_empty() {
        eprintln!(
            "workspace index ({workspace_id}): inventory skipped {} unreadable file(s) (e.g. dataless iCloud notes)",
            inventory.skipped.len()
        );
    }
    metadata.sync_documents_retaining(workspace_id, inventory.entries, &inventory.skipped)?;
    Ok((root, entries))
}

/// The same snapshot for a caller that only reads it (search): nothing is
/// written to the metadata store, so no inventory sync or content hashing of
/// the whole workspace is paid for. Notes the store knows keep its ids.
pub(crate) fn read_only_snapshot(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: String,
) -> Result<WorkspaceIndexSnapshot, String> {
    let started = Instant::now();
    let root = registry.workspace_root(&workspace_id)?;
    let entries = scan_markdown_files(&root).map_err(file_error_message)?;
    let doc_ids = metadata.document_ids_by_path(&workspace_id).unwrap_or_default();
    let documents = read_documents(&root, entries, &doc_ids, MissingId::UsePath, &workspace_id);
    Ok(build_snapshot(workspace_id, documents, started.elapsed().as_millis(), now_ms()))
}

fn read_documents(
    root: &Path,
    entries: Vec<WorkspaceFileEntry>,
    doc_ids: &HashMap<String, String>,
    missing: MissingId,
    workspace_id: &str,
) -> Vec<IndexedDocument> {
    let mut documents = Vec::with_capacity(entries.len());
    let mut skipped = 0usize;

    for entry in entries {
        let absolute = root.join(&entry.relative_path);
        // Never read a dataless iCloud placeholder: the read BLOCKS while the
        // bytes download (it does not fail fast), turning the rebuild into a
        // network crawl. Skip it, nudge the download, and let a later
        // rebuild index it once local.
        if icloud::is_dataless(&absolute) {
            icloud::start_download(&absolute);
            skipped += 1;
            continue;
        }
        // A file too large to read whole is not searched: indexing it would
        // hold all of its text.
        if crate::files::too_large_to_hold(&absolute).is_some() {
            skipped += 1;
            continue;
        }
        // A single unreadable or non-UTF-8 file (a binary mis-named `.md`, a
        // permission glitch), or a doc with no metadata row yet, must not sink
        // the whole index — skip it and keep going. Aborting here left search
        // silently disabled for an entire workspace over one bad file.
        let Ok(content) = std::fs::read_to_string(&absolute) else {
            skipped += 1;
            continue;
        };
        let doc_id = match (doc_ids.get(&entry.relative_path), missing) {
            (Some(id), _) => id.clone(),
            (None, MissingId::UsePath) => entry.relative_path.clone(),
            (None, MissingId::Skip) => {
                skipped += 1;
                continue;
            }
        };
        // Title + content hash are computed here (rather than in the core)
        // so the desktop snapshot keeps using the app's SHA-256 hash and
        // the same title fallback it always has — no behavior change.
        let title = title_from_markdown(&content)
            .or_else(|| db::title_from_path(&entry.relative_path))
            .unwrap_or_else(|| entry.relative_path.clone());
        documents.push(IndexedDocument::new(
            doc_id,
            entry.relative_path.clone(),
            title,
            db::content_hash(&content),
            content,
        ));
    }
    if skipped > 0 {
        eprintln!("workspace index ({workspace_id}): skipped {skipped} unreadable or unmapped file(s)");
    }
    documents
}
