//! The folders one run covers, and where each is in the run's sandbox.
//!
//! A run over one folder works in a copy of it. One over several works in a
//! folder that holds a copy of each under its name, so every agent sees the
//! same thing, whether or not it can be given a second folder.

use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunFolder {
    pub workspace_id: String,
    /// What the agent calls it; empty for a run over one folder.
    pub name: String,
}

impl RunFolder {
    pub fn alone(workspace_id: &str) -> Self {
        Self { workspace_id: workspace_id.to_owned(), name: String::new() }
    }

    /// The folders of a run in `workspace_id`: that one, or the `several` a
    /// request names, with it first.
    pub fn of_run(workspace_id: &str, several: &[RunFolder]) -> Result<Vec<Self>, String> {
        if several.is_empty() {
            return Ok(vec![Self::alone(workspace_id)]);
        }
        let mut names = HashSet::new();
        for folder in several {
            // A Mac disk holds "Notes" and "notes" as one folder.
            if !is_folder_name(&folder.name) || !names.insert(folder.name.to_lowercase()) {
                return Err(format!("a run cannot name a folder {:?}", folder.name));
            }
        }
        let (own, others): (Vec<_>, Vec<_>) = several.iter().cloned().partition(|folder| folder.workspace_id == workspace_id);
        if own.is_empty() {
            return Err("a run covers the folder of its chat".to_owned());
        }
        Ok([own, others].concat())
    }

    /// Where the folder's copy is in the run's sandbox.
    pub fn in_sandbox(&self, sandbox: &Path) -> PathBuf {
        if self.name.is_empty() { sandbox.to_path_buf() } else { sandbox.join(&self.name) }
    }
}

fn is_folder_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(only)), None) if only == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: &str, name: &str) -> RunFolder {
        RunFolder { workspace_id: id.to_owned(), name: name.to_owned() }
    }

    #[test]
    fn one_folder_is_the_sandbox_and_several_are_in_it_by_name() {
        let alone = RunFolder::of_run("a", &[]).unwrap();
        assert_eq!(alone[0].in_sandbox(Path::new("/run")), Path::new("/run"));
        let both = RunFolder::of_run("a", &[folder("a", "Thesis"), folder("b", "Reading notes")]).unwrap();
        let from_b = RunFolder::of_run("b", &both).unwrap();
        assert_eq!(from_b[0].workspace_id, "b");
        assert_eq!(both[1].in_sandbox(Path::new("/run")), Path::new("/run/Reading notes"));
    }

    #[test]
    fn a_name_that_leaves_the_sandbox_or_is_used_twice_is_refused() {
        for bad in ["", "..", ".", "a/b", "/etc", "a/", "THESIS"] {
            assert!(RunFolder::of_run("a", &[folder("a", "Thesis"), folder("b", bad)]).is_err(), "{bad:?}");
        }
        assert!(RunFolder::of_run("c", &[folder("a", "Thesis"), folder("b", "Notes")]).is_err());
    }
}
