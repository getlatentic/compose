//! `compose write` and `compose mkdir`: change a note's text and make folders,
//! the way the app saves and creates.

use std::io::Read;
use std::path::PathBuf;

use super::profile::Profile;
use crate::document_kind::DocumentKind;
use crate::files::{create_folder, write_note};

#[derive(Debug, clap::Args)]
pub struct WriteArgs {
    /// The note to write; created, with its folders, when it does not exist.
    pub note: PathBuf,
    /// The text. Default: standard input.
    #[arg(long)]
    pub text: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct MkdirArgs {
    /// The folder to create, inside a workspace.
    pub folder: PathBuf,
}

/// `write`: the note's new text is `--text`, or else standard input.
pub fn write(profile: &Profile, args: &WriteArgs) -> Result<String, String> {
    if let Some(text) = &args.text {
        return write_text(profile, args, text);
    }
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).map_err(|error| format!("could not read standard input: {error}"))?;
    write_text(profile, args, &text)
}

pub(super) fn write_text(profile: &Profile, args: &WriteArgs, text: &str) -> Result<String, String> {
    if DocumentKind::of(&args.note) != Some(DocumentKind::Markdown) {
        return Err(format!("{} is not a Markdown note", args.note.display()));
    }
    if args.note.is_dir() {
        return Err(format!("{} is a folder", args.note.display()));
    }
    let located = profile.locate(&args.note)?;
    write_note(&profile.registry, &profile.metadata, &located.workspace_id, &located.relative, text)
        .map_err(|error| error.to_string())?;
    Ok(located.root.join(&located.relative).display().to_string())
}

pub fn mkdir(profile: &Profile, args: &MkdirArgs) -> Result<String, String> {
    let located = profile.locate(&args.folder)?;
    create_folder(&profile.registry, &located.workspace_id, &located.relative).map_err(|error| error.to_string())?;
    Ok(located.root.join(&located.relative).display().to_string())
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::fixture;
    use super::*;
    use std::fs;

    fn write_args(f: &super::super::profile::fixture::Fixture, name: &str) -> WriteArgs {
        WriteArgs { note: f.workspace.path().join(name), text: None }
    }

    #[test]
    fn write_replaces_the_text_and_keeps_the_old_text_in_history() {
        let f = fixture();
        let path = f.workspace.path().join("a.md");
        fs::write(&path, "old").unwrap();
        write_text(&f.profile, &write_args(&f, "a.md"), "new text").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new text");
        let id = f.profile.locate(&path).unwrap().workspace_id;
        let versions = f.profile.metadata.list_document_versions(&id, "a.md", None, 10).unwrap();
        assert!(!versions.is_empty());
    }

    #[test]
    fn write_creates_a_missing_note_and_its_folders() {
        let f = fixture();
        fs::create_dir(f.workspace.path().join("sub")).unwrap();
        write_text(&f.profile, &write_args(&f, "sub/new.md"), "hi").unwrap();
        assert_eq!(fs::read_to_string(f.workspace.path().join("sub/new.md")).unwrap(), "hi");
        write_text(&f.profile, &write_args(&f, "made/deep/x.md"), "deep").unwrap();
        assert_eq!(fs::read_to_string(f.workspace.path().join("made/deep/x.md")).unwrap(), "deep");
    }

    #[test]
    fn write_refuses_other_files_folders_and_paths_outside_a_workspace() {
        let f = fixture();
        fs::create_dir(f.workspace.path().join("dir.md")).unwrap();
        assert!(write_text(&f.profile, &write_args(&f, "photo.png"), "x").is_err());
        assert!(write_text(&f.profile, &write_args(&f, "dir.md"), "x").is_err());
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = WriteArgs { note: elsewhere.path().join("o.md"), text: None };
        assert!(write_text(&f.profile, &outside, "x").is_err());
        assert!(!elsewhere.path().join("o.md").exists());
    }

    #[test]
    fn mkdir_makes_nested_folders_and_refuses_an_existing_one() {
        let f = fixture();
        let folder = f.workspace.path().join("A/B");
        mkdir(&f.profile, &MkdirArgs { folder: folder.clone() }).unwrap();
        assert!(folder.is_dir());
        assert!(mkdir(&f.profile, &MkdirArgs { folder }).is_err());
    }
}
