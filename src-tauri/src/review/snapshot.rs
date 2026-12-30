//! The notes as they were before a run: the undo point of every edit it makes,
//! and what a run that edits in place is compared with.

use super::session::{ReviewSessionStore, SnapshotBaseline};
use crate::db::{BaselineCandidate, MetadataStore};
use crate::files::diff::{preview_from_bytes, preview_from_text, FileChange, FileChangeKind};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Record a content snapshot for every markdown file that doesn't already have
/// one for its current content, so the run's edits can be undone. Bounded by
/// [`MetadataStore::unbaselined_paths`] — unchanged, already-snapshotted files
/// are not re-read.
pub(super) fn snapshot_baseline(
    real_root: &Path,
    workspace_id: &str,
    metadata: &MetadataStore,
) -> Result<(), String> {
    crate::files::ensure_vault_metadata(metadata, workspace_id, real_root)
        .map_err(|error| error.to_string())?;
    let entries =
        crate::files::scan_markdown_files(real_root).map_err(|error| error.to_string())?;
    let candidates: Vec<BaselineCandidate> = entries
        .iter()
        .map(|entry| BaselineCandidate {
            relative_path: entry.relative_path.clone(),
            last_modified_ms: entry.last_modified_ms,
            size_bytes: entry.size_bytes as i64,
        })
        .collect();
    let needs: HashSet<String> = metadata
        .unbaselined_paths(workspace_id, &candidates)?
        .into_iter()
        .collect();

    for entry in &entries {
        if !needs.contains(&entry.relative_path) {
            continue;
        }
        // Non-UTF-8 files can't be stored as text history; skip them (a clone
        // run still surfaces their changes in the diff and the trash recovers
        // them).
        // Nor can a file too large to read whole.
        let path = real_root.join(&entry.relative_path);
        if crate::files::too_large_to_hold(&path).is_some() {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        metadata.record_document_written(
            workspace_id,
            &entry.relative_path,
            &content,
            entry.last_modified_ms,
            entry.size_bytes,
        )?;
    }
    Ok(())
}

/// Snapshot the pre-run content reference for every markdown file: the latest
/// stored revision per file, which immediately after the baseline pass holds
/// its current (pre-run) content. Files with no text snapshot (non-UTF-8,
/// skipped by the baseline) are absent — their changes don't appear in the
/// text diff, matching the rest of the history model.
pub(super) fn capture_baseline_manifest(
    real_root: &Path,
    workspace_id: &str,
    metadata: &MetadataStore,
) -> Result<HashMap<String, String>, String> {
    let entries =
        crate::files::scan_markdown_files(real_root).map_err(|error| error.to_string())?;
    let mut files = HashMap::new();
    for entry in &entries {
        let versions =
            metadata.list_document_versions(workspace_id, &entry.relative_path, None, 1)?;
        if let Some(version) = versions.first() {
            files.insert(entry.relative_path.clone(), version.revision_id.clone());
        }
    }
    Ok(files)
}

/// Compare a `Snapshot`-mode run's pre-run baseline against the now-edited real
/// files, returning the same [`FileChange`]s a clone review produces — except
/// these edits have *already* landed on disk (the diff is informational + the
/// undo point is version history, not a pending accept). Markdown-only, by the
/// same baseline-coverage reasoning as [`capture_baseline_manifest`].
pub fn snapshot_diff(
    store: &ReviewSessionStore,
    metadata: &MetadataStore,
    run_id: &str,
) -> Result<Vec<FileChange>, String> {
    let SnapshotBaseline {
        workspace_id,
        real_root,
        files,
    } = store
        .baseline(run_id)
        .ok_or_else(|| "no baseline was recorded for this run".to_owned())?;

    let mut changes = Vec::new();

    // Modified / Deleted: every file we baselined before the run.
    for (relative_path, revision_id) in &files {
        // The pre-run content. If its snapshot is somehow gone, skip this file
        // rather than fail the whole diff — a missing card beats no diff.
        let Ok(before) = metadata.document_version_content(&workspace_id, relative_path, revision_id)
        else {
            continue;
        };
        let before_hash = crate::db::content_hash(&before);
        match std::fs::read(real_root.join(relative_path)) {
            Ok(after_bytes) => {
                if crate::db::content_hash_bytes(&after_bytes) != before_hash {
                    changes.push(build_snapshot_change(
                        FileChangeKind::Modified,
                        relative_path,
                        Some(before),
                        Some(after_bytes),
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                changes.push(build_snapshot_change(
                    FileChangeKind::Deleted,
                    relative_path,
                    Some(before),
                    None,
                ));
            }
            Err(error) => return Err(error.to_string()),
        }
    }

    // Created: markdown files on disk now that weren't in the baseline.
    let current =
        crate::files::scan_markdown_files(&real_root).map_err(|error| error.to_string())?;
    for entry in &current {
        if files.contains_key(&entry.relative_path) {
            continue;
        }
        if let Ok(after_bytes) = std::fs::read(real_root.join(&entry.relative_path)) {
            changes.push(build_snapshot_change(
                FileChangeKind::Created,
                &entry.relative_path,
                None,
                Some(after_bytes),
            ));
        }
    }

    changes.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(changes)
}

/// Assemble a [`FileChange`] for the snapshot diff: the *before* side is text
/// from history, the *after* side is bytes from disk; both run through the
/// shared preview policy (size cap + UTF-8 guard) so binary/oversized files
/// degrade to a size-only card exactly as in the clone diff.
fn build_snapshot_change(
    kind: FileChangeKind,
    relative_path: &str,
    before: Option<String>,
    after: Option<Vec<u8>>,
) -> FileChange {
    let original_size = before.as_ref().map(|text| text.len() as u64).unwrap_or(0);
    let new_size = after.as_ref().map(|bytes| bytes.len() as u64).unwrap_or(0);
    let (original_text, original_omitted) = match before {
        Some(text) => preview_from_text(text),
        None => (None, false),
    };
    let (new_text, new_omitted) = match after {
        Some(bytes) => preview_from_bytes(&bytes),
        None => (None, false),
    };
    FileChange {
        renamed_from: None,
        relative_path: relative_path.to_owned(),
        kind,
        original_text,
        new_text,
        preview_omitted: original_omitted || new_omitted,
        stale: false,
        original_size,
        new_size,
    }
}
