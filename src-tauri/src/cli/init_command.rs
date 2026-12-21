//! `compose init`: the first-run step of the app's onboarding. Makes the
//! starter notes folder, or one the writer names, and registers it as a
//! workspace so every other command (and the app) can use it.

use std::path::{Path, PathBuf};

use super::profile::Profile;
use crate::files::starter::create_starter_folder;

#[derive(Debug, clap::Args)]
pub struct InitArgs {
    /// The folder to make and register. Default: ~/Compose/notes/My Notes, as the app's first run.
    pub folder: Option<PathBuf>,
}

pub fn init(profile: &Profile, args: &InitArgs) -> Result<String, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    init_in(profile, args.folder.as_deref(), home.as_deref())
}

fn init_in(profile: &Profile, folder: Option<&Path>, home: Option<&Path>) -> Result<String, String> {
    let dir = match folder {
        Some(folder) => {
            std::fs::create_dir_all(folder).map_err(|error| format!("could not create {}: {error}", folder.display()))?;
            folder.to_path_buf()
        }
        None => create_starter_folder(home.ok_or("could not find your home folder")?)?,
    };
    let list = profile.registry.add(dir.to_string_lossy().into_owned())?;
    let registered = list
        .active_workspace_id
        .as_deref()
        .and_then(|id| list.workspaces.iter().find(|workspace| workspace.id == id))
        .ok_or("the workspace was not registered")?;
    Ok(registered.path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn profile() -> (Profile, tempfile::TempDir) {
        let dir = tempdir().unwrap();
        (Profile::open(dir.path()).unwrap(), dir)
    }

    #[test]
    fn with_no_folder_it_makes_the_starter_workspace_under_home_and_registers_it() {
        let (profile, _keep) = profile();
        let home = tempdir().unwrap();
        let path = init_in(&profile, None, Some(home.path())).unwrap();
        let expected = home.path().join("Compose/notes/My Notes");
        assert_eq!(std::fs::canonicalize(&path).unwrap(), std::fs::canonicalize(expected).unwrap());
        assert_eq!(profile.registry.list().unwrap().workspaces.len(), 1);
    }

    #[test]
    fn a_named_folder_is_made_with_its_parents_and_registered() {
        let (profile, _keep) = profile();
        let base = tempdir().unwrap();
        let folder = base.path().join("a/b/Notes");
        init_in(&profile, Some(&folder), None).unwrap();
        assert!(folder.is_dir());
        assert_eq!(profile.registry.list().unwrap().workspaces.len(), 1);
    }

    #[test]
    fn running_it_again_keeps_the_notes_and_registers_the_folder_once() {
        let (profile, _keep) = profile();
        let home = tempdir().unwrap();
        let first = init_in(&profile, None, Some(home.path())).unwrap();
        std::fs::write(Path::new(&first).join("mine.md"), "hi").unwrap();
        init_in(&profile, None, Some(home.path())).unwrap();
        assert_eq!(std::fs::read_to_string(Path::new(&first).join("mine.md")).unwrap(), "hi");
        assert_eq!(profile.registry.list().unwrap().workspaces.len(), 1);
    }

    #[test]
    fn with_no_home_and_no_folder_there_is_nowhere_to_make_it() {
        let (profile, _keep) = profile();
        assert!(init_in(&profile, None, None).is_err());
    }
}
