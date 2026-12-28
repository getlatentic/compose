//! Turning the paths a command was given into the notes it works on.

use std::path::{Path, PathBuf};

use super::note_order::sort_in_tree_order;
use crate::document_kind::DocumentKind;
use crate::files::scan_markdown_files;

/// A note to read: where it is and what the writer calls it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFile {
    pub path: PathBuf,
    pub title: String,
    /// The writer named this note; otherwise it was found in a folder.
    pub named: bool,
}

/// The notes under `folder`, in file-tree order. Folders the app ignores
/// (hidden ones, `node_modules`, …) are ignored here too.
pub fn notes_in_folder(folder: &Path) -> Result<Vec<NoteFile>, String> {
    let entries = scan_markdown_files(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let mut relative: Vec<String> = entries.into_iter().map(|entry| entry.relative_path).collect();
    sort_in_tree_order(&mut relative);
    Ok(relative.into_iter().map(|path| note_file(folder.join(path), false)).collect())
}

/// The notes `inputs` name, in the order given: a folder stands for every note
/// inside it (tree order), a file for itself.
pub fn gather_notes(inputs: &[PathBuf]) -> Result<Vec<NoteFile>, String> {
    let mut notes = Vec::new();
    for input in inputs {
        if input.is_dir() {
            notes.extend(notes_in_folder(input)?);
        } else if input.is_file() && DocumentKind::of(input) == Some(DocumentKind::Markdown) {
            notes.push(note_file(input.clone(), true));
        } else {
            return Err(format!("{} is not a note or a folder of notes", input.display()));
        }
    }
    if notes.is_empty() {
        return Err("there are no notes to combine".to_owned());
    }
    Ok(notes)
}

fn note_file(path: PathBuf, named: bool) -> NoteFile {
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "note".to_owned());
    NoteFile { path, title, named }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn write(root: &Path, relative: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("# {relative}")).unwrap();
    }

    fn titles(notes: &[NoteFile]) -> Vec<&str> {
        notes.iter().map(|note| note.title.as_str()).collect()
    }

    #[test]
    fn a_folder_yields_its_notes_in_tree_order_skipping_hidden_and_other_files() {
        let dir = tempdir().unwrap();
        for file in ["b.md", "a.md", "sub/c.md", ".git/x.md", "image.png"] {
            write(dir.path(), file);
        }
        let notes = notes_in_folder(dir.path()).unwrap();
        assert_eq!(titles(&notes), ["c", "a", "b"]);
    }

    #[test]
    fn inputs_keep_the_order_they_were_given_in() {
        let dir = tempdir().unwrap();
        write(dir.path(), "a.md");
        write(dir.path(), "z.md");
        let inputs = vec![dir.path().join("z.md"), dir.path().join("a.md")];
        assert_eq!(titles(&gather_notes(&inputs).unwrap()), ["z", "a"]);
    }

    #[test]
    fn a_folder_with_no_notes_is_an_error() {
        let dir = tempdir().unwrap();
        assert!(gather_notes(&[dir.path().to_path_buf()]).is_err());
    }

    #[test]
    fn a_path_that_is_not_a_note_is_an_error() {
        let dir = tempdir().unwrap();
        write(dir.path(), "photo.png");
        assert!(gather_notes(&[dir.path().join("photo.png")]).is_err());
        assert!(gather_notes(&[dir.path().join("missing.md")]).is_err());
    }
}
