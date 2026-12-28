//! The search cache: each note's text and grams in a SQLite file of its own,
//! brought up to date by reading only the notes whose files changed. It is
//! derived from the notes, so it can be deleted at any time.

use super::grams;
use crate::db;
use crate::files::other_encodings::read_text;
use crate::files::{icloud, WorkspaceFileEntry, LARGEST_WHOLE_FILE};
use rusqlite::{params, Connection, TransactionBehavior};
use std::collections::HashMap;
use std::fs::Metadata;
use std::io::ErrorKind;
use std::path::Path;
use workspace_index::title_from_markdown;

/// Changes when the tables or what goes in them do; an older cache is rebuilt.
const SCHEMA_VERSION: i64 = 2;

/// Note text held in memory before it is written out.
const BATCH_BYTES: u64 = 4 * 1024 * 1024;

/// What tells one version of a file from another without reading it. The
/// change time catches a write that puts the modified time back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    size: i64,
    modified_ns: i64,
    changed_ns: i64,
    inode: i64,
}

impl Stamp {
    #[cfg(unix)]
    fn of(metadata: &Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        let nanos = |seconds: i64, rest: i64| seconds.saturating_mul(1_000_000_000).saturating_add(rest);
        Self {
            size: metadata.len() as i64,
            modified_ns: nanos(metadata.mtime(), metadata.mtime_nsec()),
            changed_ns: nanos(metadata.ctime(), metadata.ctime_nsec()),
            inode: metadata.ino() as i64,
        }
    }

    #[cfg(not(unix))]
    fn of(metadata: &Metadata) -> Self {
        let modified = metadata.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
        let modified_ns = modified.map_or(0, |since| since.as_nanos() as i64);
        Self { size: metadata.len() as i64, modified_ns, changed_ns: 0, inode: 0 }
    }
}

/// The stamp of every cached note, by path.
pub(super) type Stamps = HashMap<String, Stamp>;

/// A note whose file is not what the cache holds.
struct Stale {
    path: String,
    stamp: Stamp,
}

/// What a file holds for search. A file too large to hold, or not text, is
/// remembered as such so it is not read again until it changes.
type Text = Option<String>;

/// Open the cache at `file`, making or remaking its tables as needed.
pub(super) fn open(file: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open(file)?;
    connection.execute_batch("pragma busy_timeout = 5000; pragma journal_mode = wal; pragma synchronous = normal;")?;
    prepare(connection)
}

/// A cache that lasts as long as the connection, for when the file cannot be
/// used.
pub(super) fn open_in_memory() -> rusqlite::Result<Connection> {
    prepare(Connection::open_in_memory()?)
}

fn prepare(mut connection: Connection) -> rusqlite::Result<Connection> {
    connection.set_transaction_behavior(TransactionBehavior::Immediate);
    let version = |connection: &Connection| connection.query_row("pragma user_version", [], |row| row.get::<_, i64>(0));
    if version(&connection)? == SCHEMA_VERSION {
        return Ok(connection);
    }
    let transaction = connection.transaction()?;
    if version(&transaction)? != SCHEMA_VERSION {
        transaction.execute_batch(
            "drop table if exists notes;
             drop table if exists grams;
             create table notes (
               id integer primary key,
               path text not null unique,
               size integer not null,
               modified_ns integer not null,
               changed_ns integer not null,
               inode integer not null,
               title text,
               content text
             );
             create virtual table grams using fts5(
               pieces, content='', contentless_delete=1, detail=none, tokenize=\"ascii tokenchars '_-'\"
             );",
        )?;
        transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    transaction.commit()?;
    Ok(connection)
}

/// Bring the cache in line with `entries`, the notes now under `root`. Returns
/// how many files were read.
///
/// `known` is [`stamps`] as they were before `entries` were listed: a note
/// another search caches after that is then never mistaken for a deleted one.
pub(super) fn refresh(
    connection: &mut Connection,
    mut known: Stamps,
    root: &Path,
    entries: &[WorkspaceFileEntry],
) -> rusqlite::Result<usize> {
    let mut stale = Vec::new();
    for entry in entries {
        let absolute = root.join(&entry.relative_path);
        let Ok(metadata) = std::fs::metadata(&absolute) else { continue };
        if is_evicted(&absolute, &metadata) {
            icloud::start_download(&absolute);
            continue;
        }
        let stamp = Stamp::of(&metadata);
        if known.remove(&entry.relative_path) != Some(stamp) {
            stale.push(Stale { path: entry.relative_path.clone(), stamp });
        }
    }
    // What is left in `known` is no longer there to be searched.
    remove(connection, known.into_keys())?;
    read_and_store(connection, root, &stale)
}

/// An iCloud placeholder, whose read would block on a download.
fn is_evicted(absolute: &Path, metadata: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        icloud::dataless_shape(metadata.len(), metadata.blocks()) && icloud::is_dataless(absolute)
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        icloud::is_dataless(absolute)
    }
}

pub(super) fn stamps(connection: &Connection) -> rusqlite::Result<Stamps> {
    let mut statement = connection.prepare("select path, size, modified_ns, changed_ns, inode from notes")?;
    let rows = statement.query_map([], |row| {
        let stamp = Stamp { size: row.get(1)?, modified_ns: row.get(2)?, changed_ns: row.get(3)?, inode: row.get(4)? };
        Ok((row.get(0)?, stamp))
    })?;
    rows.collect()
}

fn read_and_store(connection: &mut Connection, root: &Path, stale: &[Stale]) -> rusqlite::Result<usize> {
    let mut read = 0;
    let mut batch = Vec::new();
    let mut held = 0;
    for note in stale {
        let size = note.stamp.size as u64;
        let text = if size > LARGEST_WHOLE_FILE {
            None
        } else {
            read += 1;
            match read_text(&root.join(&note.path)) {
                Ok(read) => Some(read.text),
                Err(error) if error.kind() == ErrorKind::InvalidData => None,
                // Perhaps readable next time: leave it out and ask again then.
                Err(error) => {
                    eprintln!("search cache: could not read {}: {error}", note.path);
                    remove(connection, [note.path.clone()])?;
                    continue;
                }
            }
        };
        held += text.as_ref().map_or(0, |text| text.len() as u64);
        batch.push((note, text));
        if held >= BATCH_BYTES {
            store(connection, &batch)?;
            batch.clear();
            held = 0;
        }
    }
    store(connection, &batch)?;
    Ok(read)
}

fn store(connection: &mut Connection, batch: &[(&Stale, Text)]) -> rusqlite::Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    // Cut into grams before taking the write lock.
    let rows: Vec<_> = batch
        .iter()
        .map(|(note, text)| {
            let indexed = text.as_deref().map(|text| {
                let title = title_from_markdown(text)
                    .or_else(|| db::title_from_path(&note.path))
                    .unwrap_or_else(|| note.path.clone());
                let grams = grams::of_note([&title, &note.path, text]);
                (title, grams)
            });
            (note, text, indexed)
        })
        .collect();
    let transaction = connection.transaction()?;
    for (note, text, indexed) in rows {
        delete(&transaction, &note.path)?;
        let stamp = note.stamp;
        let title = indexed.as_ref().map(|(title, _)| title);
        transaction.prepare_cached(
            "insert into notes (path, size, modified_ns, changed_ns, inode, title, content)
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?
        .execute(params![note.path, stamp.size, stamp.modified_ns, stamp.changed_ns, stamp.inode, title, text])?;
        if let Some((_, grams)) = &indexed {
            let id = transaction.last_insert_rowid();
            transaction.prepare_cached("insert into grams (rowid, pieces) values (?1, ?2)")?.execute(params![id, grams])?;
        }
    }
    transaction.commit()
}

fn remove(connection: &mut Connection, paths: impl IntoIterator<Item = String>) -> rusqlite::Result<()> {
    let mut paths = paths.into_iter().peekable();
    if paths.peek().is_none() {
        return Ok(());
    }
    let transaction = connection.transaction()?;
    for path in paths {
        delete(&transaction, &path)?;
    }
    transaction.commit()
}

fn delete(connection: &Connection, path: &str) -> rusqlite::Result<()> {
    connection.prepare_cached("delete from grams where rowid = (select id from notes where path = ?1)")?.execute([path])?;
    connection.prepare_cached("delete from notes where path = ?1")?.execute([path])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::scan_markdown_files;

    #[test]
    fn a_note_cached_by_another_search_meanwhile_is_not_removed() {
        let workspace = tempfile::tempdir().unwrap();
        let mut connection = open_in_memory().unwrap();
        let known = stamps(&connection).unwrap();
        let listed = scan_markdown_files(workspace.path()).unwrap();

        std::fs::write(workspace.path().join("new.md"), "text").unwrap();
        let other_known = stamps(&connection).unwrap();
        let other_listed = scan_markdown_files(workspace.path()).unwrap();
        refresh(&mut connection, other_known, workspace.path(), &other_listed).unwrap();

        refresh(&mut connection, known, workspace.path(), &listed).unwrap();
        assert!(stamps(&connection).unwrap().contains_key("new.md"));
    }
}
