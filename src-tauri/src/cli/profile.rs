//! Compose's own state — the workspace list and the metadata store — opened
//! without the app, so a command changes notes exactly as the app does: version
//! history follows a rename, a deleted note goes to Compose's recoverable trash.

use crate::db::pending_move::Unbegun;
use crate::cli::exit::missing;
use std::path::{Path, PathBuf};

use crate::db::MetadataStore;
use crate::workspace::WorkspaceRegistry;

pub struct Profile {
    /// Compose's data folder; the app keeps unsaved quick-note images under it.
    pub dir: PathBuf,
    pub registry: WorkspaceRegistry,
    pub metadata: MetadataStore,
}

/// A path inside a registered workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub workspace_id: String,
    /// Workspace-relative, forward slashes; empty for the workspace folder.
    pub relative: String,
    pub root: PathBuf,
}

impl Profile {
    /// The profile of the Compose this binary belongs to.
    pub fn open_default() -> Result<Self, String> {
        let dir = crate::app_identity::profile_dir().ok_or_else(|| "this platform has no Compose profile".to_owned())?;
        Self::open(&dir)
    }

    pub fn open(dir: &Path) -> Result<Self, String> {
        let profile = Self { dir: dir.to_owned(), registry: WorkspaceRegistry::default(), metadata: MetadataStore::default() };
        profile.registry.init_from_dir(dir)?;
        profile.metadata.init_from_dir(dir)?;
        profile.metadata.end_moved(Unbegun::Keep)?;
        Ok(profile)
    }

    /// The workspace `path` is in, and where in it. `path` itself need not
    /// exist (a rename's destination), but its folder must.
    pub fn locate(&self, path: &Path) -> Result<Located, String> {
        let absolute = resolve(path)?;
        let workspaces = self.registry.list()?.workspaces;
        let found = workspaces
            .iter()
            .filter_map(|workspace| {
                let root = std::fs::canonicalize(&workspace.path).ok()?;
                let relative = absolute.strip_prefix(&root).ok()?.to_path_buf();
                Some((workspace.id.clone(), root, relative))
            })
            .max_by_key(|(_, root, _)| root.components().count());
        let (workspace_id, root, relative) =
            found.ok_or_else(|| missing(format!("{} is not in a Compose workspace; add its folder in the app first", path.display())))?;
        let relative = relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        Ok(Located { workspace_id, relative, root })
    }
}

/// `path` made absolute with symlinks resolved. The part of it that does not
/// exist yet (a folder about to be made, a rename's destination) is resolved
/// through the nearest folder that does.
fn resolve(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut unmade = Vec::new();
    let mut existing = absolute.as_path();
    loop {
        if let Ok(found) = std::fs::canonicalize(existing) {
            return Ok(unmade.iter().rev().fold(found, |resolved, name| resolved.join(name)));
        }
        let (Some(name), Some(parent)) = (existing.file_name(), existing.parent()) else {
            return Err(missing(format!("{} does not exist", path.display())));
        };
        unmade.push(name);
        existing = parent;
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use tempfile::{tempdir, TempDir};

    /// A throwaway profile with one workspace folder registered in it.
    pub struct Fixture {
        pub profile: Profile,
        pub workspace: TempDir,
        pub _profile_dir: TempDir,
    }

    pub fn fixture() -> Fixture {
        let profile_dir = tempdir().unwrap();
        let workspace = tempdir().unwrap();
        let profile = Profile::open(profile_dir.path()).unwrap();
        profile.registry.add(workspace.path().to_string_lossy().into_owned()).unwrap();
        Fixture { profile, workspace, _profile_dir: profile_dir }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::fixture;

    #[test]
    fn a_path_in_a_workspace_is_found_with_its_relative_path() {
        let f = fixture();
        std::fs::create_dir(f.workspace.path().join("sub")).unwrap();
        std::fs::write(f.workspace.path().join("sub/a.md"), "x").unwrap();
        let located = f.profile.locate(&f.workspace.path().join("sub/a.md")).unwrap();
        assert_eq!(located.relative, "sub/a.md");
        assert_eq!(f.profile.locate(f.workspace.path()).unwrap().relative, "");
    }

    #[test]
    fn a_path_that_does_not_exist_yet_is_found_through_its_folder() {
        let f = fixture();
        let located = f.profile.locate(&f.workspace.path().join("new.md")).unwrap();
        assert_eq!(located.relative, "new.md");
    }

    #[test]
    fn a_path_outside_every_workspace_is_refused() {
        let f = fixture();
        let elsewhere = tempfile::tempdir().unwrap();
        assert!(f.profile.locate(elsewhere.path()).is_err());
    }
}
