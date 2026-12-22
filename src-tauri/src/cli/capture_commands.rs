//! `compose capture` and `compose quick-notes`: the app's quick-note window from
//! the command line. A capture is filed at the top of a workspace; a draft is a
//! quick note kept in the window and not filed yet.

use crate::cli::exit::missing;
use std::io::Read;
use std::path::PathBuf;

use serde::Serialize;

use super::profile::Profile;
use super::utc::format_utc;
use crate::capture::notes::{discard_quick_note, images_root};
use crate::capture::{file_capture, save_quick_note, text};
use crate::db::quick_notes::QuickNote;

#[derive(Debug, clap::Args)]
pub struct CaptureArgs {
    /// The text to capture; its first line names the note.
    pub text: Vec<String>,
    /// Read the text from standard input instead.
    #[arg(long, conflicts_with = "text")]
    pub stdin: bool,
    /// File it in the workspace this folder is in, not the one open in Compose.
    #[arg(short, long, value_name = "FOLDER")]
    pub workspace: Option<PathBuf>,
}

#[derive(Debug, clap::Subcommand)]
pub enum QuickNotesCommand {
    /// List the drafts waiting in the quick-note window, newest first.
    Ls {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// File a draft as a note, and delete the draft.
    Save {
        /// The draft's id, or the start of it.
        id: String,
        /// File it in the workspace this folder is in, not the one open in Compose.
        #[arg(short, long, value_name = "FOLDER")]
        workspace: Option<PathBuf>,
    },
    /// Delete a draft without filing it.
    Rm {
        /// The draft's id, or the start of it.
        id: String,
    },
}

pub fn capture_from_args(profile: &Profile, args: &CaptureArgs) -> Result<String, String> {
    let text = if args.stdin {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map_err(|error| format!("could not read standard input: {error}"))?;
        text
    } else {
        args.text.join(" ")
    };
    capture(profile, &text, args.workspace.as_deref())
}

pub fn capture(profile: &Profile, text: &str, workspace: Option<&std::path::Path>) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("nothing to capture: give the text, or --stdin".to_owned());
    }
    let workspace_id = workspace_id(profile, workspace)?;
    let note = file_capture(text, None, workspace_id.as_deref(), &profile.registry, &profile.metadata)?;
    note_path(profile, &note.workspace_id, &note.relative_path)
}

pub fn quick_notes(profile: &Profile, command: &QuickNotesCommand) -> Result<String, String> {
    match command {
        QuickNotesCommand::Ls { json } => ls(profile, *json),
        QuickNotesCommand::Save { id, workspace } => save(profile, id, workspace.as_deref()),
        QuickNotesCommand::Rm { id } => rm(profile, id),
    }
}

#[derive(Debug, Serialize)]
struct Row<'a> {
    id: &'a str,
    title: String,
    updated_at: i64,
    body: &'a str,
}

fn ls(profile: &Profile, json: bool) -> Result<String, String> {
    let drafts = profile.metadata.quick_notes()?;
    let rows: Vec<Row> = drafts
        .iter()
        .map(|draft| Row { id: &draft.id, title: title_of(draft), updated_at: draft.updated_at, body: &draft.body })
        .collect();
    if json {
        return serde_json::to_string_pretty(&rows).map_err(|error| error.to_string());
    }
    Ok(rows
        .iter()
        .map(|row| format!("{}  {}  {}", short(row.id), format_utc(row.updated_at), row.title))
        .collect::<Vec<_>>()
        .join("\n"))
}

fn save(profile: &Profile, id: &str, workspace: Option<&std::path::Path>) -> Result<String, String> {
    let draft = find(profile, id)?;
    let workspace_id = workspace_id(profile, workspace)?;
    let images = images_root(&profile.dir);
    let note = match workspace_id.as_deref() {
        // The shared save files into the open workspace; a chosen one is filed here, the draft deleted after.
        Some(chosen) => {
            let note = file_capture(
                &draft.body,
                Some(&crate::capture::draft_images(&images, &draft.id)),
                Some(chosen),
                &profile.registry,
                &profile.metadata,
            )?;
            profile.metadata.delete_quick_note(&draft.id)?;
            Some(note)
        }
        None => save_quick_note(&draft.id, &draft.body, &images, &profile.registry, &profile.metadata)?,
    };
    let note = note.ok_or("that draft is blank; nothing to file (delete it with `quick-notes rm`)")?;
    note_path(profile, &note.workspace_id, &note.relative_path)
}

fn rm(profile: &Profile, id: &str) -> Result<String, String> {
    let draft = find(profile, id)?;
    discard_quick_note(&draft.id, &images_root(&profile.dir), &profile.metadata)?;
    Ok(format!("deleted draft {}", short(&draft.id)))
}

/// The draft `id` names: its whole id or the start of it, when that is only one.
fn find(profile: &Profile, id: &str) -> Result<QuickNote, String> {
    let mut matching: Vec<QuickNote> =
        profile.metadata.quick_notes()?.into_iter().filter(|draft| !id.is_empty() && draft.id.starts_with(id)).collect();
    match matching.len() {
        0 => Err(missing(format!("no draft starts with {id:?}; `compose draft ls` lists them"))),
        1 => Ok(matching.remove(0)),
        _ => Err(missing(format!("{id:?} starts more than one draft; give more of its id"))),
    }
}

fn workspace_id(profile: &Profile, folder: Option<&std::path::Path>) -> Result<Option<String>, String> {
    folder.map(|folder| profile.locate(folder).map(|located| located.workspace_id)).transpose()
}

fn note_path(profile: &Profile, workspace_id: &str, relative: &str) -> Result<String, String> {
    Ok(profile.registry.workspace_root(workspace_id)?.join(relative).display().to_string())
}

fn title_of(draft: &QuickNote) -> String {
    text::title(&draft.body).unwrap_or_else(|| "(blank)".to_owned())
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::fixture;
    use super::*;
    use std::fs;

    #[test]
    fn a_capture_is_filed_at_the_top_of_the_open_workspace_named_after_its_first_line() {
        let f = fixture();
        let path = capture(&f.profile, "## Book idea\n\nA memoir told in recipes.", None).unwrap();
        assert!(path.ends_with("Book idea.md"), "{path}");
        assert_eq!(fs::read_to_string(f.workspace.path().join("Book idea.md")).unwrap(), "## Book idea\n\nA memoir told in recipes.\n");
    }

    #[test]
    fn a_capture_can_name_the_workspace_by_a_folder_in_it() {
        let f = fixture();
        let other = tempfile::tempdir().unwrap();
        f.profile.registry.add(other.path().to_string_lossy().into_owned()).unwrap();
        // The second workspace is now the open one; ask for the first.
        capture(&f.profile, "Call Ade", Some(f.workspace.path())).unwrap();
        assert!(f.workspace.path().join("Call Ade.md").exists());
        assert!(!other.path().join("Call Ade.md").exists());
    }

    #[test]
    fn a_blank_capture_and_a_folder_outside_every_workspace_are_refused() {
        let f = fixture();
        assert!(capture(&f.profile, "  \n ", None).is_err());
        let elsewhere = tempfile::tempdir().unwrap();
        assert!(capture(&f.profile, "x", Some(elsewhere.path())).is_err());
        assert_eq!(fs::read_dir(f.workspace.path()).unwrap().count(), 0, "nothing was filed");
    }

    fn draft(f: &super::super::profile::fixture::Fixture, id: &str, body: &str) {
        f.profile.metadata.save_quick_note(id, body).unwrap();
    }

    #[test]
    fn drafts_list_newest_first_with_a_title_and_as_json() {
        let f = fixture();
        draft(&f, "aaaaaaaa-1111", "# First\nbody");
        std::thread::sleep(std::time::Duration::from_millis(5));
        draft(&f, "bbbbbbbb-2222", "- [ ] Second");
        let text = ls(&f.profile, false).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("bbbbbbbb") && lines[0].ends_with("Second"), "{text}");
        assert!(lines[1].starts_with("aaaaaaaa") && lines[1].ends_with("First"), "{text}");
        let rows: Vec<serde_json::Value> = serde_json::from_str(&ls(&f.profile, true).unwrap()).unwrap();
        assert_eq!(rows[1]["id"], "aaaaaaaa-1111");
        assert_eq!(rows[1]["body"], "# First\nbody");
    }

    #[test]
    fn saving_a_draft_files_it_and_deletes_it_and_a_prefix_is_enough() {
        let f = fixture();
        draft(&f, "aaaaaaaa-1111", "Idea\nmore");
        let path = save(&f.profile, "aaaa", None).unwrap();
        assert!(path.ends_with("Idea.md"));
        assert!(f.workspace.path().join("Idea.md").exists());
        assert!(f.profile.metadata.quick_notes().unwrap().is_empty());
    }

    #[test]
    fn saving_a_draft_into_a_chosen_workspace_moves_its_images_there() {
        let f = fixture();
        let other = tempfile::tempdir().unwrap();
        f.profile.registry.add(other.path().to_string_lossy().into_owned()).unwrap();
        draft(&f, "cccccccc-3333", "Sketch\n\n![p](images/p.png)");
        let waiting = crate::capture::draft_images(&images_root(&f.profile.dir), "cccccccc-3333");
        fs::create_dir_all(waiting.join("images")).unwrap();
        fs::write(waiting.join("images/p.png"), b"png").unwrap();

        save(&f.profile, "cccc", Some(f.workspace.path())).unwrap();

        assert_eq!(fs::read(f.workspace.path().join("images/p.png")).unwrap(), b"png");
        assert!(!waiting.exists());
        assert!(f.profile.metadata.quick_notes().unwrap().is_empty());
    }

    #[test]
    fn a_blank_draft_is_kept_not_filed() {
        let f = fixture();
        draft(&f, "dddddddd-4444", "   ");
        assert!(save(&f.profile, "dddd", None).is_err());
        assert_eq!(f.profile.metadata.quick_notes().unwrap().len(), 1);
    }

    #[test]
    fn rm_deletes_the_draft_and_its_images() {
        let f = fixture();
        draft(&f, "eeeeeeee-5555", "gone");
        let waiting = crate::capture::draft_images(&images_root(&f.profile.dir), "eeeeeeee-5555");
        fs::create_dir_all(&waiting).unwrap();
        fs::write(waiting.join("x.png"), b"1").unwrap();
        rm(&f.profile, "eeee").unwrap();
        assert!(f.profile.metadata.quick_notes().unwrap().is_empty());
        assert!(!waiting.exists());
    }

    #[test]
    fn an_unknown_or_ambiguous_draft_id_is_refused() {
        let f = fixture();
        draft(&f, "ffff0000-1", "a");
        draft(&f, "ffff0000-2", "b");
        assert!(find(&f.profile, "zzzz").is_err());
        assert!(find(&f.profile, "ffff").is_err());
        assert!(find(&f.profile, "").is_err());
        assert!(find(&f.profile, "ffff0000-2").is_ok());
    }
}
