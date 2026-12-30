//! Comments on the notes of a folder, kept in its metadata.

use rusqlite::{params, types::Type, Transaction};
use tauri::{Runtime, State, WebviewWindow};

use super::{CommentAnchor, document_id_for_path, validate_relative_metadata_path, validate_source_range, validate_storage_id, MetadataStore, WorkspaceCommentThread};
use crate::main_windows::{tell_others, News};

impl MetadataStore {
    pub fn load_comments(&self, workspace_id: &str) -> Result<Vec<WorkspaceCommentThread>, String> {
        validate_storage_id(workspace_id, "workspace id")?;
        let connection = self.vault_connection(workspace_id)?;
        let mut statement = connection
            .prepare(
                "select
                   ct.thread_id,
                   d.current_path,
                   coalesce(cm.body, ''),
                   ct.status,
                   ct.anchor_json,
                   ct.created_at,
                   ct.updated_at
                 from comment_threads ct
                 join documents d on d.doc_id = ct.doc_id
                 left join comment_messages cm
                   on cm.thread_id = ct.thread_id and cm.author_kind = 'local_user'
                 where d.deleted_at is null
                 order by ct.created_at asc, ct.thread_id asc",
            )
            .map_err(|error| format!("could not prepare comments query: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                let anchor_json: String = row.get(4)?;
                let anchor =
                    serde_json::from_str::<CommentAnchor>(&anchor_json).map_err(|error| {
                        rusqlite::Error::FromSqlConversionFailure(4, Type::Text, Box::new(error))
                    })?;
                Ok(WorkspaceCommentThread {
                    id: row.get(0)?,
                    file_path: row.get(1)?,
                    body: row.get(2)?,
                    status: row.get(3)?,
                    anchor,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })
            .map_err(|error| format!("could not load comments: {error}"))?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("could not decode comments: {error}"))
    }

    /// Makes these the only comments of the folder.
    pub fn save_comments(
        &self,
        workspace_id: &str,
        comments: Vec<WorkspaceCommentThread>,
    ) -> Result<(), String> {
        validate_storage_id(workspace_id, "workspace id")?;
        let mut connection = self.vault_connection(workspace_id)?;
        let transaction = connection
            .transaction()
            .map_err(|error| format!("could not start metadata transaction: {error}"))?;

        transaction
            .execute(
                "delete from comment_messages
                 where thread_id in (
                   select thread_id from comment_threads
                   where doc_id in (select doc_id from documents)
                 )",
                [],
            )
            .map_err(|error| format!("could not replace comment messages: {error}"))?;
        transaction
            .execute(
                "delete from comment_threads
                 where doc_id in (select doc_id from documents)",
                [],
            )
            .map_err(|error| format!("could not replace comment threads: {error}"))?;

        for comment in &comments {
            insert(&transaction, comment)?;
        }

        transaction
            .commit()
            .map_err(|error| format!("could not commit comments: {error}"))?;
        Ok(())
    }

    /// Saves the comments that changed and takes out those `removed`. The others
    /// stay as they are: another window may have changed them.
    pub fn change_comments(&self, workspace_id: &str, changed: &[WorkspaceCommentThread], removed: &[String]) -> Result<(), String> {
        validate_storage_id(workspace_id, "workspace id")?;
        let mut connection = self.vault_connection(workspace_id)?;
        let transaction = connection
            .transaction()
            .map_err(|error| format!("could not start metadata transaction: {error}"))?;
        for id in changed.iter().map(|comment| &comment.id).chain(removed) {
            for table in ["comment_messages", "comment_threads"] {
                transaction
                    .execute(&format!("delete from {table} where thread_id = ?1"), params![id])
                    .map_err(|error| format!("could not replace a comment: {error}"))?;
            }
        }
        for comment in changed {
            insert(&transaction, comment)?;
        }
        transaction
            .commit()
            .map_err(|error| format!("could not commit comments: {error}"))
    }
}

fn insert(connection: &Transaction<'_>, comment: &WorkspaceCommentThread) -> Result<(), String> {
    validate_comment(comment)?;
    let doc_id = document_id_for_path(connection, &comment.file_path)
        .map_err(|error| format!("could not resolve comment document: {error}"))?
        .ok_or_else(|| {
            format!(
                "{} is not registered in document metadata; scan the workspace before saving comments",
                comment.file_path
            )
        })?;
    let anchor_json = serde_json::to_string(&comment.anchor)
        .map_err(|error| format!("could not encode comment anchor: {error}"))?;
    connection
        .execute(
            "insert into comment_threads
             (thread_id, doc_id, status, anchor_json, selected_text, created_at, updated_at, resolved_at)
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7, null)",
            params![
                comment.id,
                doc_id,
                comment.status,
                anchor_json,
                comment.anchor.selected_text,
                comment.created_at,
                comment.updated_at,
            ],
        )
        .map_err(|error| format!("could not save comment thread: {error}"))?;
    connection
        .execute(
            "insert into comment_messages
             (message_id, thread_id, author_kind, body, created_at)
             values (?1, ?2, 'local_user', ?3, ?4)",
            params![
                format!("{}:local-user", comment.id),
                comment.id,
                comment.body,
                comment.created_at,
            ],
        )
        .map_err(|error| format!("could not save comment message: {error}"))?;
    Ok(())
}

fn validate_comment(comment: &WorkspaceCommentThread) -> Result<(), String> {
    if comment.id.trim().is_empty() {
        return Err("comment id cannot be blank".to_owned());
    }
    validate_relative_metadata_path(&comment.file_path)?;
    if comment.status != "open" && comment.status != "resolved" {
        return Err("comment status is invalid".to_owned());
    }
    validate_source_range(&comment.anchor.range, "comment anchor")?;
    Ok(())
}

#[tauri::command(async)]
pub fn metadata_load_comments(workspace_id: String, store: State<'_, MetadataStore>) -> Result<Vec<WorkspaceCommentThread>, String> {
    store.load_comments(&workspace_id)
}

#[tauri::command(async)]
pub fn metadata_change_comments<R: Runtime>(
    workspace_id: String,
    changed: Vec<WorkspaceCommentThread>,
    removed: Vec<String>,
    window: WebviewWindow<R>,
    store: State<'_, MetadataStore>,
) -> Result<(), String> {
    store.change_comments(&workspace_id, &changed, &removed)?;
    tell_others(&window, News::Comments { workspace_id });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::SourceRange;
    use std::path::Path;

    fn comment(id: &str, body: &str) -> WorkspaceCommentThread {
        WorkspaceCommentThread {
            anchor: CommentAnchor {
                prefix: String::new(),
                range: SourceRange { start: 0, end: 4 },
                resolution: "resolved".to_owned(),
                selected_text: "Text".to_owned(),
                suffix: String::new(),
            },
            body: body.to_owned(),
            created_at: 1,
            file_path: "a.md".to_owned(),
            id: id.to_owned(),
            status: "open".to_owned(),
            updated_at: 1,
        }
    }

    #[test]
    fn a_change_leaves_the_comments_of_another_window() {
        let dir = tempfile::tempdir().expect("data folder");
        let store = MetadataStore::default();
        store.init_from_dir(dir.path()).expect("init");
        store.ensure_vault("vault", "Notes", Path::new("/tmp/vault")).expect("vault");
        store.record_document_written("vault", "a.md", "Text\n", 1, 5).expect("a note");
        store.save_comments("vault", vec![comment("one", "first"), comment("two", "second")]).expect("two");

        // A window that has not heard of "three" changes "one" and takes out "two".
        store.change_comments("vault", &[comment("three", "third")], &[]).expect("another window's");
        store.change_comments("vault", &[comment("one", "first, changed")], &["two".to_owned()]).expect("this one's");

        let mut left: Vec<_> = store.load_comments("vault").expect("load").into_iter().map(|found| (found.id, found.body)).collect();
        left.sort();
        assert_eq!(left, [("one".to_owned(), "first, changed".to_owned()), ("three".to_owned(), "third".to_owned())]);
    }
}
