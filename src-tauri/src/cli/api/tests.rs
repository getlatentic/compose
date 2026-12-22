use clap::Parser;

use super::*;

#[test]
fn every_method_names_a_command_and_every_command_in_a_resource_is_a_method() {
    let root = Cli::command();
    for resource in RESOURCES {
        let group = root.find_subcommand(resource).unwrap_or_else(|| panic!("no group {resource}"));
        for verb in group.get_subcommands() {
            let name = format!("{resource}.{}", verb.get_name());
            assert!(find(&name).is_some(), "{name} is not in METHODS");
        }
    }
    METHODS.iter().for_each(|method| drop(command_of(method)));
}

#[test]
fn every_example_is_a_command_that_parses() {
    for method in METHODS {
        let line = command_line(method.name, method.example).unwrap_or_else(|error| panic!("{}: {error}", method.name));
        Cli::try_parse_from(&line).unwrap_or_else(|error| panic!("{line:?}: {error}"));
    }
}

#[test]
fn the_index_is_small_and_one_level_down_says_more() {
    let index = list(None).unwrap();
    assert!(index.len() < 700, "{} bytes", index.len());
    assert!(index.contains("note       ls read new"), "{index}");
    let notes = list(Some("note")).unwrap();
    assert!(notes.contains("note.read") && notes.contains("Read a note") && !notes.contains("chat."), "{notes}");
    assert!(list(Some("nope")).is_err());
}

#[test]
fn a_description_has_a_schema_and_an_example() {
    let described: serde_json::Value = serde_json::from_str(&describe("note.new").unwrap()).unwrap();
    assert_eq!(described["params"]["required"], serde_json::json!(["folder", "title"]));
    assert_eq!(described["params"]["properties"]["text"]["type"], "string");
    assert_eq!(described["changes_things"], true);
    assert!(described["example"]["call"].as_str().unwrap().starts_with("compose api call note.new"));
}

#[test]
fn parameters_become_flags_then_values_and_unknown_ones_are_refused() {
    let line = command_line("comment.add", r#"{"note":"a.md","text":"-x","occurrence":2,"body":["-why"]}"#).unwrap();
    assert_eq!(line, ["compose", "comment", "add", "--text=-x", "--occurrence=2", "--", "a.md", "-why"]);
    assert_eq!(command_line("chat.ls", "{}").unwrap(), ["compose", "chat", "ls", "--json"]);
    assert!(command_line("chat.ls", r#"{"nope":1}"#).unwrap_err().contains("nope"));
    assert!(command_line("chat.ls", "[]").is_err());
}

#[test]
fn output_is_always_json() {
    let new = find("note.new").unwrap();
    assert_eq!(as_json(new, "/a/b.md".into()), r#"{"path":"/a/b.md"}"#);
    assert_eq!(as_json(find("chat.ls").unwrap(), "[]".into()), "[]");
    assert_eq!(as_json(find("note.read").unwrap(), "[1]".into()), r#"{"text":"[1]"}"#);
}

#[test]
fn no_method_offers_standard_input() {
    for method in METHODS {
        let described = describe(method.name).unwrap();
        assert!(!described.contains("stdin") && !described.contains("standard input\""), "{described}");
    }
    assert!(command_line("note.new", r#"{"folder":"a","title":"b","stdin":true}"#).unwrap_err().contains("stdin"));
}

#[test]
fn text_the_command_line_would_read_from_a_pipe_has_to_be_given() {
    for (name, params, missing) in [("note.write", r#"{"note":"a.md"}"#, "text"), ("note.capture", "{}", "text"), ("chat.ask", "{}", "question")] {
        let described: serde_json::Value = serde_json::from_str(&describe(name).unwrap()).unwrap();
        assert!(described["params"]["required"].as_array().unwrap().contains(&serde_json::json!(missing)), "{name}");
        assert!(command_line(name, params).unwrap_err().contains(missing), "{name}");
    }
}

/// `help` shows the command a person would type; it has to mean what the API
/// example means.
#[test]
fn every_terminal_example_parses_to_the_same_command() {
    let parsed = |line: Vec<String>| format!("{:?}", crate::cli::canonical(Cli::try_parse_from(&line).unwrap_or_else(|error| panic!("{line:?}: {error}")).command));
    for method in METHODS {
        let mut typed = terminal_words(method, &command_of(method));
        if command_of(method).get_arguments().any(|arg| arg.get_id() == "json") {
            typed.push("--json".to_owned());
        }
        let called = command_line(method.name, method.example).unwrap();
        assert_eq!(parsed(typed), parsed(called), "{}", method.name);
    }
}
