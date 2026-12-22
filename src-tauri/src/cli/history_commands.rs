//! `compose versions` and `compose restore`: a note's saved history.

use std::path::PathBuf;

use super::profile::Profile;
use super::utc::format_utc;
use crate::files::{list_versions, restore_version};

#[derive(Debug, clap::Args)]
pub struct VersionsArgs {
    pub note: PathBuf,
    /// How many versions to list, newest first.
    #[arg(short, long, default_value_t = 50)]
    pub limit: u32,
    /// Print one JSON array instead of one line per version.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, clap::Args)]
pub struct RestoreArgs {
    pub note: PathBuf,
    /// A revision id from `compose versions`.
    pub revision: String,
}

pub fn versions(profile: &Profile, args: &VersionsArgs) -> Result<String, String> {
    let located = profile.locate(&args.note)?;
    let versions = list_versions(&profile.registry, &profile.metadata, &located.workspace_id, &located.relative, args.limit)
        .map_err(|error| error.to_string())?;
    if args.json {
        return serde_json::to_string_pretty(&versions).map_err(|error| error.to_string());
    }
    let lines: Vec<String> = versions
        .iter()
        .map(|version| {
            let current = if version.is_current { "  current" } else { "" };
            format!("{}  {} UTC  {} B{current}", version.revision_id, format_utc(version.created_at), version.size_bytes)
        })
        .collect();
    Ok(lines.join("\n"))
}

/// Write the chosen version back. The text it replaces is saved to history
/// first, so a restore can be undone with another restore.
pub fn restore(profile: &Profile, args: &RestoreArgs) -> Result<String, String> {
    let located = profile.locate(&args.note)?;
    restore_version(&profile.registry, &profile.metadata, &located.workspace_id, &located.relative, &args.revision)
        .map_err(|error| error.to_string())?;
    Ok(located.root.join(&located.relative).display().to_string())
}

#[cfg(test)]
mod tests {
    use super::super::profile::fixture::fixture;
    use super::super::write_commands::{write_text, WriteArgs};
    use super::*;
    use std::fs;

    #[test]
    fn versions_lists_history_and_restore_brings_a_version_back() {
        let f = fixture();
        let path = f.workspace.path().join("a.md");
        fs::write(&path, "first").unwrap();
        let args = WriteArgs { note: path.clone(), text: None };
        write_text(&f.profile, &args, "first").unwrap();
        write_text(&f.profile, &args, "second").unwrap();

        let listed = versions(&f.profile, &VersionsArgs { note: path.clone(), limit: 10, json: true }).unwrap();
        let rows: Vec<serde_json::Value> = serde_json::from_str(&listed).unwrap();
        assert_eq!(rows.len(), 2, "{listed}");
        let first_id = rows.iter().find(|row| row["sizeBytes"] == 5).unwrap()["revisionId"].as_str().unwrap().to_owned();

        restore(&f.profile, &RestoreArgs { note: path.clone(), revision: first_id }).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");

        let text = versions(&f.profile, &VersionsArgs { note: path, limit: 10, json: false }).unwrap();
        assert!(text.contains(" UTC ") && text.contains("current"), "{text}");
    }

    #[test]
    fn restore_of_an_unknown_revision_changes_nothing() {
        let f = fixture();
        let path = f.workspace.path().join("a.md");
        fs::write(&path, "keep").unwrap();
        assert!(restore(&f.profile, &RestoreArgs { note: path.clone(), revision: "nope".into() }).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "keep");
    }
}
