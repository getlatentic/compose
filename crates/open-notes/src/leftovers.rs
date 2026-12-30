//! What a save leaves beside a note when Compose stops in the middle of it: the
//! text that was to go in, or the one that came out.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::file::BESIDE;

/// A save takes far less. A younger file may belong to one under way in
/// another program that uses this.
const SURELY_LEFT: Duration = Duration::from_secs(60);

/// Takes the leftovers out of `folder`. `keep` gets the note and the text of
/// each that the note does not have, and the file goes once it is kept. Gives
/// whether that is all: `false` when some are too young, or could not be kept.
pub fn take_leftovers(folder: &Path, mut keep: impl FnMut(&Path, &[u8]) -> io::Result<()>) -> io::Result<bool> {
    let mut is_all = true;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Some((note, made)) = entry.file_name().to_str().and_then(|name| origin(folder, name)) else { continue };
        if !entry.file_type()?.is_file() {
            continue;
        }
        // One that cannot be taken does not keep the others from it.
        is_all &= made.elapsed().unwrap_or_default() >= SURELY_LEFT && take(&entry.path(), &note, &mut keep).is_ok();
    }
    Ok(is_all)
}

fn take(left: &Path, note: &Path, keep: &mut impl FnMut(&Path, &[u8]) -> io::Result<()>) -> io::Result<()> {
    let text = fs::read(left)?;
    if !text.is_empty() && !fs::read(note).is_ok_and(|has| has == text) {
        keep(note, &text)?;
    }
    fs::remove_file(left)
}

/// The note a file named `.Plan.md.compose-123` was made for, and when.
fn origin(folder: &Path, name: &str) -> Option<(PathBuf, SystemTime)> {
    let (note, made) = name.strip_prefix('.')?.rsplit_once(BESIDE)?;
    let made = UNIX_EPOCH.checked_add(Duration::from_nanos(made.parse().ok()?))?;
    (!note.is_empty()).then(|| (folder.join(note), made))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_text_the_note_has_not_and_clears_up() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        put("Ìwé.md", "new");
        put(".Ìwé.md.compose-1", "old");
        put(".Ìwé.md.compose-2", "new");
        put(".Ìwé.md.compose-notes", "the user's own");
        put(&format!(".Ìwé.md.compose-{now}"), "being saved");
        let mut kept = Vec::new();
        let is_all = take_leftovers(dir.path(), |note, text| {
            kept.push((note.to_owned(), text.to_owned()));
            Ok(())
        });
        assert!(!is_all.unwrap(), "one is too young");
        assert_eq!(kept, [(dir.path().join("Ìwé.md"), b"old".to_vec())]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn leaves_a_text_that_could_not_be_kept() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join(".a.md.compose-1");
        fs::write(&left, "old").unwrap();
        assert!(!take_leftovers(dir.path(), |_, _| Err(io::ErrorKind::Other.into())).unwrap());
        assert!(left.exists());
    }
}
