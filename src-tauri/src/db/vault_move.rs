//! What is kept of a note goes with it to another folder of the user's: its
//! versions and its comments. Each folder has a database of its own.

use rusqlite::{params, Transaction};

use super::{now_ms, validate_relative_metadata_path, validate_storage_id, DocumentChange, MetadataStore};

/// The tables that hold what is kept of a note, and which of their rows are of
/// the notes that move. The columns are named: a database made by an earlier
/// Compose has them in another order.
const KEPT: [(&str, &str, &str); 5] = [
    ("document_revisions", "revision_id, doc_id, parent_revision_id, content_hash, transaction_id, created_at", OF_NOTES),
    ("transactions", "transaction_id, doc_id, origin, base_revision_id, resulting_revision_id, changes_json, inverse_changes_json, created_at", OF_NOTES),
    ("document_snapshots", "snapshot_id, doc_id, revision_id, content_hash, compressed_text, codec, uncompressed_size, created_at", OF_NOTES),
    ("comment_messages", "message_id, thread_id, author_kind, body, created_at", OF_THREADS),
    ("comment_threads", "thread_id, doc_id, status, anchor_json, selected_text, created_at, updated_at, resolved_at", OF_NOTES),
];
const OF_NOTES: &str = "doc_id in (select doc_id from moving)";
const OF_THREADS: &str = "thread_id in (select thread_id from {from}.comment_threads where doc_id in (select doc_id from moving))";

impl MetadataStore {
    /// The note at `from_path`, or each one in the folder there, is at `to_path`
    /// in another folder now.
    pub fn move_documents_between(&self, from_vault: &str, from_path: &str, to_vault: &str, to_path: &str) -> Result<(), String> {
        for vault in [from_vault, to_vault] {
            validate_storage_id(vault, "vault id")?;
        }
        validate_relative_metadata_path(from_path)?;
        validate_relative_metadata_path(to_path)?;
        let failed = |error: rusqlite::Error| format!("could not move what is kept of {from_path}: {error}");

        // Always opened in one order, as two moves the opposite way at once
        // would else each wait for the other's database.
        let (first, second) = if from_vault < to_vault { (from_vault, to_vault) } else { (to_vault, from_vault) };
        let (from, to) = if first == from_vault { ("main", "other") } else { ("other", "main") };
        drop(self.vault_connection(second)?);
        let mut connection = self.vault_connection(first)?;
        connection
            .execute("attach database ?1 as other", params![self.vault_db_path(second)?.to_string_lossy()])
            .map_err(failed)?;
        connection
            .execute_batch("create temp table moving (doc_id text primary key, from_path text not null, to_path text not null);")
            .map_err(failed)?;

        // Two steps, so that a crash between them leaves a copy too many and
        // never one too few: the next scan finds the first folder's are gone.
        let transaction = connection.transaction().map_err(failed)?;
        copy(&transaction, from, to, (from_path, to_path)).map_err(failed)?;
        transaction.commit().map_err(failed)?;
        let transaction = connection.transaction().map_err(failed)?;
        remove(&transaction, from).map_err(failed)?;
        transaction.commit().map_err(failed)?;

        let moved: Vec<(String, String)> = connection
            .prepare("select from_path, to_path from moving")
            .and_then(|mut rows| rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect())
            .map_err(failed)?;
        for (left, came) in moved {
            self.notify_documents(from_vault, &DocumentChange::Deleted(left));
            self.notify_documents(to_vault, &DocumentChange::Written(came));
        }
        Ok(())
    }
}

fn copy(transaction: &Transaction<'_>, from: &str, to: &str, (from_path, to_path): (&str, &str)) -> rusqlite::Result<()> {
    let now = now_ms();
    transaction.execute(
        &format!(
            "insert into moving (doc_id, from_path, to_path)
             select doc_id, current_path, ?2 || substr(current_path, length(?1) + 1) from {from}.documents
             where deleted_at is null and (current_path = ?1 or (current_path >= ?1 || '/' and current_path < ?1 || '0'))"
        ),
        params![from_path, to_path],
    )?;
    // A scan may have met the file at its new place already, as a note it never saw.
    transaction.execute(
        &format!("update {to}.documents set deleted_at = ?1, updated_at = ?1 where deleted_at is null and current_path in (select to_path from moving)"),
        params![now],
    )?;
    transaction.execute(
        &format!(
            "insert or replace into {to}.documents
             (doc_id, current_path, title, content_hash, last_seen_mtime, last_seen_size, created_at, updated_at, deleted_at)
             select doc_id, moving.to_path, title, content_hash, last_seen_mtime, last_seen_size, created_at, ?1, null
             from {from}.documents join moving using (doc_id)"
        ),
        params![now],
    )?;
    transaction.execute(
        &format!(
            "insert or replace into {to}.document_path_history (doc_id, path, first_seen_at, last_seen_at)
             select doc_id, to_path, ?1, ?1 from moving"
        ),
        params![now],
    )?;
    for (table, columns, of_moving) in KEPT {
        let of_moving = of_moving.replace("{from}", from);
        transaction.execute(
            &format!("insert or replace into {to}.{table} ({columns}) select {columns} from {from}.{table} where {of_moving}"),
            [],
        )?;
    }
    Ok(())
}

fn remove(transaction: &Transaction<'_>, from: &str) -> rusqlite::Result<()> {
    for (table, _, of_moving) in KEPT {
        transaction.execute(&format!("delete from {from}.{table} where {}", of_moving.replace("{from}", from)), [])?;
    }
    for table in ["document_path_history", "documents"] {
        transaction.execute(&format!("delete from {from}.{table} where {OF_NOTES}"), [])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{CommentAnchor, WorkspaceCommentThread};
    use std::path::Path;
    use tempfile::{tempdir, TempDir};

    fn store() -> (TempDir, MetadataStore) {
        let dir = tempdir().expect("temp dir");
        let store = MetadataStore::default();
        store.init_from_dir(dir.path()).expect("init metadata");
        for vault in ["a", "b"] {
            store.ensure_vault(vault, vault, Path::new(&format!("/tmp/{vault}"))).expect("ensure vault");
        }
        (dir, store)
    }

    fn write(store: &MetadataStore, vault: &str, path: &str, text: &str) {
        store.record_document_written(vault, path, text, 1, text.len() as u64).expect("record");
    }

    fn comment(id: &str, file_path: &str) -> WorkspaceCommentThread {
        let anchor: CommentAnchor = serde_json::from_value(serde_json::json!({
            "prefix": "", "selectedText": "x", "suffix": "", "resolution": "exact", "range": { "start": 0, "end": 1 }
        }))
        .expect("anchor");
        WorkspaceCommentThread {
            id: id.to_owned(),
            file_path: file_path.to_owned(),
            body: format!("about {id}"),
            status: "open".to_owned(),
            anchor,
            created_at: 1,
            updated_at: 1,
        }
    }

    fn versions(store: &MetadataStore, vault: &str, path: &str) -> usize {
        store.list_document_versions(vault, path, None, 50).expect("versions").len()
    }

    fn comments(store: &MetadataStore, vault: &str) -> Vec<(String, String)> {
        let comments = store.load_comments(vault).expect("comments");
        comments.into_iter().map(|comment| (comment.file_path, comment.body)).collect()
    }

    #[test]
    fn a_note_takes_its_versions_and_comments_with_it_whichever_way_it_goes() {
        for (from, to) in [("a", "b"), ("b", "a")] {
            let (_dir, store) = store();
            write(&store, from, "one.md", "x first");
            write(&store, from, "one.md", "x second");
            write(&store, from, "one.md.bak.md", "x beside");
            store.save_comments(from, vec![comment("c1", "one.md"), comment("c2", "one.md.bak.md")]).expect("comments");

            store.move_documents_between(from, "one.md", to, "Sub/one.md").expect("move");

            assert_eq!((versions(&store, to, "Sub/one.md"), versions(&store, from, "one.md")), (2, 0));
            assert_eq!(comments(&store, to), [("Sub/one.md".to_owned(), "about c1".to_owned())]);
            assert_eq!(comments(&store, from), [("one.md.bak.md".to_owned(), "about c2".to_owned())]);
            assert_eq!(versions(&store, from, "one.md.bak.md"), 1);
        }
    }

    #[test]
    fn a_folder_takes_those_of_every_note_in_it_and_of_none_beside_it() {
        let (_dir, store) = store();
        for path in ["F/one.md", "F/deep/two.md", "FF/three.md", "F.md"] {
            write(&store, "a", path, path);
        }
        store.move_documents_between("a", "F", "b", "Kept/F").expect("move");
        assert_eq!((versions(&store, "b", "Kept/F/one.md"), versions(&store, "b", "Kept/F/deep/two.md")), (1, 1));
        assert_eq!((versions(&store, "a", "FF/three.md"), versions(&store, "a", "F.md")), (1, 1));
    }

    #[test]
    fn a_note_can_go_and_come_back() {
        let (_dir, store) = store();
        write(&store, "a", "one.md", "x first");
        store.move_documents_between("a", "one.md", "b", "one.md").expect("there");
        write(&store, "b", "one.md", "x second");
        store.move_documents_between("b", "one.md", "a", "one.md").expect("back");
        assert_eq!((versions(&store, "a", "one.md"), versions(&store, "b", "one.md")), (2, 0));
    }

    #[test]
    fn a_scan_that_met_the_file_first_does_not_stand_in_the_way() {
        let (_dir, store) = store();
        write(&store, "a", "one.md", "x first");
        write(&store, "a", "one.md", "x second");
        write(&store, "b", "one.md", "x second");
        store.move_documents_between("a", "one.md", "b", "one.md").expect("move");
        assert_eq!(versions(&store, "b", "one.md"), 2);
    }

    #[test]
    fn refuses_blank_and_parent_paths() {
        let (_dir, store) = store();
        assert!(store.move_documents_between("a", "", "b", "x").is_err());
        assert!(store.move_documents_between("a", "x", "b", "../x").is_err());
    }
}
