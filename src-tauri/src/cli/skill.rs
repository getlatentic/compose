//! `compose skill`: a short guide for coding agents, and the skill file that
//! tells Claude Code and Codex to read it. The file only points at the guide,
//! so the guide an agent reads is always the installed version's.

use std::path::{Path, PathBuf};

use clap::{Subcommand, ValueEnum};

const GUIDE: &str = include_str!("skill_guide.md");

const SKILL: &str = "---
name: compose
description: Read, search, write, comment on and export the Markdown notes in the user's Compose workspaces with the `compose` command.
---

<!-- written by compose skill setup -->
Run `compose skill show` and follow what it prints.
";
const MARKER: &str = "written by compose skill setup";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Agent {
    Claude,
    Codex,
}

impl Agent {
    fn home_dir(self) -> &'static str {
        match self {
            Agent::Claude => ".claude",
            Agent::Codex => ".codex",
        }
    }

    fn file(self, home: &Path) -> PathBuf {
        home.join(self.home_dir()).join("skills/compose/SKILL.md")
    }
}

#[derive(Debug, Subcommand)]
pub enum SkillCommand {
    /// Print the guide for agents.
    Show,
    /// Give Claude Code and Codex a skill that reads the guide.
    Setup {
        /// Which agents. Default: those installed for you.
        #[arg(long, value_enum, value_delimiter = ',')]
        agent: Vec<Agent>,
    },
    /// Say which agents have the skill.
    Status,
    /// Take out the skill that setup wrote.
    Remove,
}

pub fn run(command: &SkillCommand) -> Result<String, String> {
    if let SkillCommand::Show = command {
        return Ok(GUIDE.trim_end().to_owned());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("could not find your home folder")?;
    run_in(command, &home)
}

fn run_in(command: &SkillCommand, home: &Path) -> Result<String, String> {
    let all = [Agent::Claude, Agent::Codex];
    let lines: Result<Vec<String>, String> = match command {
        SkillCommand::Show => return Ok(GUIDE.to_owned()),
        SkillCommand::Setup { agent } if agent.is_empty() => {
            all.into_iter().filter(|a| home.join(a.home_dir()).is_dir()).map(|a| setup(a, home)).collect()
        }
        SkillCommand::Setup { agent } => agent.iter().map(|&a| setup(a, home)).collect(),
        SkillCommand::Status => all.into_iter().map(|a| Ok(status(a, home))).collect(),
        SkillCommand::Remove => all.into_iter().filter(|&a| ours(a, home)).map(|a| remove(a, home)).collect(),
    };
    let lines = lines?;
    Ok(if lines.is_empty() { "nothing to do".to_owned() } else { lines.join("\n") })
}

fn ours(agent: Agent, home: &Path) -> bool {
    std::fs::read_to_string(agent.file(home)).is_ok_and(|text| text.contains(MARKER))
}

fn status(agent: Agent, home: &Path) -> String {
    let file = agent.file(home);
    let state = match (ours(agent, home), file.exists()) {
        (true, _) => "installed",
        (false, true) => "has its own compose skill",
        (false, false) => "not installed",
    };
    format!("{}\t{state}\t{}", agent.home_dir().trim_start_matches('.'), file.display())
}

/// Write the skill, leaving a `compose` skill someone else wrote alone.
fn setup(agent: Agent, home: &Path) -> Result<String, String> {
    let file = agent.file(home);
    if file.exists() && !ours(agent, home) {
        return Err(format!("{} is not Compose's; move it away first", file.display()));
    }
    let folder = file.parent().expect("a skill file has a folder");
    std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, SKILL)).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(format!("wrote {}", file.display()))
}

fn remove(agent: Agent, home: &Path) -> Result<String, String> {
    let file = agent.file(home);
    std::fs::remove_file(&file).map_err(|error| format!("{}: {error}", file.display()))?;
    if let Some(folder) = file.parent() {
        // Only goes when empty.
        let _ = std::fs::remove_dir(folder);
    }
    Ok(format!("removed {}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_is_small_and_points_down_to_more() {
        assert!(GUIDE.len() < 3000, "{} bytes", GUIDE.len());
        assert!(["compose api list", "compose api describe", "compose help"].iter().all(|c| GUIDE.contains(c)));
    }

    #[test]
    fn setup_writes_for_installed_agents_and_remove_takes_only_its_own() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join(".claude")).unwrap();
        run_in(&SkillCommand::Setup { agent: Vec::new() }, home.path()).unwrap();
        assert!(ours(Agent::Claude, home.path()) && !Agent::Codex.file(home.path()).exists());

        let theirs = Agent::Codex.file(home.path());
        std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        std::fs::write(&theirs, "mine").unwrap();
        assert!(run_in(&SkillCommand::Setup { agent: vec![Agent::Codex] }, home.path()).is_err());
        run_in(&SkillCommand::Remove, home.path()).unwrap();
        assert!(!Agent::Claude.file(home.path()).exists());
        assert_eq!(std::fs::read_to_string(theirs).unwrap(), "mine");
    }
}
