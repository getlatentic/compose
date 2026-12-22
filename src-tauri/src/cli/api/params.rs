//! A method's parameters as JSON: the schema they follow, and the command line
//! that says the same thing. Both are read off the `clap` command.

use clap::{Arg, ArgAction, Command};
use serde_json::{json, Map, Value};

fn params(command: &Command) -> impl Iterator<Item = &Arg> {
    command.get_arguments().filter(|arg| !["help", "version", "json", "stdin"].contains(&arg.get_id().as_str()))
}

/// A parameter's JSON name: its flag without the dashes, or its own name.
fn name(arg: &Arg) -> &str {
    arg.get_long().unwrap_or_else(|| arg.get_id().as_str())
}

fn kind(arg: &Arg) -> Value {
    let choices: Vec<String> = arg.get_possible_values().iter().map(|value| value.get_name().to_owned()).collect();
    let number = arg.get_default_values().first().is_some_and(|value| value.to_string_lossy().parse::<u64>().is_ok());
    match arg.get_action() {
        ArgAction::SetTrue => json!({ "type": "boolean" }),
        ArgAction::Append => json!({ "type": "array", "items": { "type": "string" } }),
        _ if !choices.is_empty() => json!({ "type": "string", "enum": choices }),
        _ if number => json!({ "type": "integer" }),
        _ => json!({ "type": "string" }),
    }
}

/// The JSON Schema of `command`'s parameters, `needs` required as well.
pub fn schema(command: &Command, needs: &[&str]) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for arg in params(command) {
        let mut property = kind(arg);
        let needed = needs.contains(&name(arg));
        if let Some(help) = arg.get_help() {
            let help = help.to_string();
            // A needed parameter has no default to speak of.
            let help = if needed { help.split(". Default:").next().unwrap_or_default() } else { &help };
            property["description"] = json!(help);
        }
        if arg.is_required_set() || needed {
            required.push(name(arg).to_owned());
        }
        properties.insert(name(arg).to_owned(), property);
    }
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

/// One value as the word a command line carries.
fn word(key: &str, value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(format!("{key:?} takes a string or a number")),
    }
}

fn words(key: &str, value: &Value) -> Result<Vec<String>, String> {
    match value {
        Value::Array(items) => items.iter().map(|item| word(key, item)).collect(),
        one => Ok(vec![word(key, one)?]),
    }
}

/// The words after the command's own that pass `given` to it: flags first,
/// then `--`, so a value starting with a dash stays a value.
pub fn argv(command: &Command, given: &Map<String, Value>) -> Result<Vec<String>, String> {
    if let Some(unknown) = given.keys().find(|key| !params(command).any(|arg| name(arg) == key.as_str())) {
        return Err(format!("there is no parameter {unknown:?}"));
    }
    let mut flags = Vec::new();
    let mut positional: Vec<(usize, Vec<String>)> = Vec::new();
    for arg in params(command) {
        let Some(value) = given.get(name(arg)) else { continue };
        match (arg.get_long(), arg.get_action()) {
            (Some(long), ArgAction::SetTrue) if value.as_bool() == Some(true) => flags.push(format!("--{long}")),
            (Some(_), ArgAction::SetTrue) => {}
            (Some(long), _) => flags.extend(words(long, value)?.into_iter().map(|v| format!("--{long}={v}"))),
            (None, _) => positional.push((arg.get_index().unwrap_or(0), words(name(arg), value)?)),
        }
    }
    positional.sort_by_key(|(index, _)| *index);
    if !positional.is_empty() {
        flags.push("--".to_owned());
        flags.extend(positional.into_iter().flat_map(|(_, values)| values));
    }
    Ok(flags)
}

/// The words a person types to pass `given`: the values in order, then the flags.
pub fn typed(command: &Command, given: &Map<String, Value>) -> Vec<String> {
    let mut positional: Vec<(usize, Vec<String>)> = Vec::new();
    let mut flags = Vec::new();
    for arg in params(command) {
        let Some(value) = given.get(name(arg)) else { continue };
        let values = || words(name(arg), value).unwrap_or_default();
        match (arg.get_long(), arg.get_action()) {
            (Some(long), ArgAction::SetTrue) => flags.extend(value.as_bool().unwrap_or(false).then(|| format!("--{long}"))),
            (Some(long), _) => flags.extend(values().into_iter().flat_map(|v| [format!("--{long}"), v])),
            (None, _) => positional.push((arg.get_index().unwrap_or(0), values())),
        }
    }
    positional.sort_by_key(|(index, _)| *index);
    positional.into_iter().flat_map(|(_, values)| values).chain(flags).collect()
}
