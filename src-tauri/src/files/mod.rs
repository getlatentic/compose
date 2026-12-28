use crate::db::{self, DocumentInventoryEntry, MetadataStore};
use crate::live_notes::LiveNotes;
use crate::workspace::WorkspaceRegistry;
use serde::Serialize;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, Runtime, State};
use walkdir::WalkDir;

pub mod clone;
pub mod restore_folder;
pub(crate) mod duplicate;
pub(crate) mod folder_contents;
pub(crate) mod move_folder;
pub(crate) mod other_encodings;
mod rename_exclusive;
pub mod diff;
pub(crate) mod new_note;
pub(crate) mod unsaved_copy;
pub(crate) mod icloud;
pub mod starter;
pub mod trash;
pub mod trash_sweep;
pub mod watcher;

#[cfg(test)]
mod ipc_tests;
#[cfg(test)]
mod watcher_fs_tests;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileEntry {
    pub last_modified_ms: i64,
    pub relative_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileContent {
    pub content: String,
    pub last_modified_ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceWriteResult {
    pub last_modified_ms: i64,
}

// `rename_all` covers only the VARIANT names; `rename_all_fields` makes the
// variant fields reach the TS client as camelCase too (normalizeFileError
// reads `latestLastModifiedMs`).
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FileError {
    Conflict { latest_last_modified_ms: i64 },
    /// The file is not read whole: it is shown a window at a time (`paged`).
    TooLarge { size_bytes: u64 },
    /// The bytes are not UTF-8 text: another encoding, or no text at all.
    NotUtf8,
    NotFound { message: String },
    AlreadyExists { message: String },
    Message { message: String },
}

impl std::fmt::Display for FileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Conflict { .. } => {
                write!(formatter, "the file changed on disk since it was loaded")
            }
            FileError::TooLarge { size_bytes } => {
                write!(formatter, "the file is too large to read whole ({size_bytes} bytes)")
            }
            FileError::NotUtf8 => write!(formatter, "the file is not UTF-8 text"),
            FileError::NotFound { message }
            | FileError::AlreadyExists { message }
            | FileError::Message { message } => write!(formatter, "{message}"),
        }
    }
}

impl From<String> for FileError {
    fn from(message: String) -> Self {
        Self::Message { message }
    }
}

impl From<&str> for FileError {
    fn from(message: &str) -> Self {
        Self::Message {
            message: message.to_owned(),
        }
    }
}

impl From<std::io::Error> for FileError {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::NotFound {
            return Self::NotFound {
                message: error.to_string(),
            };
        }
        if error.kind() == std::io::ErrorKind::InvalidData {
            return Self::NotUtf8;
        }
        Self::Message {
            message: error.to_string(),
        }
    }
}

/// The file list from this vault's persisted inventory, so a launch can paint
/// the tree without waiting on the walk.
///
/// True as of the last completed scan, not as of now: a file added or removed
/// outside the app since then is stale here until [`workspace_scan`] lands and
/// replaces the list wholesale. That staleness window is the price of painting
/// early, and it is bounded by the scan the caller is expected to run anyway.
///
/// Deliberately does no filesystem work — the point is to answer from what is
/// already known, in one indexed read.
#[tauri::command(async)]
pub fn workspace_files_snapshot(
    workspace_id: String,
    metadata: State<'_, MetadataStore>,
) -> Result<Vec<WorkspaceFileEntry>, FileError> {
    Ok(inventory_entries(metadata.document_inventory(&workspace_id)?))
}

/// Inventory rows as tree entries. Shared with the launch payload
/// (`crate::boot_payload`), which answers the same question before the web view
/// exists and must answer it identically.
pub(crate) fn inventory_entries(rows: Vec<(String, i64, i64)>) -> Vec<WorkspaceFileEntry> {
    rows.into_iter()
        .map(|(relative_path, last_modified_ms, size_bytes)| WorkspaceFileEntry {
            relative_path,
            last_modified_ms,
            size_bytes: size_bytes.max(0) as u64,
        })
        .collect()
}

#[tauri::command(async)]
pub fn workspace_scan<R: Runtime>(
    workspace_id: String,
    app: AppHandle<R>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    watchers: State<'_, watcher::WatcherManager>,
) -> Result<Vec<WorkspaceFileEntry>, FileError> {
    let root = registry.workspace_root(&workspace_id)?;
    // Opening a workspace makes its files (notably pasted images under
    // `images/`) servable to the webview via the `asset:` protocol, so the
    // editor can display them. The markdown keeps workspace-relative paths;
    // resolution to an asset URL happens at display time on the front end. The
    // scope is additive and per-workspace — only folders the user has opened
    // are ever exposed. A scope failure must not block the scan.
    if let Err(error) = app.asset_protocol_scope().allow_directory(&root, true) {
        eprintln!("asset scope allow failed for {workspace_id}: {error}");
    }
    let entries = scan_markdown_files(&root)?;
    ensure_vault_metadata(&metadata, &workspace_id, &root)?;
    if let Err(message) = watchers.ensure_watcher(&workspace_id, &root) {
        eprintln!("watcher failed to start for {workspace_id}: {message}");
    }
    // Build the content-hash inventory off the scan's critical path. It reads
    // every note's bytes (`std::fs::read`), which materializes dataless iCloud
    // files and made a large vault take tens of seconds — but the file tree only
    // needs the directory walk above. Return the entries now and let the
    // search/metadata inventory catch up on its own thread.
    {
        let app = app.clone();
        let workspace_id = workspace_id.clone();
        let root = root.clone();
        let entries = entries.clone();
        std::thread::spawn(move || {
            let metadata = app.state::<MetadataStore>();
            let inventory = document_inventory_for_entries(&root, &entries);
            if let Err(error) =
                metadata.sync_documents_retaining(&workspace_id, inventory.entries, &inventory.skipped)
            {
                eprintln!("inventory sync failed for {workspace_id}: {error}");
            }
        });
    }
    Ok(entries)
}

/// The workspace's directories (relative paths), so the tree can show folders
/// that hold no markdown file yet — `workspace_scan` only surfaces `.md` files.
#[tauri::command(async)]
pub fn workspace_scan_folders(
    workspace_id: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
) -> Result<Vec<String>, FileError> {
    let root = registry.workspace_root(&workspace_id)?;
    let folders = scan_folders(&root)?;
    // Persisted so the next launch can paint these rows in its first frame.
    // A write failure costs freshness on that launch, never this answer.
    if let Err(error) = metadata.replace_folders(&workspace_id, &folders) {
        eprintln!("folder inventory sync failed for {workspace_id}: {error}");
    }
    Ok(folders)
}

/// Create an empty directory in the workspace (a real "New folder").
#[tauri::command(async)]
pub fn workspace_create_folder(
    workspace_id: String,
    relative_path: String,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<(), FileError> {
    create_folder(&registry, &workspace_id, &relative_path)
}

#[tauri::command(async)]
pub fn workspace_read_file(
    workspace_id: String,
    relative_path: String,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<WorkspaceFileContent, FileError> {
    read_file(&registry, &workspace_id, &relative_path)
}

/// A write that expects no time is the user's choice of their text over what is
/// in the file. That text goes in the history, where it can be had back, or
/// beside the note when it is too big or not text the history can hold.
fn keep_replaced_text(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
    replaced: Option<&WorkspaceFileContent>,
) -> Result<(), FileError> {
    if let Some(replaced) = replaced {
        metadata.record_document_written(
            workspace_id,
            relative_path,
            &replaced.content,
            replaced.last_modified_ms,
            replaced.content.len() as u64,
        )?;
        return Ok(());
    }
    let note = registry.resolve_workspace_path(workspace_id, relative_path)?;
    if note.is_file() {
        unsaved_copy::keep_replaced(&note)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn workspace_write_file(
    workspace_id: String,
    relative_path: String,
    content: String,
    expected_last_modified_ms: Option<i64>,
    changes: Vec<db::DocumentTextChange>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
) -> Result<WorkspaceWriteResult, FileError> {
    let root = registry.workspace_root(&workspace_id)?;
    ensure_vault_metadata(&metadata, &workspace_id, &root)?;
    let base = if changes.is_empty() {
        read_file(&registry, &workspace_id, &relative_path).ok()
    } else {
        let base = read_file(&registry, &workspace_id, &relative_path)?;
        db::validate_document_transaction(&base.content, &content, &changes)?;
        Some(base)
    };
    if expected_last_modified_ms.is_none() {
        keep_replaced_text(&registry, &metadata, &workspace_id, &relative_path, base.as_ref())?;
    }
    let result = write_file(
        &registry,
        &workspace_id,
        &relative_path,
        &content,
        expected_last_modified_ms,
    )?;
    if changes.is_empty() {
        metadata.record_document_written(
            &workspace_id,
            &relative_path,
            &content,
            result.last_modified_ms,
            content.len() as u64,
        )?;
    } else {
        let base = base.ok_or_else(|| FileError::Message {
            message: "cannot record document transaction without an existing base file".to_owned(),
        })?;
        metadata.record_document_transaction(
            &workspace_id,
            &relative_path,
            db::DocumentEdit {
                base_text: &base.content,
                resulting_text: &content,
                changes,
            },
            result.last_modified_ms,
            content.len() as u64,
        )?;
    }
    Ok(result)
}

#[tauri::command(async)]
pub fn workspace_create_file(
    workspace_id: String,
    relative_path: String,
    content: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
) -> Result<WorkspaceWriteResult, FileError> {
    let root = registry.workspace_root(&workspace_id)?;
    ensure_vault_metadata(&metadata, &workspace_id, &root)?;
    let result = create_file(&registry, &workspace_id, &relative_path, &content)?;
    metadata.record_document_written(
        &workspace_id,
        &relative_path,
        &content,
        result.last_modified_ms,
        content.len() as u64,
    )?;
    Ok(result)
}

/// Write raw bytes to a workspace file, atomically. This is the seam for the
/// image-insert pipeline (paste / drag-and-drop): the front end decodes the
/// pasted or dropped image and hands us the bytes plus a workspace-relative
/// path under `images/`, and we land them on disk so the markdown can
/// reference a real file rather than inlining a data URL.
///
/// Deliberately records **no** document-inventory entry. The inventory and its
/// version history are text-document concepts — revisions store UTF-8
/// snapshots, titles, and the search index — and `workspace_scan` only ever
/// surfaces `.md` files, so a binary row there would be marked deleted on the
/// very next scan (`sync_documents` deletes everything the scan didn't see).
/// We still `ensure_vault_metadata` so this command initialises the vault
/// consistently with its text siblings.
#[tauri::command(async)]
pub fn workspace_write_binary_file(
    workspace_id: String,
    relative_path: String,
    bytes: Vec<u8>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
) -> Result<WorkspaceWriteResult, FileError> {
    let root = registry.workspace_root(&workspace_id)?;
    ensure_vault_metadata(&metadata, &workspace_id, &root)?;
    write_binary_file(&registry, &workspace_id, &relative_path, &bytes)
}

#[tauri::command(async)]
pub fn workspace_rename_file(
    workspace_id: String,
    from_relative: String,
    to_relative: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<(), FileError> {
    let from = registry.resolve_workspace_path(&workspace_id, &from_relative)?;
    let to = registry.resolve_workspace_path(&workspace_id, &to_relative)?;
    live.moving(&from, &to, || rename_note(&registry, &metadata, &workspace_id, &from_relative, &to_relative))
}

/// Rename or move a note, keeping its version history under the new name.
/// Shared by the app's command and the command line.
pub(crate) fn rename_note(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    from_relative: &str,
    to_relative: &str,
) -> Result<(), FileError> {
    let root = registry.workspace_root(workspace_id)?;
    ensure_vault_metadata(metadata, workspace_id, &root)?;
    // The text as it stands goes into history under the old name. A file too
    // large to read whole has no history, and is renamed all the same.
    match read_file(registry, workspace_id, from_relative) {
        Ok(existing) => metadata.record_document_written(
            workspace_id,
            from_relative,
            &existing.content,
            existing.last_modified_ms,
            existing.content.len() as u64,
        )?,
        Err(FileError::TooLarge { .. }) => {}
        Err(error) => return Err(error),
    }
    rename_file(registry, workspace_id, from_relative, to_relative)?;
    metadata.rename_document(workspace_id, from_relative, to_relative)?;
    Ok(())
}

#[tauri::command(async)]
pub fn workspace_delete_file(
    workspace_id: String,
    relative_path: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<(), FileError> {
    let note = registry.resolve_workspace_path(&workspace_id, &relative_path)?;
    live.removing(&note, || trash_note(&registry, &metadata, &workspace_id, &relative_path))
}

/// Move a note to Compose's recoverable trash. Shared by the app's command and
/// the command line.
pub(crate) fn trash_note(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
) -> Result<(), FileError> {
    let root = registry.workspace_root(workspace_id)?;
    ensure_vault_metadata(metadata, workspace_id, &root)?;
    soft_delete(registry, metadata, workspace_id, relative_path)
}

/// Move a folder (and everything under it) to the trash, as [`soft_delete`]
/// does a file: each note's last content goes to history first, and one trash
/// entry for the folder lets the retention sweep purge it.
fn delete_folder(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
) -> Result<String, FileError> {
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    if !absolute.is_dir() {
        return Err(FileError::NotFound {
            message: format!("{relative_path} is not a folder"),
        });
    }
    let notes: Vec<String> = scan_markdown_files(&absolute)?
        .into_iter()
        .map(|note| format!("{relative_path}/{}", note.relative_path))
        .collect();
    for note in &notes {
        snapshot_before_delete(registry, metadata, workspace_id, note)?;
    }
    let trashed_name = trash_with_entry(metadata, workspace_id, relative_path, &absolute, tree_size(&absolute))?;
    for note in &notes {
        metadata.mark_document_deleted(workspace_id, note)?;
    }
    Ok(trashed_name)
}

fn tree_size(path: &Path) -> i64 {
    WalkDir::new(path)
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len() as i64)
        .sum()
}

/// Move a folder and its contents to the trash — recoverable, like file delete.
/// Returns the name the folder took in the trash, which
/// [`restore_folder::workspace_restore_folder`] takes to put it back.
/// The frontend prunes the tree/tabs/context/nav for every removed path.
#[tauri::command(async)]
pub fn workspace_delete_folder(
    workspace_id: String,
    relative_path: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<String, FileError> {
    let folder = registry.resolve_workspace_path(&workspace_id, &relative_path)?;
    live.removing(&folder, || trash_folder(&registry, &metadata, &workspace_id, &relative_path))
}

/// [`delete_folder`] into the metadata store's trash. Shared by the app's
/// command and the command line.
pub(crate) fn trash_folder(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
) -> Result<String, FileError> {
    let root = registry.workspace_root(workspace_id)?;
    ensure_vault_metadata(metadata, workspace_id, &root)?;
    delete_folder(registry, metadata, workspace_id, relative_path)
}

/// Recent restorable versions of a file (newest first). The live file's
/// content hash is computed here so the UI can flag which version is current.
#[tauri::command(async)]
pub fn workspace_list_versions(
    workspace_id: String,
    relative_path: String,
    limit: Option<u32>,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
) -> Result<Vec<db::DocumentVersion>, FileError> {
    list_versions(&registry, &metadata, &workspace_id, &relative_path, limit.unwrap_or(50))
}

/// The versions of a file, newest first, the one matching the file on disk
/// flagged. Shared by the app's command and the command line.
pub(crate) fn list_versions(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
    limit: u32,
) -> Result<Vec<db::DocumentVersion>, FileError> {
    let current_hash = read_file(registry, workspace_id, relative_path)
        .ok()
        .map(|file| db::content_hash(&file.content));
    metadata
        .list_document_versions(workspace_id, relative_path, current_hash.as_deref(), limit)
        .map_err(FileError::from)
}

/// Restore a prior version of a file, writing it back atomically. The content
/// being overwritten is snapshotted first, so a restore is itself reversible.
/// Restoring a previously deleted file recreates it on disk.
#[tauri::command(async)]
pub fn workspace_restore_version(
    workspace_id: String,
    relative_path: String,
    revision_id: String,
    registry: State<'_, WorkspaceRegistry>,
    metadata: State<'_, MetadataStore>,
    live: State<'_, LiveNotes>,
) -> Result<WorkspaceWriteResult, FileError> {
    let note = registry.resolve_workspace_path(&workspace_id, &relative_path)?;
    live.writing(&note, || restore_version(&registry, &metadata, &workspace_id, &relative_path, &revision_id))
}

/// [`workspace_restore_version`]'s steps, shared with the command line.
pub(crate) fn restore_version(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
    revision_id: &str,
) -> Result<WorkspaceWriteResult, FileError> {
    let root = registry.workspace_root(workspace_id)?;
    ensure_vault_metadata(metadata, workspace_id, &root)?;
    // Capture the current on-disk content first so this restore can itself be
    // undone. Absent (deleted) or non-text files simply skip the capture.
    if let Ok(current) = read_file(registry, workspace_id, relative_path) {
        metadata.record_document_written(
            workspace_id,
            relative_path,
            &current.content,
            current.last_modified_ms,
            current.content.len() as u64,
        )?;
    }
    let content = metadata.document_version_content(workspace_id, relative_path, revision_id)?;
    // The user explicitly chose this version — overwrite unconditionally.
    write_and_record(registry, metadata, workspace_id, relative_path, &content)
}

/// Replace a note's whole text and record it in history, as a save does. The
/// command line's write; the app's save also carries edit ranges and a
/// conflict check, which a whole-text write has no use for.
pub(crate) fn write_note(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
    content: &str,
) -> Result<WorkspaceWriteResult, FileError> {
    let root = registry.workspace_root(workspace_id)?;
    ensure_vault_metadata(metadata, workspace_id, &root)?;
    write_and_record(registry, metadata, workspace_id, relative_path, content)
}

pub(crate) fn read_file(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
) -> Result<WorkspaceFileContent, FileError> {
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    read_at(&absolute)
}

/// The largest file that is read whole. Above it the interface, the search
/// index and version history would each hold a copy of the text, and every
/// key and every save would cost in step with its length.
pub(crate) const LARGEST_WHOLE_FILE: u64 = 2 * 1024 * 1024;

/// The size of the file at `absolute` when it is over that, so a caller can
/// leave it unread. A file that cannot be asked its size is left to the
/// read, which says why.
pub(crate) fn too_large_to_hold(absolute: &Path) -> Option<u64> {
    let size = std::fs::metadata(absolute).ok()?.len();
    (size > LARGEST_WHOLE_FILE).then_some(size)
}

/// Read a document at a RESOLVED absolute path — the shared core under both
/// workspace files and external files, so behavior (the iCloud kick, the
/// mtime read) can never drift between the two.
pub(crate) fn read_at(absolute: &Path) -> Result<WorkspaceFileContent, FileError> {
    if let Some(size_bytes) = too_large_to_hold(absolute) {
        return Err(FileError::TooLarge { size_bytes });
    }
    let content = match std::fs::read_to_string(absolute) {
        Ok(content) => content,
        Err(error) => {
            // A dataless iCloud file (evicted locally) can fail to read; kick its
            // download so a reopen materializes it instead of leaving it stuck
            // blank. Best-effort — a no-op for non-iCloud files.
            icloud::start_download(absolute);
            return Err(error.into());
        }
    };
    let metadata = std::fs::metadata(absolute)?;
    Ok(WorkspaceFileContent {
        content,
        last_modified_ms: mtime_ms(&metadata)?,
    })
}

pub(crate) fn write_file(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
    content: &str,
    expected_last_modified_ms: Option<i64>,
) -> Result<WorkspaceWriteResult, FileError> {
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    write_at(&absolute, content, expected_last_modified_ms)
}

/// Write a document at a RESOLVED absolute path, with the optimistic-locking
/// mtime check — the single home of the conflict semantics for workspace AND
/// external files.
pub(crate) fn write_at(
    absolute: &Path,
    content: &str,
    expected_last_modified_ms: Option<i64>,
) -> Result<WorkspaceWriteResult, FileError> {
    if let Some(expected) = expected_last_modified_ms {
        if let Ok(metadata) = std::fs::metadata(absolute) {
            let actual = mtime_ms(&metadata)?;
            if actual > expected {
                return Err(FileError::Conflict {
                    latest_last_modified_ms: actual,
                });
            }
        }
    }

    write_file_atomic(absolute, content)?;
    unsaved_copy::saved(absolute, content);
    let metadata = std::fs::metadata(absolute)?;
    Ok(WorkspaceWriteResult {
        last_modified_ms: mtime_ms(&metadata)?,
    })
}

pub(crate) fn write_binary_file(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
    bytes: &[u8],
) -> Result<WorkspaceWriteResult, FileError> {
    // `resolve_workspace_path` rejects traversal; `write_file_atomic` creates
    // the parent directory (e.g. `images/`) and writes through a temp file +
    // rename so a reader never observes a partially written image.
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    write_file_atomic(&absolute, bytes)?;
    let metadata = std::fs::metadata(&absolute)?;
    Ok(WorkspaceWriteResult {
        last_modified_ms: mtime_ms(&metadata)?,
    })
}

pub(crate) fn create_file(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
    content: &str,
) -> Result<WorkspaceWriteResult, FileError> {
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    if absolute.exists() {
        return Err(FileError::AlreadyExists {
            message: format!("{relative_path} already exists"),
        });
    }
    if let Some(parent) = absolute.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&absolute, content)?;
    let metadata = std::fs::metadata(&absolute)?;
    Ok(WorkspaceWriteResult {
        last_modified_ms: mtime_ms(&metadata)?,
    })
}

pub(crate) fn create_folder(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
) -> Result<(), FileError> {
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    if absolute.exists() {
        return Err(FileError::AlreadyExists {
            message: format!("{relative_path} already exists"),
        });
    }
    std::fs::create_dir_all(&absolute)?;
    Ok(())
}

pub(crate) fn rename_file(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    from_relative: &str,
    to_relative: &str,
) -> Result<(), FileError> {
    let from = registry.resolve_workspace_path(workspace_id, from_relative)?;
    let to = registry.resolve_workspace_path(workspace_id, to_relative)?;
    if !from.exists() {
        return Err(FileError::NotFound {
            message: format!("{from_relative} does not exist"),
        });
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // On a case-insensitive disk `Note.md` exists when `note.md` does: it is
    // the same file, and a rename only changes its letter case. The exclusive
    // rename refuses that, so a same-file target takes the plain rename.
    let renamed = if same_file(&from, &to) {
        std::fs::rename(&from, &to)
    } else {
        rename_exclusive::rename_exclusive(&from, &to)
    };
    renamed.map_err(|error| already_exists_as(error, to_relative))
}

/// An `AlreadyExists` I/O error as the error the front end names a taken path by.
pub(crate) fn already_exists_as(error: std::io::Error, relative: &str) -> FileError {
    if error.kind() == std::io::ErrorKind::AlreadyExists {
        FileError::AlreadyExists {
            message: format!("{relative} already exists"),
        }
    } else {
        error.into()
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub(crate) fn scan_markdown_files(root: &Path) -> Result<Vec<WorkspaceFileEntry>, FileError> {
    let mut entries = Vec::new();
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !is_ignored_segment(&name)
        });

    for entry in walker {
        let entry = match entry {
            Ok(value) => value,
            Err(error) => {
                // A read failure at the ROOT (depth 0) means the vault itself is
                // unreadable right now — an iCloud folder not yet materialized, a
                // permission hiccup, a relaunch racing the previous instance.
                // Surface it so the caller can retry, instead of returning an
                // empty list that reads as "no notes". A failure deeper in the
                // tree is one bad file: skip it so a single unreadable note can't
                // abort the whole scan.
                if error.depth() == 0 {
                    return Err(FileError::Message {
                        message: format!("could not read workspace root: {error}"),
                    });
                }
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !path.to_str().is_some_and(workspace_index::is_markdown_path) {
            continue;
        }
        let relative_path = path
            .strip_prefix(root)
            .map_err(|error| FileError::Message {
                message: error.to_string(),
            })?
            .to_string_lossy()
            .replace('\\', "/");
        let metadata = entry.metadata().map_err(|error| FileError::Message {
            message: error.to_string(),
        })?;
        entries.push(WorkspaceFileEntry {
            last_modified_ms: mtime_ms(&metadata)?,
            relative_path,
            size_bytes: metadata.len(),
        });
    }

    entries.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(entries)
}

/// Every directory under `root` (relative paths), so empty folders show in the
/// tree and persist when their last file is removed. Mirrors the file walk's
/// ignore rules; the root itself is excluded.
pub(crate) fn scan_folders(root: &Path) -> Result<Vec<String>, FileError> {
    let mut folders = Vec::new();
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !is_ignored_segment(&name)
        });

    for entry in walker {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        if entry.depth() == 0 || !entry.file_type().is_dir() {
            continue;
        }
        let relative_path = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| FileError::Message {
                message: error.to_string(),
            })?
            .to_string_lossy()
            .replace('\\', "/");
        folders.push(relative_path);
    }

    folders.sort();
    Ok(folders)
}

pub(crate) fn ensure_vault_metadata(
    metadata: &MetadataStore,
    workspace_id: &str,
    root: &Path,
) -> Result<(), FileError> {
    metadata.ensure_vault(workspace_id, &workspace_name_for_root(root), root)?;
    Ok(())
}

/// The content-hash inventory plus the paths whose bytes couldn't be read.
///
/// A `skipped` path was seen on disk by the scan but failed `std::fs::read` —
/// the canonical case is an iCloud-dataless note that can't be materialized
/// on demand (offline, evicted, or removed from iCloud). It is reported, not
/// dropped, so the sync can keep the document's existing metadata row rather
/// than mistaking a temporarily un-downloadable file for a deletion.
pub(crate) struct WorkspaceInventory {
    pub entries: Vec<DocumentInventoryEntry>,
    pub skipped: Vec<String>,
}

pub(crate) fn document_inventory_for_entries(
    root: &Path,
    entries: &[WorkspaceFileEntry],
) -> WorkspaceInventory {
    let mut inventory = Vec::with_capacity(entries.len());
    let mut skipped = Vec::new();
    for entry in entries {
        let absolute = root.join(&entry.relative_path);
        // A dataless iCloud placeholder must be skipped BEFORE the read: with a
        // network available the read doesn't fail, it BLOCKS while macOS
        // downloads the file — a bulk crawl over a big vault wedges for minutes
        //. Nudge the download so a later pass picks the file up.
        if icloud::is_dataless(&absolute) {
            icloud::start_download(&absolute);
            skipped.push(entry.relative_path.clone());
            continue;
        }
        // A file too large to read whole has no history and is not searched,
        // so it needs no content hash: hashing it would hold all of it.
        if too_large_to_hold(&absolute).is_some() {
            skipped.push(entry.relative_path.clone());
            continue;
        }
        // One unreadable file (a permission glitch, a path that vanished
        // mid-scan, an unmaterializable placeholder) must not abort the whole
        // build — skip it and carry on, mirroring the rebuild's content loop.
        let Ok(bytes) = std::fs::read(&absolute) else {
            skipped.push(entry.relative_path.clone());
            continue;
        };
        inventory.push(DocumentInventoryEntry {
            content_hash: db::content_hash_bytes(&bytes),
            last_seen_mtime: entry.last_modified_ms,
            last_seen_size: entry.size_bytes,
            relative_path: entry.relative_path.clone(),
            title: db::title_from_path(&entry.relative_path),
        });
    }
    WorkspaceInventory {
        entries: inventory,
        skipped,
    }
}

fn workspace_name_for_root(root: &Path) -> String {
    root.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| root.to_string_lossy().to_string())
}

/// Directory names hidden from the workspace scan (both the file tree and the
/// folder list): dotfiles/dotdirs (`.git`, `.obsidian`, `.trash`, …) plus common
/// tool/build/cache dirs a notes vault never wants to see. Kept conservative —
/// only names a user is very unlikely to give a real notes folder (so no
/// `build`/`out`/`vendor`, which double as ordinary words).
pub(crate) fn is_ignored_segment(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "node_modules" | "target" | "dist" | "__pycache__" | "venv" | "__MACOSX"
        )
}

pub(crate) fn mtime_ms(metadata: &std::fs::Metadata) -> Result<i64, FileError> {
    let modified = metadata.modified()?;
    let duration = modified
        .duration_since(UNIX_EPOCH)
        .map_err(|error| FileError::Message {
            message: format!("file timestamp is invalid: {error}"),
        })?;
    Ok(duration.as_millis() as i64)
}

pub(crate) fn write_file_atomic(target: &Path, content: impl AsRef<[u8]>) -> Result<(), FileError> {
    let parent = target.parent().ok_or_else(|| FileError::Message {
        message: "file path has no parent".to_owned(),
    })?;
    std::fs::create_dir_all(parent)?;
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let end = format!(".tmp-{nanos}");
    let start = format!(".{file_name}");
    let tmp = parent.join(duplicate::within_name_limit(&start, &end).to_owned() + &end);
    let replaced = write_beside(&tmp, target, content.as_ref()).and_then(|()| std::fs::rename(&tmp, target));
    if let Err(error) = replaced {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.into());
    }
    Ok(())
}

/// Write `tmp`, which is to take the place of `target`, open to the same people
/// as `target` before it holds anything.
fn write_beside(tmp: &Path, target: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(tmp)?;
    #[cfg(unix)]
    if let Ok(metadata) = target.metadata() {
        file.set_permissions(metadata.permissions())?;
    }
    #[cfg(not(unix))]
    let _ = target;
    std::io::Write::write_all(&mut file, content)
}

/// Write whole-file `content` to a workspace file and record a history
/// snapshot of it. The single seam used by document writes that don't carry a
/// fine-grained change list — restore, and applying a reviewed file change.
pub(crate) fn write_and_record(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
    content: &str,
) -> Result<WorkspaceWriteResult, FileError> {
    let result = write_file(registry, workspace_id, relative_path, content, None)?;
    metadata.record_document_written(
        workspace_id,
        relative_path,
        content,
        result.last_modified_ms,
        content.len() as u64,
    )?;
    Ok(result)
}

/// Soft-delete a workspace file: snapshot its content into history (when it's
/// text), move the physical file to the recoverable trash, and mark it deleted
/// in metadata. Never hard-deletes. Shared by the delete command and the
/// review "accept a deletion" path.
///
/// The trash-entry row is recorded *before* the physical move so the retention
/// sweep ([`trash_sweep`]) can never miss a trashed file — an orphan file with
/// no row would leak forever, defeating the growth bound. If the move then
/// fails, the row is rolled back.
pub(crate) fn soft_delete(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
) -> Result<(), FileError> {
    snapshot_before_delete(registry, metadata, workspace_id, relative_path)?;
    let absolute = registry.resolve_workspace_path(workspace_id, relative_path)?;
    let size_bytes = std::fs::metadata(&absolute).map(|m| m.len()).unwrap_or(0) as i64;
    trash_with_entry(metadata, workspace_id, relative_path, &absolute, size_bytes)?;
    metadata.mark_document_deleted(workspace_id, relative_path)?;
    Ok(())
}

/// The note's last content, in history: the recovery path that outlives the
/// physical trash copy once the retention sweep purges it.
fn snapshot_before_delete(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
) -> Result<(), FileError> {
    if let Ok(existing) = read_file(registry, workspace_id, relative_path) {
        metadata.record_document_written(
            workspace_id,
            relative_path,
            &existing.content,
            existing.last_modified_ms,
            existing.content.len() as u64,
        )?;
    }
    Ok(())
}

/// Move a file or folder to the trash, under an entry recorded first so the
/// retention sweep can find it. The entry is dropped if the move fails.
fn trash_with_entry(
    metadata: &MetadataStore,
    workspace_id: &str,
    relative_path: &str,
    absolute: &Path,
    size_bytes: i64,
) -> Result<String, FileError> {
    let trash_root = metadata.trash_root()?;
    let trashed_name = trash::trashed_name_for(absolute);
    let entry_id = metadata.record_trash_entry(workspace_id, relative_path, &trashed_name, size_bytes, db::now_ms())?;
    if let Err(error) = trash::move_to_trash_as(&trash_root, workspace_id, absolute, &trashed_name) {
        let _ = metadata.delete_trash_entry(&entry_id);
        return Err(error);
    }
    Ok(trashed_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    #[cfg(unix)]
    fn saving_over_a_file_keeps_who_may_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let private = root.path().join("private.md");
        std::fs::write(&private, "old").unwrap();
        std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).unwrap();
        write_file_atomic(&private, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&private).unwrap(), "new");
        assert_eq!(std::fs::metadata(&private).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_file_over_the_limit_is_not_read_whole() {
        let dir = tempdir().expect("tempdir");
        let large = dir.path().join("large.md");
        let small = dir.path().join("small.md");
        fs::write(&large, vec![b'a'; LARGEST_WHOLE_FILE as usize + 1]).expect("write");
        fs::write(&small, "text").expect("write");
        assert_eq!(read_at(&large), Err(FileError::TooLarge { size_bytes: LARGEST_WHOLE_FILE + 1 }));
        assert_eq!(read_at(&small).expect("read").content, "text");
    }

    #[test]
    fn a_file_in_another_encoding_is_refused_as_that() {
        let dir = tempdir().expect("tempdir");
        let utf16 = dir.path().join("utf16.md");
        let latin1 = dir.path().join("latin1.md");
        fs::write(&utf16, b"\xff\xfeH\x00i\x00").expect("write");
        fs::write(&latin1, b"caf\xe9").expect("write");
        assert_eq!(read_at(&utf16), Err(FileError::NotUtf8));
        assert_eq!(read_at(&latin1), Err(FileError::NotUtf8));
        assert_eq!(fs::read(&latin1).expect("read"), b"caf\xe9");
        assert_eq!(serde_json::to_string(&FileError::NotUtf8).expect("json"), r#"{"kind":"notUtf8"}"#);
    }

    #[test]
    fn a_file_too_large_tells_the_interface_its_size() {
        let error = FileError::TooLarge { size_bytes: 7 };
        assert_eq!(serde_json::to_string(&error).expect("json"), r#"{"kind":"tooLarge","sizeBytes":7}"#);
    }


    fn registry_with_workspace(root: &Path) -> (WorkspaceRegistry, String) {
        let registry = WorkspaceRegistry::default();
        let list = registry
            .add(root.to_string_lossy().to_string())
            .expect("add");
        let workspace_id = list.workspaces[0].id.clone();
        (registry, workspace_id)
    }

    #[test]
    fn scan_returns_only_markdown_files_and_ignores_dot_dirs() {
        let dir = tempdir().expect("tempdir");
        fs::write(dir.path().join("README.md"), "hello").unwrap();
        fs::create_dir_all(dir.path().join("notes")).unwrap();
        fs::write(dir.path().join("notes/launch.md"), "hi").unwrap();
        fs::write(dir.path().join("notes/plan.markdown"), "hi").unwrap();
        fs::write(dir.path().join("notes/old.MDOWN"), "hi").unwrap();
        fs::write(dir.path().join("x.mkd"), "hi").unwrap();
        fs::write(dir.path().join("plain.txt"), "x").unwrap();
        fs::create_dir_all(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(".git/HEAD"), "ref:").unwrap();
        fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        fs::write(dir.path().join("node_modules/pkg/README.md"), "skip").unwrap();
        fs::create_dir_all(dir.path().join("target/debug")).unwrap();
        fs::write(dir.path().join("target/debug/build.md"), "skip").unwrap();

        let entries = scan_markdown_files(dir.path()).expect("scan");
        let paths: Vec<_> = entries.iter().map(|e| e.relative_path.clone()).collect();
        assert_eq!(
            paths,
            vec!["README.md", "notes/launch.md", "notes/old.MDOWN", "notes/plan.markdown", "x.mkd"]
        );
    }

    #[test]
    fn scan_of_an_unreadable_root_surfaces_an_error() {
        // A vault root we can't read (iCloud not materialized, gone) must surface
        // an error, not an empty list — so the caller retries instead of
        // rendering the vault as "no notes". A single unreadable file deeper in
        // the tree is still skipped; only a root-level failure aborts.
        let dir = tempdir().expect("tempdir");
        let missing = dir.path().join("not-mounted-yet");
        assert!(scan_markdown_files(&missing).is_err());
    }

    #[test]
    fn scan_folders_returns_every_dir_including_empty_and_ignores_tool_dirs() {
        let dir = tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("Talks")).unwrap(); // empty — has no .md
        fs::create_dir_all(dir.path().join("Projects/sub")).unwrap();
        fs::write(dir.path().join("Projects/a.md"), "x").unwrap();
        fs::create_dir_all(dir.path().join(".git")).unwrap();
        fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        fs::create_dir_all(dir.path().join("node_modules")).unwrap();
        fs::create_dir_all(dir.path().join("__pycache__")).unwrap();
        fs::create_dir_all(dir.path().join("venv")).unwrap();

        let folders = scan_folders(dir.path()).expect("scan_folders");
        assert_eq!(folders, vec!["Projects", "Projects/sub", "Talks"]);
    }

    #[test]
    fn document_inventory_skips_an_unreadable_file_but_keeps_the_rest() {
        // A dataless iCloud placeholder (evicted / offline / removed from iCloud)
        // fails `std::fs::read`; it must be reported as skipped, not sink the whole
        // index build alongside its readable neighbours.
        let dir = tempdir().expect("tempdir");
        fs::write(dir.path().join("present.md"), "# Present\n").expect("write present");

        let mut entries = scan_markdown_files(dir.path()).expect("scan one readable markdown file");
        // Splice in an entry whose backing file doesn't exist — the same read
        // error a placeholder yields when iCloud can't materialize it on demand.
        entries.push(WorkspaceFileEntry {
            last_modified_ms: 0,
            relative_path: "dataless.md".to_owned(),
            size_bytes: 345,
        });

        let inventory = document_inventory_for_entries(dir.path(), &entries);
        let indexed: Vec<&str> = inventory
            .entries
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect();
        assert!(indexed.contains(&"present.md"), "readable file still indexed; got {indexed:?}");
        assert!(!indexed.contains(&"dataless.md"), "unreadable file skipped; got {indexed:?}");
        assert_eq!(inventory.skipped, vec!["dataless.md".to_owned()]);
    }

    #[test]
    fn create_folder_makes_an_empty_dir_then_errors_if_it_exists() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());

        create_folder(&registry, &workspace_id, "Talks").expect("create");
        assert!(dir.path().join("Talks").is_dir());
        assert_eq!(fs::read_dir(dir.path().join("Talks")).unwrap().count(), 0);
        assert!(scan_folders(dir.path()).unwrap().contains(&"Talks".to_string()));

        let again = create_folder(&registry, &workspace_id, "Talks");
        assert!(matches!(again, Err(FileError::AlreadyExists { .. })));
    }

    #[test]
    fn read_and_write_round_trip() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("note.md"), "hello").unwrap();

        let content = read_file(&registry, &workspace_id, "note.md").expect("read");
        assert_eq!(content.content, "hello");

        let written = write_file(
            &registry,
            &workspace_id,
            "note.md",
            "updated",
            Some(content.last_modified_ms),
        )
        .expect("write");
        assert!(written.last_modified_ms >= content.last_modified_ms);

        let reread = read_file(&registry, &workspace_id, "note.md").expect("re-read");
        assert_eq!(reread.content, "updated");
    }

    #[test]
    fn write_binary_round_trips_bytes_and_creates_parent_dir() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        // A non-UTF-8 payload (PNG magic + bytes that aren't valid UTF-8)
        // proves this path is genuinely binary, not a disguised text write.
        let bytes = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x00, 0xFF, 0x93, 0x96];

        let result = write_binary_file(&registry, &workspace_id, "images/pic.png", &bytes)
            .expect("write binary");
        assert!(result.last_modified_ms > 0);

        // Parent dir `images/` was created and the bytes survive a round trip.
        let written = fs::read(dir.path().join("images/pic.png")).expect("read back");
        assert_eq!(written, bytes);
    }

    #[test]
    fn write_rejects_conflict_when_disk_is_newer() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("note.md"), "initial").unwrap();
        let initial = read_file(&registry, &workspace_id, "note.md").expect("read");

        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(dir.path().join("note.md"), "changed by another tool").unwrap();

        let result = write_file(
            &registry,
            &workspace_id,
            "note.md",
            "my change",
            Some(initial.last_modified_ms),
        );
        match result {
            Err(FileError::Conflict {
                latest_last_modified_ms,
            }) => {
                assert!(latest_last_modified_ms > initial.last_modified_ms);
            }
            other => panic!("expected conflict, got {other:?}"),
        }
    }

    #[test]
    fn write_without_expected_mtime_overwrites() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());

        write_file(&registry, &workspace_id, "fresh.md", "first", None).expect("write");
        let result =
            write_file(&registry, &workspace_id, "fresh.md", "second", None).expect("overwrite");
        assert!(result.last_modified_ms > 0);
    }

    #[test]
    fn create_rejects_existing_file() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("a.md"), "x").unwrap();

        let result = create_file(&registry, &workspace_id, "a.md", "y");
        assert!(matches!(result, Err(FileError::AlreadyExists { .. })));
    }

    #[test]
    fn rename_rejects_existing_target() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("a.md"), "x").unwrap();
        fs::write(dir.path().join("b.md"), "y").unwrap();

        let result = rename_file(&registry, &workspace_id, "a.md", "b.md");
        assert!(matches!(result, Err(FileError::AlreadyExists { .. })));
    }

    #[test]
    fn rename_moves_into_subdir() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("a.md"), "x").unwrap();

        rename_file(&registry, &workspace_id, "a.md", "notes/a.md").expect("rename");
        assert!(dir.path().join("notes/a.md").exists());
        assert!(!dir.path().join("a.md").exists());
    }

    #[test]
    fn soft_delete_trashes_file_records_history_and_a_trash_entry() {
        let data = tempdir().expect("data");
        let dir = tempdir().expect("workspace");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        let metadata = MetadataStore::default();
        metadata.init_from_dir(data.path()).expect("init metadata");
        ensure_vault_metadata(&metadata, &workspace_id, dir.path()).expect("vault");
        fs::write(dir.path().join("gone.md"), "bye").unwrap();

        soft_delete(&registry, &metadata, &workspace_id, "gone.md").expect("soft delete");

        // The real file left the workspace...
        assert!(!dir.path().join("gone.md").exists());
        // ...is restorable from history...
        assert_eq!(
            metadata
                .list_document_versions(&workspace_id, "gone.md", None, 10)
                .expect("versions")
                .len(),
            1
        );
        // ...and has a trash entry stamped now (so it survives until the
        // retention window elapses), with the physical file in the trash.
        let entries = metadata.expired_trash_entries(i64::MAX).expect("entries");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].original_path, "gone.md");
        let trash_root = metadata.trash_root().expect("trash root");
        let trashed = trash::trashed_path(&trash_root, &workspace_id, &entries[0].trashed_name);
        assert_eq!(fs::read_to_string(&trashed).unwrap(), "bye");
    }

    #[test]
    fn delete_folder_moves_the_whole_subtree_to_trash() {
        let data = tempdir().expect("data");
        let dir = tempdir().expect("workspace");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        let metadata = MetadataStore::default();
        metadata.init_from_dir(data.path()).expect("init metadata");
        ensure_vault_metadata(&metadata, &workspace_id, dir.path()).expect("vault");
        let trash_root = metadata.trash_root().expect("trash root");
        fs::create_dir_all(dir.path().join("Talks/sub")).unwrap();
        fs::write(dir.path().join("Talks/a.md"), "one").unwrap();
        fs::write(dir.path().join("Talks/sub/b.md"), "two").unwrap();

        delete_folder(&registry, &metadata, &workspace_id, "Talks").expect("delete folder");

        // The whole subtree left the workspace...
        assert!(!dir.path().join("Talks").exists());
        // ...and landed in the vault's trash intact (nested file included).
        let vault_trash = trash_root.join(&workspace_id);
        let moved: Vec<_> = fs::read_dir(&vault_trash)
            .expect("read trash")
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(moved.len(), 1);
        assert!(moved[0].is_dir());
        assert_eq!(fs::read_to_string(moved[0].join("a.md")).unwrap(), "one");
        assert_eq!(fs::read_to_string(moved[0].join("sub/b.md")).unwrap(), "two");
    }

    #[test]
    fn delete_folder_keeps_each_note_in_history_and_one_entry_the_sweep_purges() {
        let data = tempdir().expect("data");
        let dir = tempdir().expect("workspace");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        let metadata = MetadataStore::default();
        metadata.init_from_dir(data.path()).expect("init metadata");
        ensure_vault_metadata(&metadata, &workspace_id, dir.path()).expect("vault");
        fs::create_dir_all(dir.path().join("Talks/sub")).unwrap();
        fs::write(dir.path().join("Talks/a.md"), "one").unwrap();
        fs::write(dir.path().join("Talks/sub/b.md"), "two").unwrap();

        delete_folder(&registry, &metadata, &workspace_id, "Talks").expect("delete folder");

        for note in ["Talks/a.md", "Talks/sub/b.md"] {
            let versions = metadata.list_document_versions(&workspace_id, note, None, 10).expect("versions");
            assert_eq!(versions.len(), 1, "{note} has its last content in history");
        }
        let entries = metadata.expired_trash_entries(i64::MAX).expect("entries");
        assert_eq!(entries.len(), 1, "one entry for the folder");
        assert_eq!(entries[0].original_path, "Talks");
        assert_eq!(entries[0].size_bytes, 6);

        let report = crate::files::trash_sweep::sweep_expired_trash(&metadata, i64::MAX, 0).expect("sweep");
        assert_eq!(report.purged, 1);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let trash_root = metadata.trash_root().expect("trash root");
        assert!(!trash::trashed_path(&trash_root, &workspace_id, &entries[0].trashed_name).exists());
    }

    #[test]
    fn rename_changes_only_the_letter_case() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("note.md"), "x").unwrap();

        rename_file(&registry, &workspace_id, "note.md", "Note.md").expect("rename");
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Note.md"]);
    }

    #[test]
    fn rename_still_refuses_another_file_differing_only_in_case() {
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        fs::write(dir.path().join("a.md"), "a").unwrap();
        fs::write(dir.path().join("B.md"), "b").unwrap();

        let result = rename_file(&registry, &workspace_id, "a.md", "b.md");
        assert!(matches!(result, Err(FileError::AlreadyExists { .. })));
        assert_eq!(fs::read_to_string(dir.path().join("B.md")).unwrap(), "b");
    }

    #[test]
    fn delete_folder_rejects_a_file_path() {
        let data = tempdir().expect("data");
        let dir = tempdir().expect("workspace");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        let metadata = MetadataStore::default();
        metadata.init_from_dir(data.path()).expect("init metadata");
        fs::write(dir.path().join("note.md"), "x").unwrap();

        let result = delete_folder(&registry, &metadata, &workspace_id, "note.md");
        assert!(matches!(result, Err(FileError::NotFound { .. })));
        assert!(dir.path().join("note.md").exists()); // the file is untouched
    }

    #[test]
    fn commands_reject_path_traversal() {
        let data = tempdir().expect("data");
        let dir = tempdir().expect("tempdir");
        let (registry, workspace_id) = registry_with_workspace(dir.path());
        let metadata = MetadataStore::default();
        metadata.init_from_dir(data.path()).expect("init metadata");

        assert!(read_file(&registry, &workspace_id, "../escape.md").is_err());
        assert!(write_file(&registry, &workspace_id, "../escape.md", "x", None).is_err());
        assert!(write_binary_file(&registry, &workspace_id, "../escape.png", &[1, 2, 3]).is_err());
        assert!(create_file(&registry, &workspace_id, "../escape.md", "x").is_err());
        assert!(rename_file(&registry, &workspace_id, "a.md", "../escape.md").is_err());
        assert!(soft_delete(&registry, &metadata, &workspace_id, "../escape.md").is_err());
        assert!(delete_folder(&registry, &metadata, &workspace_id, "../escape").is_err());
    }
}

#[cfg(test)]
mod scan_bench {
    use super::scan_markdown_files;
    use std::fs;
    use std::time::Instant;
    use tempfile::tempdir;

    /// Report-only baseline for the performance budget (1k-note walk ≤ 300ms): builds a
    /// 1,000-note vault across 50 folders and times the production walk. The
    /// assert is a generous ceiling so CI noise can't flake it; the printed
    /// number is what PERF.md cites.
    #[test]
    fn walks_a_thousand_note_vault_within_budget() {
        let dir = tempdir().expect("tempdir");
        for folder in 0..50 {
            let sub = dir.path().join(format!("folder-{folder:02}"));
            fs::create_dir(&sub).expect("mkdir");
            for note in 0..20 {
                fs::write(sub.join(format!("note-{note:02}.md")), "# note\n\nbody\n")
                    .expect("write note");
            }
        }

        let started = Instant::now();
        let entries = scan_markdown_files(dir.path()).expect("scan");
        let elapsed = started.elapsed();

        assert_eq!(entries.len(), 1000);
        eprintln!("scan_bench: 1000 notes / 50 dirs in {:?}", elapsed);
        assert!(elapsed.as_millis() < 2000, "walk took {elapsed:?} — investigate");
    }
}
