//! `compose api`: an index of every method, one method in full, and a way to
//! call it with JSON. A caller reads only as far down as it needs.

mod methods;
mod params;

pub use methods::{find, Method, Returns, METHODS, RESOURCES};

use clap::{CommandFactory, Subcommand};
use serde_json::{json, Map, Value};

use super::Cli;

#[derive(Debug, Subcommand)]
pub enum ApiCommand {
    /// The methods there are, or one resource's.
    List {
        resource: Option<String>,
    },
    /// One method: what it does, its parameters as JSON Schema, and an example.
    Describe { method: String },
    /// Run a method with JSON parameters (`-` reads them from standard input).
    Call {
        method: String,
        #[arg(default_value = "{}")]
        params: String,
    },
}

/// The methods a person has a shorter command for.
const SHORT: [(&str, &str); 6] = [
    ("note.ls", "ls"),
    ("note.read", "read"),
    ("note.new", "new"),
    ("note.export", "export"),
    ("workspace.search", "search"),
    ("chat.ask", "ask"),
];

/// The method's example as a person would type it.
pub fn terminal_words(method: &Method, command: &clap::Command) -> Vec<String> {
    let mut words = vec!["compose".to_owned()];
    match SHORT.iter().find(|(name, _)| *name == method.name) {
        Some((_, short)) => words.push((*short).to_owned()),
        None => words.extend(method.name.split('.').map(str::to_owned)),
    }
    let given: Map<String, Value> = serde_json::from_str(method.example).expect("every example is a JSON object");
    words.extend(params::typed(command, &given));
    words
}

/// The command a method runs.
fn command_of(method: &Method) -> clap::Command {
    let (resource, verb) = method.name.split_once('.').expect("a method is resource.verb");
    let mut root = Cli::command();
    root.build();
    let found = root.find_subcommand(resource).and_then(|group| group.find_subcommand(verb));
    found.expect("every method names a command").clone()
}

fn about(command: &clap::Command) -> String {
    command.get_about().map(ToString::to_string).unwrap_or_default()
}

fn known(name: &str) -> Result<&'static Method, String> {
    find(name).ok_or_else(|| super::exit::missing(format!("there is no method {name:?}; `compose api list` lists them")))
}

pub fn list(resource: Option<&str>) -> Result<String, String> {
    if let Some(asked) = resource.filter(|asked| !RESOURCES.contains(asked)) {
        let all = RESOURCES.join(", ");
        return Err(super::exit::missing(format!("there is no resource {asked:?}; they are {all}")));
    }
    let Some(resource) = resource else {
        let lines: Vec<String> = RESOURCES.iter().map(|resource| summary(resource)).collect();
        return Ok(format!("{}\n\n`compose api list <resource>` says what each does.", lines.join("\n")));
    };
    let prefix = format!("{resource}.");
    let lines = METHODS.iter().filter(|method| method.name.starts_with(&prefix));
    Ok(lines.map(|method| format!("{:<20} {}", method.name, about(&command_of(method)))).collect::<Vec<_>>().join("\n"))
}

/// A resource and its verbs on one line.
fn summary(resource: &str) -> String {
    let prefix = format!("{resource}.");
    let verbs: Vec<&str> = METHODS.iter().filter_map(|method| method.name.strip_prefix(&prefix)).collect();
    format!("{resource:<10} {}", verbs.join(" "))
}

pub fn describe(name: &str) -> Result<String, String> {
    let method = known(name)?;
    let command = command_of(method);
    let example: Value = serde_json::from_str(method.example).map_err(|error| error.to_string())?;
    let described = json!({
        "method": method.name,
        "does": about(&command),
        "changes_things": method.effect == methods::Effect::Write,
        "params": params::schema(&command, method.needs),
        "example": { "call": format!("compose api call {} '{}'", method.name, method.example), "params": example },
    });
    serde_json::to_string_pretty(&described).map_err(|error| error.to_string())
}

/// The command line that `api call name params` stands for.
pub fn command_line(name: &str, params: &str) -> Result<Vec<String>, String> {
    let method = known(name)?;
    let given: Map<String, Value> = serde_json::from_str(params).map_err(|error| format!("parameters must be a JSON object: {error}"))?;
    if let Some(missing) = method.needs.iter().find(|need| !given.contains_key(**need)) {
        return Err(format!("{name} needs the parameter {missing:?}"));
    }
    let command = command_of(method);
    let (resource, verb) = method.name.split_once('.').expect("a method is resource.verb");
    let mut line = vec!["compose".to_owned(), resource.to_owned(), verb.to_owned()];
    if command.get_arguments().any(|arg| arg.get_id() == "json") {
        line.push("--json".to_owned());
    }
    line.extend(params::argv(&command, &given)?);
    Ok(line)
}

/// A method's output as `api call` prints it: JSON, whatever the command says.
pub fn as_json(method: &Method, output: String) -> String {
    if serde_json::from_str::<Value>(&output).is_ok_and(|value| value.is_array() || value.is_object()) && method.name != "note.read" {
        return output;
    }
    match method.returns {
        Returns::Path => json!({ "path": output }),
        Returns::Text => json!({ "text": output }),
    }
    .to_string()
}

#[cfg(test)]
mod tests;
