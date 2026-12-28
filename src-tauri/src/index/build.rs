//! Crawling a workspace into an index snapshot: scan the folder, sync the
//! document inventory, read every note, and hand the texts to the shared core.

use super::{file_error_message, now_ms};
use crate::db::{self, MetadataStore};
use crate::files::other_encodings::{read_text, FileText};
use crate::files::{
    document_inventory_for_entries, ensure_vault_metadata, icloud, scan_markdown_files, WorkspaceFileEntry,
};
use crate::workspace::WorkspaceRegistry;
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;
use workspace_index::{build_snapshot, title_from_markdown, IndexedDocument, WorkspaceIndexSnapshot};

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
    let documents = read_documents(&root, entries, &doc_ids, &workspace_id);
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

fn read_documents(
    root: &Path,
    entries: Vec<WorkspaceFileEntry>,
    doc_ids: &HashMap<String, String>,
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
        // A single file that cannot be read or is not text (a binary mis-named `.md`, a
        // permission glitch), or a doc with no metadata row yet, must not sink
        // the whole index — skip it and keep going. Aborting here left search
        // silently disabled for an entire workspace over one bad file.
        let Ok(FileText { text: content, .. }) = read_text(&absolute) else {
            skipped += 1;
            continue;
        };
        let Some(doc_id) = doc_ids.get(&entry.relative_path).cloned() else {
            skipped += 1;
            continue;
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
