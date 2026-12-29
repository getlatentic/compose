//! The folders one run's tools reach, and the names an agent uses in them.
//!
//! Where a run is over several folders, every path an agent gives or gets
//! starts with the folder's name, as it does in the folder the agent works in.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::ToolHost;
use crate::cli::profile::Profile;
use crate::workspace::sanitize_relative_path;

/// What one run's tools work on.
pub struct ToolScope {
    pub host: ToolHost,
    /// One, or several that each have a name.
    pub folders: Vec<ToolFolder>,
}

pub struct ToolFolder {
    /// What the agent calls it; empty where it is the only one.
    pub name: String,
    pub workspace_id: String,
    /// The user's own folder.
    pub root: PathBuf,
    /// Where the agent works on it: the root, or its copy in a review run.
    pub view: PathBuf,
}

impl ToolScope {
    pub(super) fn profile(&self) -> Result<Profile, String> {
        Profile::open(&self.host.profile_dir)
    }

    /// The folder `path` is in, and the path there.
    pub(super) fn find<'a>(&self, path: &'a str) -> Result<(&ToolFolder, &'a str), String> {
        let path = path.trim();
        if let [only] = self.folders.as_slice() {
            return Ok((only, path));
        }
        let (name, rest) = path.split_once('/').unwrap_or((path, ""));
        let folder = self.folders.iter().find(|folder| folder.name == name);
        folder.map(|folder| (folder, rest)).ok_or_else(|| {
            let names: Vec<&str> = self.folders.iter().map(|folder| folder.name.as_str()).collect();
            format!("start the path with the folder it is in: {}", names.join(", "))
        })
    }

    /// The part of the notes `path` names: one folder and a path there, or every
    /// folder for no path.
    pub(super) fn part<'a>(&self, path: Option<&'a str>) -> Result<Vec<(&ToolFolder, &'a str)>, String> {
        match path.map(str::trim).filter(|path| !path.is_empty() && *path != ".") {
            Some(path) => Ok(vec![self.find(path)?]),
            None => Ok(self.folders.iter().map(|folder| (folder, "")).collect()),
        }
    }
}

impl ToolFolder {
    /// `relative` as the agent names it.
    pub(super) fn named(&self, relative: &str) -> String {
        if self.name.is_empty() { relative.to_owned() } else { format!("{}/{relative}", self.name) }
    }

    /// The JSON rows a command printed, with the path in `key` as the agent
    /// names it.
    pub(super) fn rows(&self, printed: &str, key: &str) -> Result<Vec<Value>, String> {
        let mut rows: Vec<Value> = serde_json::from_str(printed).map_err(|error| error.to_string())?;
        for path in rows.iter_mut().filter_map(|row| row.get_mut(key)) {
            if let Some(relative) = path.as_str() {
                *path = self.named(relative).into();
            }
        }
        Ok(rows)
    }
}

/// `relative` under `base`; an empty name is `base` itself. Nothing outside it
/// can be named, through `..`, a full path or a link.
pub(super) fn within(base: &Path, relative: &str) -> Result<PathBuf, String> {
    let relative = relative.trim().trim_matches('/');
    if relative.is_empty() || relative == "." {
        return Ok(base.to_path_buf());
    }
    let path = base.join(sanitize_relative_path(relative)?);
    let outside = |path: &Path| path.canonicalize().ok().zip(base.canonicalize().ok()).is_some_and(|(p, b)| !p.starts_with(b));
    if outside(&path) {
        return Err(format!("{relative} is outside the workspace"));
    }
    Ok(path)
}
