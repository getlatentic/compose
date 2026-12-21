//! `compose rename`, `mv`, `cp` and `trash`: change notes and folders the way
//! the file tree does. Each goes through the same function the app's command
//! uses, so history, metadata and the trash stay in step.

use std::path::{Path, PathBuf};

use super::profile::{Located, Profile};
use crate::files::duplicate::duplicate;
use crate::files::move_folder::move_folder_and_documents;
use crate::files::new_note::file_stem;
use crate::files::{rename_note, trash_folder, trash_note};

#[derive(Debug, clap::Args)]
pub struct RenameArgs {
    /// The note or folder to rename.
    pub path: PathBuf,
    /// Its new name. A note keeps its extension when the name has none.
    pub name: String,
}

#[derive(Debug, clap::Args)]
pub struct MoveArgs {
    /// The note or folder to move.
    pub path: PathBuf,
    /// The folder to move it into, in the same workspace.
    pub folder: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct CopyArgs {
    /// The note or folder to copy; the copy is made beside it, named `<name> copy`.
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct TrashArgs {
    /// Notes or folders to move to Compose's recoverable trash.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
}

pub fn rename(profile: &Profile, args: &RenameArgs) -> Result<String, String> {
    let source = Item::at(profile, &args.path)?;
    let name = new_name(&source, &args.name)?;
    let to = join(parent_of(&source.located.relative), &name);
    source.relocate(profile, &to)?;
    Ok(source.located.root.join(&to).display().to_string())
}

pub fn move_into(profile: &Profile, args: &MoveArgs) -> Result<String, String> {
    let source = Item::at(profile, &args.path)?;
    let folder = Item::at(profile, &args.folder)?;
    if !folder.is_dir {
        return Err(format!("{} is not a folder", args.folder.display()));
    }
    if folder.located.workspace_id != source.located.workspace_id {
        return Err("a note cannot be moved to another workspace".to_owned());
    }
    let name = source.located.relative.rsplit('/').next().unwrap_or_default();
    let to = join(&folder.located.relative, name);
    source.relocate(profile, &to)?;
    Ok(source.located.root.join(&to).display().to_string())
}

pub fn copy(profile: &Profile, args: &CopyArgs) -> Result<String, String> {
    let source = Item::at(profile, &args.path)?;
    let copy = duplicate(&profile.registry, &source.located.workspace_id, &source.located.relative)
        .map_err(|error| error.to_string())?;
    Ok(source.located.root.join(copy.relative_path).display().to_string())
}

pub fn trash(profile: &Profile, args: &TrashArgs) -> Result<String, String> {
    let items = args.paths.iter().map(|path| Item::at(profile, path)).collect::<Result<Vec<_>, _>>()?;
    let mut lines = Vec::new();
    for (item, path) in items.iter().zip(&args.paths) {
        let Located { workspace_id, relative, .. } = &item.located;
        if relative.is_empty() {
            return Err("a workspace folder cannot be trashed; remove it in the app".to_owned());
        }
        let trashed = if item.is_dir {
            trash_folder(&profile.registry, &profile.metadata, workspace_id, relative).map(drop)
        } else {
            trash_note(&profile.registry, &profile.metadata, workspace_id, relative)
        };
        trashed.map_err(|error| format!("{}: {error}", path.display()))?;
        lines.push(format!("trashed {}", path.display()));
    }
    Ok(lines.join("\n"))
}

/// A note or folder inside a workspace.
struct Item {
    located: Located,
    is_dir: bool,
}

impl Item {
    fn at(profile: &Profile, path: &Path) -> Result<Self, String> {
        let located = profile.locate(path)?;
        let metadata = std::fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self { located, is_dir: metadata.is_dir() })
    }

    /// Put the item at workspace-relative `to`.
    fn relocate(&self, profile: &Profile, to: &str) -> Result<(), String> {
        let Located { workspace_id, relative, .. } = &self.located;
        if relative.is_empty() {
            return Err("a workspace folder cannot be moved or renamed here".to_owned());
        }
        let moved = if self.is_dir {
            move_folder_and_documents(&profile.registry, &profile.metadata, workspace_id, relative, to)
        } else {
            rename_note(&profile.registry, &profile.metadata, workspace_id, relative, to)
        };
        moved.map_err(|error| error.to_string())
    }
}

/// The file name `requested` becomes for `source`: made safe for any file
/// system, a note's extension kept.
fn new_name(source: &Item, requested: &str) -> Result<String, String> {
    let current = source.located.relative.rsplit('/').next().unwrap_or_default();
    if source.is_dir {
        return file_stem(requested).ok_or_else(|| "the name has nothing a file name can use".to_owned());
    }
    let (_, extension) = current.rsplit_once('.').unwrap_or((current, "md"));
    let stem = requested
        .strip_suffix(&format!(".{extension}"))
        .unwrap_or(requested);
    let stem = file_stem(stem).ok_or_else(|| "the name has nothing a file name can use".to_owned())?;
    Ok(format!("{stem}.{extension}"))
}

fn parent_of(relative: &str) -> &str {
    relative.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::{fixture, Fixture};
    use super::*;
    use std::fs;

    fn write(f: &Fixture, relative: &str, text: &str) -> PathBuf {
        let path = f.workspace.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn versions(f: &Fixture, relative: &str) -> usize {
        let id = f.profile.locate(f.workspace.path()).unwrap().workspace_id;
        f.profile.metadata.list_document_versions(&id, relative, None, 10).unwrap().len()
    }

    #[test]
    fn rename_keeps_the_extension_and_the_history() {
        let f = fixture();
        let note = write(&f, "sub/Old.md", "text");
        let renamed = rename(&f.profile, &RenameArgs { path: note.clone(), name: "New: Name".into() }).unwrap();
        assert!(renamed.ends_with("sub/New Name.md"), "{renamed}");
        assert!(!note.exists());
        assert_eq!(fs::read_to_string(&renamed).unwrap(), "text");
        assert_eq!(versions(&f, "sub/New Name.md"), 1);
    }

    #[test]
    fn rename_refuses_to_overwrite() {
        let f = fixture();
        let note = write(&f, "a.md", "mine");
        write(&f, "b.md", "other");
        assert!(rename(&f.profile, &RenameArgs { path: note, name: "b".into() }).is_err());
        assert_eq!(fs::read_to_string(f.workspace.path().join("b.md")).unwrap(), "other");
    }

    #[test]
    fn rename_renames_a_folder_with_its_notes() {
        let f = fixture();
        write(&f, "Old/a.md", "a");
        rename(&f.profile, &RenameArgs { path: f.workspace.path().join("Old"), name: "New".into() }).unwrap();
        assert_eq!(fs::read_to_string(f.workspace.path().join("New/a.md")).unwrap(), "a");
        assert!(!f.workspace.path().join("Old").exists());
    }

    #[test]
    fn mv_puts_a_note_or_a_folder_into_a_folder() {
        let f = fixture();
        let note = write(&f, "a.md", "a");
        write(&f, "Dest/keep.md", "k");
        write(&f, "Src/b.md", "b");
        move_into(&f.profile, &MoveArgs { path: note, folder: f.workspace.path().join("Dest") }).unwrap();
        move_into(&f.profile, &MoveArgs { path: f.workspace.path().join("Src"), folder: f.workspace.path().join("Dest") }).unwrap();
        assert_eq!(fs::read_to_string(f.workspace.path().join("Dest/a.md")).unwrap(), "a");
        assert_eq!(fs::read_to_string(f.workspace.path().join("Dest/Src/b.md")).unwrap(), "b");
    }

    #[test]
    fn mv_refuses_a_folder_into_itself_and_a_target_that_is_not_a_folder() {
        let f = fixture();
        write(&f, "Src/deep/b.md", "b");
        let note = write(&f, "a.md", "a");
        let into_itself = MoveArgs { path: f.workspace.path().join("Src"), folder: f.workspace.path().join("Src/deep") };
        assert!(move_into(&f.profile, &into_itself).is_err());
        let not_a_folder = MoveArgs { path: f.workspace.path().join("Src"), folder: note };
        assert!(move_into(&f.profile, &not_a_folder).is_err());
        assert!(f.workspace.path().join("Src/deep/b.md").exists());
    }

    #[test]
    fn cp_copies_beside_the_original() {
        let f = fixture();
        let note = write(&f, "sub/a.md", "a");
        let copied = copy(&f.profile, &CopyArgs { path: note.clone() }).unwrap();
        assert!(copied.ends_with("sub/a copy.md"), "{copied}");
        assert_eq!(fs::read_to_string(copied).unwrap(), "a");
        assert!(note.exists());
    }

    #[test]
    fn trash_moves_notes_and_folders_out_and_keeps_them_recoverable() {
        let f = fixture();
        let note = write(&f, "gone.md", "bye");
        write(&f, "Dir/x.md", "x");
        let out = trash(&f.profile, &TrashArgs { paths: vec![note.clone(), f.workspace.path().join("Dir")] }).unwrap();
        assert_eq!(out.lines().count(), 2);
        assert!(!note.exists() && !f.workspace.path().join("Dir").exists());
        assert_eq!(versions(&f, "gone.md"), 1, "the text is in history");
        let trash_dir = f.profile.metadata.trash_root().unwrap();
        assert!(walkdir::WalkDir::new(trash_dir).into_iter().flatten().any(|e| e.file_name() == "x.md"));
    }

    #[test]
    fn nothing_is_trashed_when_one_path_is_outside_a_workspace() {
        let f = fixture();
        let note = write(&f, "keep.md", "k");
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().join("o.md");
        fs::write(&outside, "o").unwrap();
        assert!(trash(&f.profile, &TrashArgs { paths: vec![note.clone(), outside] }).is_err());
        assert!(note.exists());
    }

    #[test]
    fn a_workspace_folder_is_not_trashed() {
        let f = fixture();
        assert!(trash(&f.profile, &TrashArgs { paths: vec![f.workspace.path().to_path_buf()] }).is_err());
        assert!(f.workspace.path().exists());
    }
}
