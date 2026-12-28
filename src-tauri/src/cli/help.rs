//! Help in levels: a short first page, a page per command, a page per topic.

use clap::CommandFactory;

use super::{api, Cli};

/// The first page. Names only, so it stays short however many verbs there are.
pub const ROOT: &str = "\
Compose from the command line: notes, chats and exports, with no window.

Usage: compose COMMAND [ARGUMENTS]

Common:
  ls FOLDER            List a folder's notes
  read NOTE            Read a note
  new FOLDER TITLE     Create a note
  search FOLDER QUERY  Search a workspace
  export PATHS...      Make a PDF, HTML or image
  ask QUESTION         Ask an agent about your notes

Resources (compose RESOURCE VERB):
  note folder workspace chat comment draft agent

For scripts and agents:
  api list | describe METHOD | call METHOD JSON
  skill show | setup

Setup:
  init                 Make the starter notes folder
  install-command      Put compose on your PATH

More:
  compose help RESOURCE [VERB]   what a command takes, with an example
  compose help paths|output|exit
  compose help --all             every command in full
";

const TOPICS: [(&str, &str); 3] = [
    ("paths", "A note or folder is named by its path. Commands that change one need it to be\nin a workspace (compose workspace add FOLDER). Chats, comments and drafts are\nnamed by id, or by enough of its start to mean one thing. -w FOLDER picks a\nworkspace; without it, the one open in Compose is used.\n"),
    ("output", "Plain text by default. --json on the listing commands prints JSON, and\n`compose api call` always does. In a terminal `read` renders the note; piped,\nit prints the Markdown. A note that is not UTF-8 is converted, which standard\nerror says; its file does not change.\nexport prints the file it made. Standard error names\neach note that was not UTF-8 and was converted, and each note in a folder that\ncould not be read and was left out (converted and left_out in JSON).\n"),
    ("exit", "0 done, 1 failed, 2 not a command or its arguments, 3 what was named is not\nthere or means more than one thing.\n"),
];

/// `compose help [WORDS…]`.
pub fn show(words: &[String], all: bool) -> Result<String, String> {
    if all {
        return Ok(everything());
    }
    let Some(first) = words.first() else {
        return Ok(ROOT.to_owned());
    };
    if let Some((_, text)) = TOPICS.iter().find(|(topic, _)| topic == first) {
        return Ok((*text).to_owned());
    }
    let mut command = command();
    for word in words {
        command = command.find_subcommand(word).cloned().ok_or_else(|| {
            super::exit::missing(format!("there is no help for {word:?}; `compose help` lists what there is"))
        })?;
    }
    Ok(command.render_help().to_string())
}

/// The command tree, each method's page ending in an example that works.
pub fn command() -> clap::Command {
    let mut root = Cli::command();
    let mut built = Cli::command();
    built.build();
    for method in api::METHODS {
        let (resource, verb) = method.name.split_once('.').expect("a method is resource.verb");
        let found = built.find_subcommand(resource).and_then(|group| group.find_subcommand(verb));
        let words = api::terminal_words(method, found.expect("every method names a command"));
        let example = format!("Example:\n  {}", words.iter().map(|word| quoted(word)).collect::<Vec<_>>().join(" "));
        root = root.mut_subcommand(resource, |group| group.mut_subcommand(verb, |verb| verb.after_help(example)));
    }
    root.build();
    root
}

/// `word` as a shell takes it literally.
fn quoted(word: &str) -> String {
    let plain = !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || "-_./:".contains(c));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

fn everything() -> String {
    let command = command();
    let mut out = vec![ROOT.to_owned()];
    for resource in api::RESOURCES {
        let Some(group) = command.find_subcommand(resource) else { continue };
        for verb in group.get_subcommands() {
            out.push(format!("== compose {resource} {}\n{}", verb.get_name(), verb.clone().render_help()));
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn help(words: &[&str]) -> Result<String, String> {
        show(&words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(), false)
    }

    #[test]
    fn the_first_page_is_short_and_names_every_resource() {
        let root = help(&[]).unwrap();
        assert!(root.len() < 1200, "{} bytes", root.len());
        assert!(api::RESOURCES.iter().all(|resource| root.contains(resource)));
    }

    #[test]
    fn a_command_has_its_own_page_with_an_example_and_topics_answer() {
        let page = help(&["note", "read"]).unwrap();
        assert!(page.contains("--raw") && page.contains("Example:\n  compose read Notes/plan.md"), "{page}");
        assert!(!page.contains("api call"), "{page}");
        let write = help(&["note", "write"]).unwrap();
        assert!(write.contains(r#"compose note write Notes/plan.md --text 'New text'"#), "{write}");
        assert!(page.len() < 900, "{} bytes", page.len());
        assert!(help(&["exit"]).unwrap().contains("3 what was named"));
        assert!(help(&["comments"]).unwrap().contains("resolve"), "an old name still answers");
        assert!(help(&["nothing"]).is_err());
    }
}
