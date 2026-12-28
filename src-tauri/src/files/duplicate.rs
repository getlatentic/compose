//! Duplicate a note or a folder beside itself, named as Finder names a copy:
//! `Plan.md` → `Plan copy.md`, then `Plan copy 2.md`, and so on.
//!
//! A name is taken by creating it — a new file or directory that fails when
//! the name exists — so a copy never overwrites what is there, even when
//! another process makes the same name in between.

use super::clone::{clone_new_file, clone_workspace};
use super::{mtime_ms, scan_folders, scan_markdown_files, FileError, WorkspaceFileEntry};
use crate::workspace::WorkspaceRegistry;
use serde::Serialize;
use std::path::Path;
use tauri::State;
use workspace_index::is_markdown_path;

/// The copy, and what the tree gains with it: its notes and its folders.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatedItem {
    pub relative_path: String,
    pub files: Vec<WorkspaceFileEntry>,
    pub folders: Vec<String>,
}

/// How many names are tried before giving up.
const MAX_COPIES: u32 = 10_000;

/// The name of the `n`th copy of `name` (1 for the first). A file keeps its
/// extension last; a name already ending in ` copy` or ` copy N` counts on
/// from the name before it, as Finder does.
pub(crate) fn copy_name(name: &str, is_file: bool, n: u32) -> String {
    let (stem, extension) = if is_file {
        split_extension(name)
    } else {
        (name, "")
    };
    let base = without_copy_suffix(stem);
    if n <= 1 {
        format!("{base} copy{extension}")
    } else {
        format!("{base} copy {n}{extension}")
    }
}

/// `("archive.tar", ".gz")`. A name whose only dot leads it has no extension.
pub(super) fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// `start` cut, between letters, so that it fits in a file name with `rest`.
pub(super) fn within_name_limit<'a>(start: &'a str, rest: &str) -> &'a str {
    const LONGEST_NAME: usize = 255;
    let mut end = start.len().min(LONGEST_NAME.saturating_sub(rest.len()));
    while !start.is_char_boundary(end) {
        end -= 1;
    }
    &start[..end]
}

/// `Plan copy` and `Plan copy 3` → `Plan`; any other name as it is.
fn without_copy_suffix(stem: &str) -> &str {
    let Some((base, suffix)) = stem.rsplit_once(" copy") else {
        return stem;
    };
    let number = suffix.strip_prefix(' ').unwrap_or(suffix);
    let counted = suffix.is_empty()
        || (suffix.starts_with(' ')
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit()));
    if counted && !base.is_empty() {
        base
    } else {
        stem
    }
}

/// Copy `relative_path` — a note, or a folder with everything in it — to the
/// first free copy name beside it.
pub(crate) fn duplicate(
    registry: &WorkspaceRegistry,
    workspace_id: &str,
    relative_path: &str,
) -> Result<DuplicatedItem, FileError> {
    let source = registry.resolve_workspace_path(workspace_id, relative_path)?;
    let kind = std::fs::symlink_metadata(&source)?.file_type();
    if !kind.is_file() && !kind.is_dir() {
        return Err(FileError::from(format!(
            "{relative_path} is not a note or a folder"
        )));
    }
    let relative_path = relative_path.trim().trim_matches('/');
    let (parent, name) = relative_path
        .rsplit_once('/')
        .unwrap_or(("", relative_path));
    for n in 1..=MAX_COPIES {
        let name = copy_name(name, kind.is_file(), n);
        let copy_relative = if parent.is_empty() {
            name
        } else {
            format!("{parent}/{name}")
        };
        let copy = registry.resolve_workspace_path(workspace_id, &copy_relative)?;
        let made = if kind.is_file() {
            clone_new_file(&source, &copy).map(drop)
        } else {
            copy_folder(&source, &copy)
        };
        match made {
            Ok(()) => return describe(&copy, copy_relative),
            Err(FileError::AlreadyExists { .. }) => continue,
            Err(error) => return Err(error),
        }
    }
    Err(FileError::from(format!(
        "{relative_path} has {MAX_COPIES} copies already"
    )))
}

/// Copy a note, or a folder with everything in it, beside itself as
/// `<name> copy`.
#[tauri::command(async)]
pub fn workspace_duplicate(
    workspace_id: String,
    relative_path: String,
    registry: State<'_, WorkspaceRegistry>,
) -> Result<DuplicatedItem, FileError> {
    duplicate(&registry, &workspace_id, &relative_path)
}

/// Make the directory `copy`, then copy `source`'s contents into it. A copy
/// that fails part way is removed rather than left half made.
fn copy_folder(source: &Path, copy: &Path) -> Result<(), FileError> {
    std::fs::create_dir(copy).map_err(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => FileError::AlreadyExists {
            message: error.to_string(),
        },
        _ => error.into(),
    })?;
    clone_workspace(source, copy).map(drop).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(copy);
    })
}

/// The notes and folders the copy at `copy` adds to the tree.
fn describe(copy: &Path, relative_path: String) -> Result<DuplicatedItem, FileError> {
    if copy.is_file() {
        let metadata = std::fs::metadata(copy)?;
        let files = if is_markdown_path(&relative_path) {
            vec![WorkspaceFileEntry {
                last_modified_ms: mtime_ms(&metadata)?,
                relative_path: relative_path.clone(),
                size_bytes: metadata.len(),
            }]
        } else {
            Vec::new()
        };
        return Ok(DuplicatedItem {
            relative_path,
            files,
            folders: Vec::new(),
        });
    }
    let within = |path: String| format!("{relative_path}/{path}");
    let files = scan_markdown_files(copy)?
        .into_iter()
        .map(|entry| WorkspaceFileEntry {
            relative_path: within(entry.relative_path),
            ..entry
        })
        .collect();
    let folders = std::iter::once(relative_path.clone())
        .chain(scan_folders(copy)?.into_iter().map(within))
        .collect();
    Ok(DuplicatedItem {
        relative_path,
        files,
        folders,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    fn workspace() -> (TempDir, WorkspaceRegistry, String) {
        let dir = tempdir().expect("tempdir");
        let registry = WorkspaceRegistry::default();
        let list = registry
            .add(dir.path().to_string_lossy().to_string())
            .expect("add");
        let id = list.workspaces[0].id.clone();
        (dir, registry, id)
    }

    fn write(dir: &TempDir, relative: &str, content: &str) {
        let path = dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn paths(files: &[WorkspaceFileEntry]) -> Vec<&str> {
        files
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect()
    }

    #[test]
    fn reaches_the_front_end_in_camel_case() {
        let item = DuplicatedItem {
            relative_path: "Plan copy.md".into(),
            files: vec![WorkspaceFileEntry {
                last_modified_ms: 1,
                relative_path: "Plan copy.md".into(),
                size_bytes: 2,
            }],
            folders: vec![],
        };
        assert_eq!(
            serde_json::to_value(&item).unwrap(),
            serde_json::json!({
                "relativePath": "Plan copy.md",
                "files": [{ "lastModifiedMs": 1, "relativePath": "Plan copy.md", "sizeBytes": 2 }],
                "folders": [],
            })
        );
    }

    #[test]
    fn copy_names_follow_finder() {
        assert_eq!(copy_name("Plan.md", true, 1), "Plan copy.md");
        assert_eq!(copy_name("Plan.md", true, 2), "Plan copy 2.md");
        assert_eq!(copy_name("Projects", false, 1), "Projects copy");
        assert_eq!(copy_name("Projects", false, 3), "Projects copy 3");
        // A folder's dot is part of its name, not an extension.
        assert_eq!(copy_name("v1.2", false, 1), "v1.2 copy");
        assert_eq!(copy_name("archive.tar.gz", true, 1), "archive.tar copy.gz");
        assert_eq!(copy_name(".env", true, 1), ".env copy");
        assert_eq!(copy_name("README", true, 1), "README copy");
    }

    #[test]
    fn a_copy_of_a_copy_counts_on_from_the_original() {
        assert_eq!(copy_name("Plan copy.md", true, 2), "Plan copy 2.md");
        assert_eq!(copy_name("Plan copy 7.md", true, 1), "Plan copy.md");
        assert_eq!(copy_name("Projects copy 2", false, 3), "Projects copy 3");
        // Only a whole " copy" word is a suffix.
        assert_eq!(copy_name("Photocopy.md", true, 1), "Photocopy copy.md");
        assert_eq!(copy_name("copy.md", true, 1), "copy copy.md");
    }

    #[test]
    fn duplicates_a_note_beside_itself() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/Plan.md", "# Plan\n");

        let copy = duplicate(&registry, &id, "Projects/Plan.md").expect("duplicate");

        assert_eq!(copy.relative_path, "Projects/Plan copy.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("Projects/Plan copy.md")).unwrap(),
            "# Plan\n"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Projects/Plan.md")).unwrap(),
            "# Plan\n"
        );
        assert_eq!(paths(&copy.files), ["Projects/Plan copy.md"]);
        assert_eq!(copy.files[0].size_bytes, 7);
        assert!(copy.folders.is_empty());
    }

    #[test]
    fn the_next_copy_takes_the_next_free_number_and_never_overwrites() {
        let (dir, registry, id) = workspace();
        write(&dir, "Plan.md", "original");
        write(&dir, "Plan copy.md", "first copy, edited");

        let second = duplicate(&registry, &id, "Plan.md").expect("second");
        let third = duplicate(&registry, &id, "Plan copy.md").expect("third");

        assert_eq!(second.relative_path, "Plan copy 2.md");
        assert_eq!(third.relative_path, "Plan copy 3.md");
        assert_eq!(
            fs::read_to_string(dir.path().join("Plan copy.md")).unwrap(),
            "first copy, edited"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Plan copy 2.md")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Plan copy 3.md")).unwrap(),
            "first copy, edited"
        );
    }

    #[test]
    fn duplicates_a_folder_with_everything_in_it() {
        let (dir, registry, id) = workspace();
        write(&dir, "Projects/Plan.md", "plan");
        write(&dir, "Projects/Archive/Old.md", "old");
        write(&dir, "Projects/assets/diagram.png", "png");
        fs::create_dir_all(dir.path().join("Projects/Empty")).unwrap();

        let copy = duplicate(&registry, &id, "Projects").expect("duplicate");

        assert_eq!(copy.relative_path, "Projects copy");
        let root = dir.path().join("Projects copy");
        assert_eq!(fs::read_to_string(root.join("Plan.md")).unwrap(), "plan");
        assert_eq!(
            fs::read_to_string(root.join("Archive/Old.md")).unwrap(),
            "old"
        );
        assert_eq!(
            fs::read_to_string(root.join("assets/diagram.png")).unwrap(),
            "png"
        );
        assert!(root.join("Empty").is_dir());
        assert_eq!(
            paths(&copy.files),
            ["Projects copy/Archive/Old.md", "Projects copy/Plan.md"]
        );
        assert_eq!(
            copy.folders,
            [
                "Projects copy",
                "Projects copy/Archive",
                "Projects copy/Empty",
                "Projects copy/assets"
            ]
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Projects/Plan.md")).unwrap(),
            "plan"
        );
    }

    #[test]
    fn a_folder_copy_leaves_out_what_the_workspace_ignores() {
        let (dir, registry, id) = workspace();
        write(&dir, "Code/notes.md", "n");
        write(&dir, "Code/.git/HEAD", "ref");
        write(&dir, "Code/node_modules/pkg/readme.md", "skip");

        duplicate(&registry, &id, "Code").expect("duplicate");

        assert!(dir.path().join("Code copy/notes.md").is_file());
        assert!(!dir.path().join("Code copy/.git").exists());
        assert!(!dir.path().join("Code copy/node_modules").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_copy_does_not_follow_links_out_of_the_workspace() {
        let (dir, registry, id) = workspace();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("secret.md"), "secret").unwrap();
        write(&dir, "Linked/notes.md", "n");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("Linked/out")).unwrap();

        duplicate(&registry, &id, "Linked").expect("duplicate");

        assert!(!dir.path().join("Linked copy/out").exists());
    }

    #[test]
    fn stays_inside_the_workspace() {
        let (_dir, registry, id) = workspace();
        assert!(duplicate(&registry, &id, "../outside.md").is_err());
        assert!(duplicate(&registry, &id, "").is_err());
    }

    #[test]
    fn a_missing_source_is_not_found() {
        let (_dir, registry, id) = workspace();
        assert!(matches!(
            duplicate(&registry, &id, "Gone.md"),
            Err(FileError::NotFound { .. })
        ));
    }
}
