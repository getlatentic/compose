use std::fs;
use std::path::Path;

use serde_json::json;

use super::*;
use crate::cli::profile::fixture::fixture;

fn scope(view: Option<&Path>) -> (ToolScope, crate::cli::profile::fixture::Fixture) {
    let f = fixture();
    let root = f.workspace.path().canonicalize().unwrap();
    let scope = ToolScope {
        host: ToolHost { profile_dir: f.profile.dir.clone(), main_thread: None },
        folders: vec![ToolFolder {
            name: String::new(),
            workspace_id: f.profile.locate(&root).unwrap().workspace_id,
            view: view.map_or_else(|| root.clone(), Path::to_path_buf),
            root,
        }],
    };
    (scope, f)
}

fn call(server: &ToolServer, name: &str, args: Value) -> Result<String, String> {
    let tool = server.tools().iter().find(|tool| tool.name() == name).unwrap_or_else(|| panic!("no tool {name}"));
    tool.call(args)
}

#[test]
fn the_workspace_reads_are_offered_read_only_and_export_needs_a_main_thread() {
    let (scope, _f) = scope(None);
    let server = server(scope);
    let names: Vec<&str> = server.tools().iter().map(|tool| tool.name()).collect();
    assert_eq!(names, ["note_ls", "note_read", "note_versions", "workspace_search", "chat_ls", "chat_show", "comment_ls"]);
    assert!(server.tools().iter().all(|tool| tool.read_only()));
    assert_eq!(server.name(), "compose");
}

#[test]
fn a_review_run_reads_its_copy_and_no_result_holds_a_full_path() {
    let copy = tempfile::tempdir().unwrap();
    fs::write(copy.path().join("a.md"), "one\ntwo\nthree").unwrap();
    let (scope, f) = scope(Some(copy.path()));
    fs::write(f.workspace.path().join("a.md"), "the real note").unwrap();
    let server = server(scope);

    assert_eq!(call(&server, "note_ls", json!({})).unwrap(), "a.md");
    let page = call(&server, "note_read", json!({ "note": "a.md", "limit": 2 })).unwrap();
    assert_eq!(page, "one\ntwo\n[3 lines; continue at offset 3]");

    let found = call(&server, "workspace_search", json!({ "query": "real" })).unwrap();
    assert!(found.contains("a.md") && !found.contains(f.workspace.path().to_str().unwrap()), "{found}");
    let missing = call(&server, "note_read", json!({ "note": "nope.md" })).unwrap_err();
    assert!(!missing.contains(copy.path().to_str().unwrap()), "{missing}");
}

#[test]
fn several_folders_are_named_in_every_path_given_and_got() {
    let (mut scope, f) = scope(None);
    let second = tempfile::tempdir().unwrap();
    let root = second.path().canonicalize().unwrap();
    f.profile.registry.add(root.to_string_lossy().into_owned()).unwrap();
    let workspace_id = f.profile.locate(&root).unwrap().workspace_id;
    fs::write(f.workspace.path().join("a.md"), "tea in the thesis").unwrap();
    fs::write(root.join("a.md"), "tea tea tea in the notes").unwrap();
    scope.folders[0].name = "Thesis".to_owned();
    scope.folders.push(ToolFolder { name: "Notes".to_owned(), workspace_id, view: root.clone(), root });
    let server = server(scope);

    assert_eq!(call(&server, "note_ls", json!({})).unwrap(), "Thesis/a.md\nNotes/a.md");
    assert_eq!(call(&server, "note_ls", json!({ "folder": "Notes" })).unwrap(), "Notes/a.md");
    assert!(call(&server, "note_read", json!({ "note": "Notes/a.md" })).unwrap().contains("in the notes"));
    let refused = call(&server, "note_read", json!({ "note": "a.md" })).unwrap_err();
    assert_eq!(refused, "start the path with the folder it is in: Thesis, Notes");

    let found: Vec<Value> = serde_json::from_str(&call(&server, "workspace_search", json!({ "query": "tea" })).unwrap()).unwrap();
    let mut paths: Vec<&str> = found.iter().filter_map(|hit| hit["path"].as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["Notes/a.md", "Thesis/a.md"]);
    assert_eq!(call(&server, "comment_ls", json!({})).unwrap(), "[]");
    assert_eq!(call(&server, "chat_ls", json!({})).unwrap(), "[]");
}

#[test]
fn a_note_in_an_older_encoding_is_read_with_a_warning_not_to_edit_it() {
    let (scope, f) = scope(None);
    fs::write(f.workspace.path().join("old.md"), b"Le caf\xe9 pr\xe9f\xe9r\xe9\ndeux").unwrap();
    fs::write(f.workspace.path().join("image.md"), b"\xff\0\0").unwrap();
    let server = server(scope);

    let read = call(&server, "note_read", json!({ "note": "old.md", "limit": 1 })).unwrap();
    assert!(read.starts_with("Le café préféré\n[2 lines; continue at offset 2]\n["), "{read}");
    assert!(read.contains("windows-1252") && read.contains("Do not edit"), "{read}");
    let refused = call(&server, "note_read", json!({ "note": "image.md" })).unwrap_err();
    assert_eq!(refused, "could not read image.md: the file is not text");
    let found = call(&server, "workspace_search", json!({ "query": "préféré" })).unwrap();
    assert!(found.contains("old.md"), "{found}");
}

#[test]
fn nothing_outside_the_workspace_can_be_named() {
    let (scope, f) = scope(None);
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.md"), "s").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path().join("secret.md"), f.workspace.path().join("link.md")).unwrap();
    let server = server(scope);
    let full = outside.path().join("secret.md");
    for note in ["../secret.md", full.to_str().unwrap(), "link.md"] {
        assert!(call(&server, "note_read", json!({ "note": note })).is_err(), "{note}");
    }
    let _ = f;
}

#[test]
fn a_long_result_is_cut_and_says_so() {
    let cut = capped("é".repeat(MAX_RESULT_BYTES));
    assert!(cut.len() < MAX_RESULT_BYTES + 100 && cut.contains("[cut:"));
}

#[test]
fn claude_is_allowed_the_tools_beside_what_it_was_already_allowed() {
    let mut none = vec!["--verbose".to_owned()];
    allow_in_claude(&mut none);
    assert_eq!(none, ["--verbose", "--allowedTools", "mcp__compose"]);
    let mut some = vec!["--allowedTools".to_owned(), "Read".to_owned()];
    allow_in_claude(&mut some);
    assert_eq!(some, ["--allowedTools", "Read,mcp__compose"]);
}
