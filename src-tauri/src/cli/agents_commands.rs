//! `compose agents`: the assistants Compose can run — what is installed and
//! signed in, their models, a test run, signing in, local models, and the
//! custom agents a person adds.
//!
//! Each command calls the function behind the window's own command, so both
//! report the same state. An API key is not taken here: typed on a command
//! line it would land in shell history, so it is entered in the app.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ::harness::{InstallCallback, InstallEvent, PullProgress, PullProgressAggregator, Readiness};
use serde::Serialize;

use super::profile::Profile;
use crate::harness::commands::{harness_list, harness_list_models, harness_readiness, harness_verify_runtime, resolve};
use crate::harness::custom::{custom_agent_store, CustomAgentInput, CustomAgentKind};
use crate::harness::custom_commands::{harness_add_custom, harness_remove_custom};
use crate::harness::model_manager::{harness_delete_model, harness_installed_models};
use crate::harness::ollama_runtime::{ollama_installed, ollama_start};
use crate::system::commands::system_readiness;

#[derive(Debug, clap::Subcommand)]
pub enum AgentsCommand {
    /// List the agents and whether each is ready to run.
    Ls {
        /// Also check each agent's stored key (reads the keychain).
        #[arg(long)]
        auth: bool,
        #[arg(long)]
        json: bool,
    },
    /// An agent's models; with --installed, the ones downloaded to this Mac.
    Models {
        agent: String,
        #[arg(long)]
        installed: bool,
        /// Use the agent's stored key to list (reads the keychain).
        #[arg(long)]
        auth: bool,
        #[arg(long)]
        json: bool,
    },
    /// Run a short test through an agent to see that it works end to end.
    Verify { agent: String },
    /// Sign in to an agent that has its own sign-in.
    Login { agent: String },
    /// Add a custom agent: a program that speaks ACP, or an OpenAI-compatible endpoint.
    Add(AddArgs),
    /// Remove a custom agent.
    Rm { agent: String },
    /// Download a local model (Ollama).
    Pull { agent: String, model: String },
    /// Delete a downloaded local model.
    DeleteModel { agent: String, model: String },
    /// Start the local Ollama server.
    StartOllama,
    /// Which local-AI tools are on this Mac.
    Doctor {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, clap::Args)]
pub struct AddArgs {
    /// The name the agent is listed under.
    pub name: String,
    /// A program that speaks the Agent Client Protocol.
    #[arg(long, value_name = "PROGRAM", conflicts_with = "url", required_unless_present = "url")]
    pub acp: Option<String>,
    /// An argument for that program (repeat for several).
    #[arg(long = "arg", requires = "acp", allow_hyphen_values = true)]
    pub args: Vec<String>,
    /// The base URL of an OpenAI-compatible endpoint, such as http://localhost:1234/v1.
    #[arg(long, value_name = "BASE_URL")]
    pub url: Option<String>,
    /// The model the endpoint uses when none is chosen.
    #[arg(long, requires = "url")]
    pub model: Option<String>,
    /// The endpoint needs an API key; enter it in the app.
    #[arg(long, requires = "url")]
    pub needs_key: bool,
}

/// Load the custom agents and tell the credential store where it lives, as the
/// app does at launch. Commands that run or list agents call this first.
pub fn prepare(profile: &Profile) -> Result<(), String> {
    custom_agent_store().init_from_dir(&profile.dir)?;
    crate::harness::credentials::set_config_dir(&profile.dir);
    Ok(())
}

pub fn run(profile: &Profile, command: &AgentsCommand) -> Result<String, String> {
    prepare(profile)?;
    match command {
        AgentsCommand::Ls { auth, json } => ls(*auth, *json),
        AgentsCommand::Models { agent, installed, auth, json } => models(agent, *installed, *auth, *json),
        AgentsCommand::Verify { agent } => verify(agent),
        AgentsCommand::Login { agent } => login(agent),
        AgentsCommand::Add(args) => add(args),
        AgentsCommand::Rm { agent } => remove(agent),
        AgentsCommand::Pull { agent, model } => pull(agent, model),
        AgentsCommand::DeleteModel { agent, model } => {
            harness_delete_model(agent.clone(), model.clone())?;
            Ok(format!("deleted {model}"))
        }
        AgentsCommand::StartOllama => start_ollama(),
        AgentsCommand::Doctor { json } => doctor(*json),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentRow {
    id: String,
    name: String,
    state: &'static str,
    version: Option<String>,
    detail: Option<String>,
    install: Option<String>,
}

fn ls(auth: bool, json: bool) -> Result<String, String> {
    let catalog = harness_list()?;
    let probes: Vec<_> = catalog
        .iter()
        .map(|entry| {
            let id = entry.listing.manifest.id.clone();
            std::thread::spawn(move || harness_readiness(id, Some(auth)))
        })
        .collect();
    let rows: Vec<AgentRow> = catalog
        .iter()
        .zip(probes)
        .map(|(entry, probe)| {
            let readiness = probe.join().map_err(|_| "a readiness check panicked".to_owned()).and_then(|result| result);
            let info = &entry.listing.manifest;
            let install = info.install_hint.as_ref().map(|hint| hint.command.clone().unwrap_or_else(|| hint.url.clone()));
            match readiness {
                Ok(readiness) => AgentRow {
                    id: info.id.clone(),
                    name: info.display_name.clone(),
                    state: state_of(&readiness, auth),
                    version: readiness.version,
                    detail: readiness.error,
                    install,
                },
                Err(error) => AgentRow { id: info.id.clone(), name: info.display_name.clone(), state: "unknown", version: None, detail: Some(error), install },
            }
        })
        .collect();
    if json {
        return serde_json::to_string_pretty(&rows).map_err(|error| error.to_string());
    }
    Ok(rows.iter().map(table_line).collect::<Vec<_>>().join("\n"))
}

/// Without `--auth` the stored key is not looked at, so a key-based agent that
/// is installed cannot be called signed out.
fn state_of(readiness: &Readiness, checked_auth: bool) -> &'static str {
    match (readiness.ready, readiness.installed, readiness.auth_configured, checked_auth) {
        (true, ..) => "ready",
        (false, false, ..) => "not installed",
        (false, true, false, true) => "needs sign-in",
        (false, true, ..) => "installed",
    }
}

fn table_line(row: &AgentRow) -> String {
    let version = row.version.as_deref().unwrap_or("");
    let note = match (row.state, &row.detail, &row.install) {
        ("not installed", _, Some(how)) => format!("  install: {how}"),
        (_, Some(detail), _) if row.state != "ready" => format!("  {}", detail.lines().next().unwrap_or("")),
        _ => String::new(),
    };
    format!("{:<24} {:<22} {:<14} {version}{note}", row.id, row.name, row.state).trim_end().to_owned()
}

fn models(agent: &str, installed: bool, auth: bool, json: bool) -> Result<String, String> {
    if installed {
        let models = harness_installed_models(agent.to_owned())?;
        if json {
            return serde_json::to_string_pretty(&models).map_err(|error| error.to_string());
        }
        return Ok(models
            .iter()
            .map(|model| {
                let detail = [model.parameter_size.as_deref(), model.quantization_level.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
                format!("{:<36} {:>9}  {detail}", model.name, size(model.size)).trim_end().to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let choices = harness_list_models(agent.to_owned(), Some(auth))?;
    if json {
        return serde_json::to_string_pretty(&choices).map_err(|error| error.to_string());
    }
    Ok(choices
        .iter()
        .map(|choice| if choice.label == choice.value { choice.value.clone() } else { format!("{:<36} {}", choice.value, choice.label) })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn verify(agent: &str) -> Result<String, String> {
    let result = harness_verify_runtime(agent.to_owned())?;
    let version = result.version.map(|version| format!(" ({version})")).unwrap_or_default();
    if result.authenticated {
        return Ok(format!("{agent}{version} works{}", result.output_preview.map(|text| format!(": {}", text.trim())).unwrap_or_default()));
    }
    let why = result
        .error_message
        .unwrap_or_else(|| if result.installed { "the test run did not complete".to_owned() } else { "it is not installed".to_owned() });
    Err(format!("{agent}{version} did not pass: {why}"))
}

fn login(agent: &str) -> Result<String, String> {
    let harness = resolve(agent)?;
    let callback: InstallCallback = Arc::new(|event| match event {
        InstallEvent::Step { text } | InstallEvent::Stdout { text } => println!("{text}"),
        InstallEvent::Stderr { text } => eprintln!("{text}"),
        InstallEvent::Done { .. } => {}
    });
    harness.login(callback).map_err(|error| error.to_string())?;
    Ok(format!("{agent}: sign-in finished"))
}

fn add(args: &AddArgs) -> Result<String, String> {
    let record = harness_add_custom(custom_input(args)?)?;
    let key = if args.needs_key { "; enter its key in Compose (Settings, Assistants)" } else { "" };
    Ok(format!("{}{key}", record.id))
}

fn custom_input(args: &AddArgs) -> Result<CustomAgentInput, String> {
    let name = args.name.trim();
    if name.is_empty() {
        return Err("the agent needs a name".to_owned());
    }
    let kind = match (&args.acp, &args.url) {
        (Some(command), None) => CustomAgentKind::Acp { command: command.clone(), args: args.args.clone() },
        (None, Some(base_url)) => CustomAgentKind::OpenAiCompatible {
            base_url: base_url.clone(),
            default_model: args.model.clone(),
            requires_key: args.needs_key,
        },
        _ => return Err("give either --acp or --url".to_owned()),
    };
    Ok(CustomAgentInput { display_name: name.to_owned(), kind })
}

fn remove(agent: &str) -> Result<String, String> {
    harness_remove_custom(agent.to_owned())?;
    Ok(format!("removed {agent}"))
}

fn pull(agent: &str, model: &str) -> Result<String, String> {
    let harness = resolve(agent)?;
    let cancel = AtomicBool::new(false);
    let mut aggregate = PullProgressAggregator::default();
    let mut last_percent = None;
    let mut on_progress = |progress: PullProgress| {
        let percent = aggregate.update(&progress).map(|percent| percent.floor() as u32);
        if percent != last_percent || percent.is_none() {
            match percent {
                Some(percent) => eprintln!("{} {percent}%", progress.status),
                None => eprintln!("{}", progress.status),
            }
            last_percent = percent;
        }
    };
    harness.pull_model(model, &cancel, &mut on_progress).map_err(|error| error.to_string())?;
    Ok(format!("{model} is downloaded"))
}

fn start_ollama() -> Result<String, String> {
    if !ollama_installed() {
        return Err("Ollama is not installed; get it from ollama.com".to_owned());
    }
    ollama_start()?;
    Ok("starting Ollama".to_owned())
}

fn doctor(json: bool) -> Result<String, String> {
    let tools = system_readiness()?;
    if json {
        return serde_json::to_string_pretty(&tools).map_err(|error| error.to_string());
    }
    Ok(tools
        .iter()
        .map(|tool| {
            let state = match (tool.present, tool.version.as_deref()) {
                (true, Some(version)) => format!("installed ({version})"),
                (true, None) => "installed".to_owned(),
                (false, _) => "not installed".to_owned(),
            };
            format!("{:<12} {state}", tool.name)
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn readiness(ready: bool, installed: bool, auth: bool) -> Readiness {
        Readiness { harness_id: "x".into(), ready, installed, version: None, auth_configured: auth, error: None, details: serde_json::Value::Null }
    }

    #[test]
    fn an_agents_state_is_what_was_checked_about_it() {
        assert_eq!(state_of(&readiness(true, true, true), false), "ready");
        assert_eq!(state_of(&readiness(false, false, false), false), "not installed");
        assert_eq!(state_of(&readiness(false, true, false), true), "needs sign-in");
        assert_eq!(state_of(&readiness(false, true, false), false), "installed", "the key was not looked at, so it is not called missing");
    }

    #[test]
    fn a_line_names_how_to_install_a_missing_agent_and_why_another_is_not_ready() {
        let missing = AgentRow { id: "codex".into(), name: "Codex".into(), state: "not installed", version: None, detail: None, install: Some("npm i -g codex".into()) };
        assert!(table_line(&missing).ends_with("install: npm i -g codex"), "{}", table_line(&missing));
        let failing = AgentRow { id: "x".into(), name: "X".into(), state: "installed", version: Some("1.2".into()), detail: Some("unreachable\nmore".into()), install: None };
        let line = table_line(&failing);
        assert!(line.contains("1.2  unreachable") && !line.contains("more"), "{line}");
    }

    #[test]
    fn sizes_are_shown_in_decimal_units() {
        assert_eq!((size(999), size(1_500), size(2_000_000), size(3_400_000_000)), ("999 B".to_owned(), "1.5 KB".to_owned(), "2.0 MB".to_owned(), "3.4 GB".to_owned()));
    }

    fn args(name: &str, acp: Option<&str>, url: Option<&str>) -> AddArgs {
        AddArgs { name: name.into(), acp: acp.map(Into::into), args: vec!["--stdio".into()], url: url.map(Into::into), model: Some("m".into()), needs_key: true }
    }

    #[test]
    fn a_custom_agent_is_an_acp_program_or_an_endpoint_and_has_a_name() {
        match custom_input(&args(" Mine ", Some("agentd"), None)).unwrap() {
            CustomAgentInput { display_name, kind: CustomAgentKind::Acp { command, args } } => {
                assert_eq!((display_name.as_str(), command.as_str(), args), ("Mine", "agentd", vec!["--stdio".to_owned()]));
            }
            _ => panic!("expected an ACP agent"),
        }
        let endpoint = custom_input(&args("Local", None, Some("http://localhost:1234/v1"))).unwrap();
        assert!(matches!(endpoint.kind, CustomAgentKind::OpenAiCompatible { requires_key: true, default_model: Some(_), .. }));
        assert!(custom_input(&args("  ", Some("a"), None)).is_err());
        assert!(custom_input(&args("n", None, None)).is_err());
    }
}
