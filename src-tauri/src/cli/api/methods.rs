//! Every method, `resource.verb`: what `clap` cannot say about it. A method's
//! parameters and description come from the command it names.

/// Whether a method changes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Read,
    Write,
}

/// What a method prints when it has no `--json` of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    Text,
    Path,
}

pub struct Method {
    pub name: &'static str,
    pub effect: Effect,
    pub returns: Returns,
    /// Parameters that make a working call, as `api call` takes them.
    pub example: &'static str,
    /// Parameters a caller must give that a person may leave out, the command
    /// then reading standard input.
    pub needs: &'static [&'static str],
}

impl Method {
    const fn needing(mut self, needs: &'static [&'static str]) -> Self {
        self.needs = needs;
        self
    }
}

const fn read(name: &'static str, example: &'static str) -> Method {
    Method { name, effect: Effect::Read, returns: Returns::Text, example, needs: &[] }
}

const fn write(name: &'static str, example: &'static str) -> Method {
    Method { name, effect: Effect::Write, returns: Returns::Text, example, needs: &[] }
}

const fn makes(name: &'static str, example: &'static str) -> Method {
    Method { name, effect: Effect::Write, returns: Returns::Path, example, needs: &[] }
}

pub const METHODS: &[Method] = &[
    read("note.ls", r#"{"folder":"Notes"}"#),
    read("note.read", r#"{"note":"Notes/plan.md"}"#),
    makes("note.new", r#"{"folder":"Notes","title":"Trip plan","text":"Pack on Friday."}"#),
    makes("note.write", r#"{"note":"Notes/plan.md","text":"New text"}"#).needing(&["text"]),
    makes("note.capture", r#"{"text":["Ring the bank"]}"#).needing(&["text"]),
    makes("note.rename", r#"{"path":"Notes/plan.md","name":"Plan B"}"#),
    makes("note.move", r#"{"path":"Notes/plan.md","folder":"Notes/archive"}"#),
    makes("note.copy", r#"{"path":"Notes/plan.md"}"#),
    write("note.trash", r#"{"paths":["Notes/old.md"]}"#),
    read("note.versions", r#"{"note":"Notes/plan.md"}"#),
    makes("note.restore", r#"{"note":"Notes/plan.md","revision":"3f2a"}"#),
    makes("note.export", r#"{"inputs":["Notes"],"output":"book.pdf"}"#),
    makes("folder.new", r#"{"folder":"Notes/archive"}"#),
    read("workspace.ls", "{}"),
    write("workspace.add", r#"{"folder":"Notes"}"#),
    write("workspace.rm", r#"{"target":"Notes"}"#),
    makes("workspace.init", "{}"),
    read("workspace.search", r#"{"folder":"Notes","query":"budget"}"#),
    write("workspace.index", r#"{"folder":"Notes"}"#),
    write("chat.ask", r#"{"question":["What did I decide about Lagos?"]}"#).needing(&["question"]),
    read("chat.ls", "{}"),
    read("chat.show", r#"{"id":"3f2a"}"#),
    write("chat.rename", r#"{"id":"3f2a","title":"Trip"}"#),
    write("chat.archive", r#"{"id":"3f2a"}"#),
    write("chat.duplicate", r#"{"id":"3f2a"}"#),
    write("chat.rm", r#"{"id":"3f2a"}"#),
    read("comment.ls", r#"{"note":"Notes/plan.md"}"#),
    write("comment.add", r#"{"note":"Notes/plan.md","text":"on Friday","body":["Or Thursday?"]}"#),
    write("comment.resolve", r#"{"id":"3f2a"}"#),
    write("comment.reopen", r#"{"id":"3f2a"}"#),
    write("comment.rm", r#"{"id":"3f2a"}"#),
    read("draft.ls", "{}"),
    makes("draft.save", r#"{"id":"3f2a"}"#),
    write("draft.rm", r#"{"id":"3f2a"}"#),
    read("agent.ls", "{}"),
    read("agent.models", r#"{"agent":"claude"}"#),
    write("agent.verify", r#"{"agent":"claude"}"#),
    write("agent.login", r#"{"agent":"claude"}"#),
    write("agent.add", r#"{"name":"Local","url":"http://localhost:1234/v1"}"#),
    write("agent.rm", r#"{"agent":"custom:local"}"#),
    write("agent.pull", r#"{"agent":"ollama","model":"llama3.2"}"#),
    write("agent.delete-model", r#"{"agent":"ollama","model":"llama3.2"}"#),
    write("agent.start-ollama", "{}"),
    read("agent.doctor", "{}"),
];

/// The resources, in the order an index lists them.
pub const RESOURCES: [&str; 7] = ["note", "folder", "workspace", "chat", "comment", "draft", "agent"];

pub fn find(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|method| method.name == name)
}
