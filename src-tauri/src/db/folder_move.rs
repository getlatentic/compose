//! Document metadata follows a folder that moves: every note under it keeps
//! its id, and with it its history, at the new path.

use rusqlite::params;

use super::{
    now_ms, upsert_document_path_history, validate_relative_metadata_path, validate_storage_id,
    DocumentChange, MetadataStore,
};

/// Bounds of every path under `folder/`, as a range the `current_path` index
/// answers: `/` is followed by `0`, so `folder0` is the first path past them.
fn under_folder(folder: &str) -> (String, String) {
    (format!("{folder}/"), format!("{folder}0"))
}

impl MetadataStore {
    /// Point each live document under `from_folder` at the same place under
    /// `to_folder`, in one transaction, keeping each document's id.
    pub fn rename_folder_documents(
        &self,
        vault_id: &str,
        from_folder: &str,
        to_folder: &str,
    ) -> Result<(), String> {
        validate_storage_id(vault_id, "vault id")?;
        validate_relative_metadata_path(from_folder)?;
        validate_relative_metadata_path(to_folder)?;
        let now = now_ms();
        let mut connection = self.vault_connection(vault_id)?;
        let transaction = connection
            .transaction()
            .map_err(|error| format!("could not start folder move transaction: {error}"))?;
        let (first, past) = under_folder(from_folder);
        let moved: Vec<(String, String)> = transaction
            .prepare(
                "select doc_id, current_path from documents
                 where current_path >= ?1 and current_path < ?2 and deleted_at is null",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(params![first, past], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect()
            })
            .map_err(|error| format!("could not list the folder's documents: {error}"))?;
        let mut renamed = Vec::with_capacity(moved.len());
        for (doc_id, from_path) in moved {
            let to_path = format!("{to_folder}{}", &from_path[from_folder.len()..]);
            transaction
                .execute(
                    "update documents set current_path = ?1, updated_at = ?2 where doc_id = ?3",
                    params![to_path, now, doc_id],
                )
                .and_then(|_| upsert_document_path_history(&transaction, &doc_id, &to_path, now))
                .map_err(|error| format!("could not move document metadata: {error}"))?;
            renamed.push((from_path, to_path));
        }
        transaction
            .commit()
            .map_err(|error| format!("could not commit folder move metadata: {error}"))?;
        for (from, to) in renamed {
            self.notify_documents(vault_id, &DocumentChange::Renamed { from, to });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use tempfile::tempdir;

    fn store() -> (tempfile::TempDir, MetadataStore) {
        let dir = tempdir().expect("temp dir");
        let store = MetadataStore::default();
        store.init_from_dir(dir.path()).expect("init metadata");
        store
            .ensure_vault("vault-1", "Notes", Path::new("/tmp/notes"))
            .expect("ensure vault");
        for path in ["A/one.md", "A/deep/two.md", "AB/three.md", "A.md", "other.md"] {
            store
                .record_document_written("vault-1", path, "# Text", 1, 6)
                .expect("record");
        }
        (dir, store)
    }

    fn live_paths(store: &MetadataStore) -> Vec<String> {
        let connection = store.vault_connection("vault-1").expect("connection");
        let mut statement = connection
            .prepare("select current_path from documents where deleted_at is null order by current_path")
            .expect("prepare");
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query")
            .collect::<Result<Vec<_>, _>>()
            .expect("paths")
    }

    fn doc_id(store: &MetadataStore, path: &str) -> String {
        let connection = store.vault_connection("vault-1").expect("connection");
        connection
            .query_row(
                "select doc_id from documents where current_path = ?1 and deleted_at is null",
                params![path],
                |row| row.get(0),
            )
            .expect("doc id")
    }

    #[test]
    fn moves_every_document_under_the_folder_and_nothing_else() {
        let (_dir, store) = store();
        let one = doc_id(&store, "A/one.md");

        store
            .rename_folder_documents("vault-1", "A", "Archive/A")
            .expect("move");

        assert_eq!(
            live_paths(&store),
            vec!["A.md", "AB/three.md", "Archive/A/deep/two.md", "Archive/A/one.md", "other.md"]
        );
        assert_eq!(doc_id(&store, "Archive/A/one.md"), one);
    }

    #[test]
    fn records_the_new_path_in_the_history() {
        let (_dir, store) = store();
        let one = doc_id(&store, "A/one.md");

        store
            .rename_folder_documents("vault-1", "A", "B")
            .expect("move");

        let connection = store.vault_connection("vault-1").expect("connection");
        let paths: Vec<String> = connection
            .prepare("select path from document_path_history where doc_id = ?1 order by path")
            .expect("prepare")
            .query_map(params![one], |row| row.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("paths");
        assert_eq!(paths, vec!["A/one.md", "B/one.md"]);
    }

    #[test]
    fn refuses_blank_and_parent_paths() {
        let (_dir, store) = store();
        assert!(store.rename_folder_documents("vault-1", "", "B").is_err());
        assert!(store.rename_folder_documents("vault-1", "A", "../B").is_err());
    }
}
