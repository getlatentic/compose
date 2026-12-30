//! Changing only how the names on a path are spelled: their case or accents.

use super::move_folder::move_folder_and_documents;
use super::{rename_note, FileError};
use crate::db::MetadataStore;
use crate::workspace::WorkspaceRegistry;
use serde::Serialize;

/// A note or folder that has another path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Renamed {
    pub from: String,
    pub to: String,
}

/// The renames, one after the other, that give the file at `from` the spelling of
/// `to`: of each folder it is in that is spelled another way, then its own.
pub(crate) fn respellings(from: &str, to: &str) -> Vec<Renamed> {
    let mut around = String::new();
    let mut renames = Vec::new();
    for (old, new) in from.split('/').zip(to.split('/')) {
        let after = format!("{around}{new}");
        if old != new {
            renames.push(Renamed { from: format!("{around}{old}"), to: after.clone() });
        }
        around = format!("{after}/");
    }
    renames
}

/// Renames the note or folder, and its history and comments with it.
pub(crate) fn respell(
    registry: &WorkspaceRegistry,
    metadata: &MetadataStore,
    workspace_id: &str,
    Renamed { from, to }: &Renamed,
) -> Result<(), FileError> {
    if registry.resolve_workspace_path(workspace_id, from)?.is_dir() {
        move_folder_and_documents(registry, metadata, workspace_id, from, to)
    } else {
        rename_note(registry, metadata, workspace_id, from, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_spelled_another_way_is_one_rename() {
        let renamed = |from: &str, to: &str| Renamed { from: from.to_owned(), to: to.to_owned() };
        assert_eq!(respellings("a/b/c.md", "A/b/C.md"), [renamed("a", "A"), renamed("A/b/c.md", "A/b/C.md")]);
        assert_eq!(respellings("a/b.md", "a/b.md"), []);
    }
}
