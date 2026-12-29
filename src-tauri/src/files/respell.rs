//! Changing only how the names on a path are spelled: their case or accents.

use super::FileError;
use crate::db::MetadataStore;
use crate::workspace::WorkspaceRegistry;

/// Gives the file at `from` the spelling of `to`, with the folders it is in, and
/// its history and comments with it. Both lead to the same file on this disk.
pub(crate) fn respell(registry: &WorkspaceRegistry, metadata: &MetadataStore, workspace_id: &str, from: &str, to: &str) -> Result<(), FileError> {
    let root = registry.workspace_root(workspace_id)?;
    let names: Vec<(&str, &str)> = from.split('/').zip(to.split('/')).collect();
    let mut around = String::new();
    for (at, (old, new)) in names.iter().enumerate() {
        let (before, after) = (format!("{around}{old}"), format!("{around}{new}"));
        if old != new {
            std::fs::rename(root.join(&before), root.join(&after))?;
            if at + 1 == names.len() {
                metadata.rename_document(workspace_id, &before, &after)?;
            } else {
                metadata.rename_folder_documents(workspace_id, &before, &after)?;
            }
        }
        around = format!("{after}/");
    }
    Ok(())
}
