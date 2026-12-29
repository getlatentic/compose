//! What an agent wrote beside the folders of its run, and not in one of them.

use super::session::ReviewedFolder;
use crate::files::is_ignored_segment;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Moves it into the copy of the first folder, the one of the run's chat, so
/// that it is found with the run's other changes. A run over one folder works in
/// the copy itself, and has no beside.
pub(super) fn take_in(cwd: &Path, folders: &[ReviewedFolder]) -> Result<(), String> {
    let Some(home) = folders.first().filter(|folder| folder.copy != cwd) else {
        return Ok(());
    };
    // Its notes would each look deleted.
    if let Some(gone) = folders.iter().find(|folder| !folder.copy.is_dir()) {
        let name = gone.copy.file_name().unwrap_or_default().to_string_lossy();
        return Err(format!("The assistant renamed or removed the folder “{name}” itself, so none of its changes were kept."));
    }
    // A Mac disk holds "Notes" and "notes" as one folder.
    let lower = |name: Option<&OsStr>| name.unwrap_or_default().to_string_lossy().to_lowercase();
    let names: Vec<String> = folders.iter().map(|folder| lower(folder.copy.file_name())).collect();
    for entry in std::fs::read_dir(cwd).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if is_ignored_segment(&name) || names.contains(&lower(path.file_name())) {
            continue;
        }
        std::fs::rename(&path, free_place(&home.copy, &path))
            .map_err(|error| format!("could not keep {name}, which the assistant wrote: {error}"))?;
    }
    Ok(())
}

/// The name of `path` in `folder`, or with a number where that is taken.
fn free_place(folder: &Path, path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().map(|extension| format!(".{}", extension.to_string_lossy())).unwrap_or_default();
    let mut place = folder.join(path.file_name().unwrap_or_default());
    let mut number = 2;
    while place.symlink_metadata().is_ok() {
        place = folder.join(format!("{stem} {number}{extension}"));
        number += 1;
    }
    place
}
