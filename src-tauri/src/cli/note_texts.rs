//! Reading the notes a command combines, and saying which could not be read.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::gather::NoteFile;
use crate::files::FileError;

#[derive(Debug)]
pub struct NoteText {
    pub note: NoteFile,
    pub markdown: String,
}

/// A note a folder holds that could not be read, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub path: PathBuf,
    pub reason: String,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.path.display(), self.reason)
    }
}

#[derive(Debug)]
pub struct NoteTexts {
    pub texts: Vec<NoteText>,
    pub left_out: Vec<LeftOut>,
}

/// The text of each note, in order. One that cannot be read is left out if it
/// was found in a folder, and is an error if the writer named it.
pub fn read_note_texts(notes: Vec<NoteFile>) -> Result<NoteTexts, String> {
    let mut texts = Vec::with_capacity(notes.len());
    let mut left_out = Vec::new();
    for note in notes {
        match read_text(&note.path) {
            Ok(markdown) => texts.push(NoteText { note, markdown }),
            Err(reason) => {
                let unread = LeftOut { path: note.path, reason };
                if note.named {
                    return Err(unread.to_string());
                }
                left_out.push(unread);
            }
        }
    }
    if texts.is_empty() {
        let reasons: Vec<String> = left_out.iter().map(LeftOut::to_string).collect();
        return Err(format!("none of the notes could be read\n{}", reasons.join("\n")));
    }
    Ok(NoteTexts { texts, left_out })
}

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::InvalidData => FileError::NotUtf8.to_string(),
        _ => error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::gather::gather_notes;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn only_a_note_found_in_a_folder_may_be_left_out() {
        let dir = tempdir().unwrap();
        let latin = dir.path().join("latin.md");
        fs::write(dir.path().join("good.md"), "kept").unwrap();
        fs::write(&latin, b"caf\xe9").unwrap();

        let read = read_note_texts(gather_notes(&[dir.path().to_path_buf()]).unwrap()).unwrap();
        assert_eq!(read.texts.iter().map(|text| text.markdown.as_str()).collect::<Vec<_>>(), ["kept"]);
        assert_eq!(read.left_out, [LeftOut { path: latin.clone(), reason: "the file is not UTF-8 text".to_owned() }]);

        let named = gather_notes(&[dir.path().to_path_buf(), latin]).unwrap();
        assert!(read_note_texts(named).unwrap_err().ends_with("latin.md: the file is not UTF-8 text"));
    }

    #[test]
    fn a_folder_with_nothing_readable_is_an_error_naming_each_note() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), b"\xff").unwrap();
        fs::write(dir.path().join("b.md"), b"\xff").unwrap();
        let error = read_note_texts(gather_notes(&[dir.path().to_path_buf()]).unwrap()).unwrap_err();
        assert!(error.contains("a.md: ") && error.contains("b.md: "), "{error}");
    }
}
