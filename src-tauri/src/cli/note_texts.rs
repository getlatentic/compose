//! Reading the notes a command combines, and saying which need a look: ones
//! converted to UTF-8, and ones that could not be read.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::gather::NoteFile;
use crate::files::other_encodings::{self, Decoded};

#[derive(Debug)]
pub struct NoteText {
    pub note: NoteFile,
    pub markdown: String,
}

/// A note, and what the writer should know about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Remark {
    pub path: PathBuf,
    pub reason: String,
}

impl std::fmt::Display for Remark {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.path.display(), self.reason)
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Remarks {
    /// Not UTF-8, so read as another encoding. The note itself is unchanged.
    pub converted: Vec<Remark>,
    /// Found in a folder, but could not be read.
    pub left_out: Vec<Remark>,
}

impl Remarks {
    pub fn lines(&self) -> Vec<String> {
        let converted = self.converted.iter().map(|remark| format!("converted {remark}"));
        let left_out = self.left_out.iter().map(|remark| format!("left out {remark}"));
        converted.chain(left_out).collect()
    }
}

#[derive(Debug)]
pub struct NoteTexts {
    pub texts: Vec<NoteText>,
    pub remarks: Remarks,
}

/// The text of each note, in order. One that cannot be read is left out if it
/// was found in a folder, and is an error if the writer named it.
pub fn read_note_texts(notes: Vec<NoteFile>) -> Result<NoteTexts, String> {
    let mut texts = Vec::with_capacity(notes.len());
    let mut remarks = Remarks::default();
    for note in notes {
        let remark = |reason| Remark { path: note.path.clone(), reason };
        match read_text(&note.path) {
            Ok((markdown, conversion)) => {
                remarks.converted.extend(conversion.map(remark));
                texts.push(NoteText { note, markdown });
            }
            Err(reason) if note.named => return Err(remark(reason).to_string()),
            Err(reason) => remarks.left_out.push(remark(reason)),
        }
    }
    if texts.is_empty() {
        return Err(format!("none of the notes could be read\n{}", remarks.lines().join("\n")));
    }
    Ok(NoteTexts { texts, remarks })
}

/// A file's text, and how it was converted if it is not UTF-8.
fn read_text(path: &Path) -> Result<(String, Option<String>), String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return Ok((text, None)),
        Err(error) => error.into_bytes(),
    };
    let decoded = other_encodings::decode(&bytes).ok_or("the file is not text")?;
    let conversion = conversion(&decoded);
    Ok((decoded.text, Some(conversion)))
}

fn conversion(decoded: &Decoded) -> String {
    let encoding = decoded.encoding;
    if decoded.damaged {
        format!("read as {encoding}; characters that could not be read show as \u{fffd}")
    } else {
        format!("read as {encoding}; check that its letters look right")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::gather::gather_notes;
    use std::fs;
    use tempfile::tempdir;

    const NOT_TEXT: &[u8] = b"\xff\0\0";

    fn read(inputs: &[PathBuf]) -> Result<NoteTexts, String> {
        read_note_texts(gather_notes(inputs).unwrap())
    }

    #[test]
    fn a_note_in_another_encoding_is_converted_with_a_remark_and_not_changed() {
        let dir = tempdir().unwrap();
        let latin = dir.path().join("latin.md");
        fs::write(&latin, b"Le caf\xe9 pr\xe9f\xe9r\xe9").unwrap();

        for input in [dir.path().to_path_buf(), latin.clone()] {
            let read = read(&[input]).unwrap();
            assert_eq!(read.texts[0].markdown, "Le café préféré");
            let [remark] = read.remarks.converted.as_slice() else { panic!("{:?}", read.remarks) };
            assert!(remark.path == latin && remark.reason.contains("windows-1252"), "{remark}");
        }
        assert_eq!(fs::read(&latin).unwrap(), b"Le caf\xe9 pr\xe9f\xe9r\xe9");
    }

    #[test]
    fn only_a_note_found_in_a_folder_may_be_left_out() {
        let dir = tempdir().unwrap();
        let image = dir.path().join("image.md");
        fs::write(dir.path().join("good.md"), "kept").unwrap();
        fs::write(&image, NOT_TEXT).unwrap();

        let found = read(&[dir.path().to_path_buf()]).unwrap();
        assert_eq!(found.texts.iter().map(|text| text.markdown.as_str()).collect::<Vec<_>>(), ["kept"]);
        assert_eq!(found.remarks.left_out, [Remark { path: image.clone(), reason: "the file is not text".to_owned() }]);

        assert!(read(&[dir.path().to_path_buf(), image]).unwrap_err().ends_with("image.md: the file is not text"));
    }

    #[test]
    fn a_folder_with_nothing_readable_is_an_error_naming_each_note() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), NOT_TEXT).unwrap();
        fs::write(dir.path().join("b.md"), NOT_TEXT).unwrap();
        let error = read(&[dir.path().to_path_buf()]).unwrap_err();
        assert!(error.contains("a.md: ") && error.contains("b.md: "), "{error}");
    }
}
