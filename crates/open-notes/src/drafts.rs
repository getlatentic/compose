//! The text of each note that cannot be saved now, in a folder of the program's
//! own, so a crash does not lose it. The user's folders may be gone or read-only,
//! and nothing is hidden in them.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Between the path of the note and its text: no path has one.
const END_OF_PATH: char = '\0';

#[derive(Debug)]
pub(crate) struct Drafts(PathBuf);

impl Drafts {
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    /// Gives the new file.
    pub(crate) fn keep(&self, note: &Path, text: &str) -> io::Result<PathBuf> {
        let note = note.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(&self.0)?;
        let (draft, mut file) = self.new_file()?;
        let written = write!(file, "{note}{END_OF_PATH}{text}").and_then(|()| file.sync_data());
        written.inspect_err(|_| {
            let _ = fs::remove_file(&draft);
        })?;
        Ok(draft)
    }

    fn new_file(&self) -> io::Result<(PathBuf, fs::File)> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut number = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        loop {
            let draft = self.0.join(number.to_string());
            match options.open(&draft) {
                // Two notes at the same moment.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
                opened => return Ok((draft, opened?)),
            }
        }
    }
}

/// The drafts in `folder` now. Before the notes are opened, these are what the
/// last run left.
pub fn drafts_left(folder: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(folder) {
        Ok(entries) => entries.map(|entry| Ok(entry?.path())).collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Gives `keep` the note and the text of `draft`, unless the note has that text.
/// The draft goes once it is kept.
pub fn take_draft(draft: &Path, keep: impl FnOnce(&Path, &str) -> io::Result<()>) -> io::Result<()> {
    let content = fs::read_to_string(draft)?;
    // One with no end of the path was cut off as it was written.
    if let Some((note, text)) = content.split_once(END_OF_PATH) {
        let note = Path::new(note);
        if !fs::read(note).is_ok_and(|has| has == text.as_bytes()) {
            keep(note, text)?;
        }
    }
    fs::remove_file(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_back_what_the_note_has_not_and_clears_up() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, note) = (dir.path().join("drafts"), dir.path().join("Ìwé.md"));
        assert_eq!(drafts_left(&folder).unwrap(), [""; 0].map(PathBuf::from));
        fs::write(&note, "saved").unwrap();
        let drafts = Drafts::new(folder.clone());
        drafts.keep(&note, "saved").unwrap();
        drafts.keep(&note, "typed\0on").unwrap();
        fs::write(folder.join("1"), "/cut/o").unwrap();
        let mut kept = Vec::new();
        for draft in drafts_left(&folder).unwrap() {
            take_draft(&draft, |note, text| {
                kept.push((note.to_owned(), text.to_owned()));
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(kept, [(note, "typed\0on".to_owned())]);
        assert_eq!(drafts_left(&folder).unwrap().len(), 0);
    }

    #[test]
    fn a_draft_that_could_not_be_kept_stays() {
        let dir = tempfile::tempdir().unwrap();
        let draft = Drafts::new(dir.path().to_owned()).keep(Path::new("/gone/a.md"), "typed").unwrap();
        take_draft(&draft, |_, _| Err(io::ErrorKind::PermissionDenied.into())).unwrap_err();
        assert!(draft.exists());
    }
}
