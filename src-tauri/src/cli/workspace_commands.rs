//! `compose workspace`: the folders Compose treats as workspaces, the list the
//! app's sidebar shows. Only the list changes; no note is touched.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::profile::Profile;
use crate::workspace::WorkspaceRecord;

#[derive(Debug, clap::Subcommand)]
pub enum WorkspaceCommand {
    /// Make the starter notes folder (or one you name) and register it.
    Init(crate::cli::init_command::InitArgs),
    /// Search the text of a workspace's notes.
    Search(crate::cli::search_commands::SearchArgs),
    /// Rebuild a workspace's index and say what is in it.
    Index(crate::cli::search_commands::IndexArgs),
    /// List the workspaces; `*` marks the one open in Compose.
    Ls {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Register a folder as a workspace, and make it the one open in Compose.
    Add { folder: PathBuf },
    /// Unregister a workspace, by its folder or id. Its notes stay where they are.
    Rm {
        /// The workspace's folder, or its id from `workspace ls --json`.
        target: String,
    },
}

#[derive(Debug, Serialize)]
struct Row<'a> {
    id: &'a str,
    name: &'a str,
    path: &'a str,
    active: bool,
}

pub fn run(profile: &Profile, command: &WorkspaceCommand) -> Result<String, String> {
    match command {
        WorkspaceCommand::Ls { json } => ls(profile, *json),
        WorkspaceCommand::Add { folder } => add(profile, folder),
        WorkspaceCommand::Rm { target } => rm(profile, target),
        WorkspaceCommand::Init(args) => crate::cli::init_command::init(profile, args),
        WorkspaceCommand::Search(args) => crate::cli::search_commands::search(profile, args),
        WorkspaceCommand::Index(args) => crate::cli::search_commands::index(profile, args),
    }
}

fn ls(profile: &Profile, json: bool) -> Result<String, String> {
    let list = profile.registry.list()?;
    let rows: Vec<Row> = list
        .workspaces
        .iter()
        .map(|workspace| Row {
            id: &workspace.id,
            name: &workspace.name,
            path: &workspace.path,
            active: list.active_workspace_id.as_deref() == Some(workspace.id.as_str()),
        })
        .collect();
    if json {
        return serde_json::to_string_pretty(&rows).map_err(|error| error.to_string());
    }
    Ok(rows
        .iter()
        .map(|row| format!("{} {}\t{}", if row.active { '*' } else { ' ' }, row.name, row.path))
        .collect::<Vec<_>>()
        .join("\n"))
}

fn add(profile: &Profile, folder: &Path) -> Result<String, String> {
    let list = profile.registry.add(folder.to_string_lossy().into_owned())?;
    let added = list
        .active_workspace_id
        .as_deref()
        .and_then(|id| list.workspaces.iter().find(|workspace| workspace.id == id))
        .ok_or("the workspace was not registered")?;
    Ok(format!("{}\t{}", added.name, added.path))
}

fn rm(profile: &Profile, target: &str) -> Result<String, String> {
    let list = profile.registry.list()?;
    let found = find(&list.workspaces, target)?;
    profile.registry.remove(found.id.clone())?;
    Ok(format!("unregistered {}; its notes are untouched", found.path))
}

/// The workspace `target` names: an id, or a folder (compared with links resolved).
fn find<'a>(workspaces: &'a [WorkspaceRecord], target: &str) -> Result<&'a WorkspaceRecord, String> {
    if let Some(by_id) = workspaces.iter().find(|workspace| workspace.id == target) {
        return Ok(by_id);
    }
    let resolved = |path: &str| std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    let wanted = resolved(target);
    workspaces
        .iter()
        .find(|workspace| resolved(&workspace.path) == wanted)
        .ok_or_else(|| format!("{target} is not a registered workspace"))
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::fixture;
    use super::*;

    #[test]
    fn ls_marks_the_open_workspace_and_prints_json() {
        let f = fixture();
        let text = ls(&f.profile, false).unwrap();
        assert!(text.starts_with("* "), "{text}");
        assert!(text.contains(&f.profile.registry.list().unwrap().workspaces[0].path));
        let rows: Vec<serde_json::Value> = serde_json::from_str(&ls(&f.profile, true).unwrap()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["active"], true);
    }

    #[test]
    fn add_registers_a_folder_and_it_survives_reopening_the_profile() {
        let f = fixture();
        let other = tempfile::tempdir().unwrap();
        add(&f.profile, other.path()).unwrap();
        let reopened = Profile::open(&f.profile.dir).unwrap();
        let list = reopened.registry.list().unwrap();
        assert_eq!(list.workspaces.len(), 2);
        let canonical = std::fs::canonicalize(other.path()).unwrap();
        assert_eq!(std::fs::canonicalize(&list.workspaces[1].path).unwrap(), canonical);
    }

    #[test]
    fn adding_a_folder_that_is_not_there_is_refused() {
        let f = fixture();
        assert!(add(&f.profile, &f.workspace.path().join("nope")).is_err());
        assert_eq!(f.profile.registry.list().unwrap().workspaces.len(), 1);
    }

    #[test]
    fn rm_by_folder_or_id_unregisters_and_leaves_the_notes() {
        let f = fixture();
        std::fs::write(f.workspace.path().join("a.md"), "keep").unwrap();
        let id = f.profile.registry.list().unwrap().workspaces[0].id.clone();
        rm(&f.profile, &id).unwrap();
        assert!(f.profile.registry.list().unwrap().workspaces.is_empty());
        assert_eq!(std::fs::read_to_string(f.workspace.path().join("a.md")).unwrap(), "keep");

        add(&f.profile, f.workspace.path()).unwrap();
        rm(&f.profile, &f.workspace.path().to_string_lossy()).unwrap();
        assert!(f.profile.registry.list().unwrap().workspaces.is_empty());
    }

    #[test]
    fn rm_of_something_not_registered_is_refused() {
        let f = fixture();
        let elsewhere = tempfile::tempdir().unwrap();
        assert!(rm(&f.profile, &elsewhere.path().to_string_lossy()).is_err());
        assert_eq!(f.profile.registry.list().unwrap().workspaces.len(), 1);
    }
}
