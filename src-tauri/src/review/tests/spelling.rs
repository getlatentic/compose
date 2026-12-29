//! Names that differ only in case, which on a Mac disk are one file.

use super::*;

/// The names in the folder, as the disk spells them.
fn names(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_name_the_agent_only_capitalised_is_one_rename() {
    for (old, new) in [("foo.md", "Foo.md"), ("Foo.md", "foo.md")] {
        let h = setup(&[(old, "text")]);
        let copy = prepare(&h, EditGuard::Clone);
        fs::rename(copy.join(old), copy.join(new)).unwrap();
        let changes = review_diff(&h.review, "run-1").expect("diff");
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].change.renamed_from.as_deref(), changes[0].change.stale), (Some(old), false));

        let renamed = vec![Renamed { from: old.to_owned(), to: new.to_owned() }];
        assert_eq!(apply(&h, &h.workspace_id, new), Ok(Accepted::Applied { renamed }));
        assert_eq!(names(&h.root), [new]);
        assert_eq!(fs::read_to_string(h.root.join(new)).unwrap(), "text");
        assert_eq!((versions(&h, new), versions(&h, old)), (1, 0), "its history went along");
    }
}

#[test]
fn what_the_agent_did_in_a_folder_it_capitalised_is_all_done() {
    let h = setup(&[("ideas/a.md", "a"), ("ideas/b.md", "b"), ("ideas/c.md", "c")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::rename(copy.join("ideas"), copy.join("Ideas")).unwrap();
    fs::write(copy.join("Ideas/b.md"), "b, edited").unwrap();
    fs::remove_file(copy.join("Ideas/c.md")).unwrap();
    for (path, _, stale) in found(&h) {
        assert!(!stale);
        assert!(matches!(apply(&h, &h.workspace_id, &path), Ok(Accepted::Applied { .. })), "{path}");
    }
    assert_eq!(names(&h.root), ["Ideas"]);
    assert_eq!(names(&h.root.join("Ideas")), ["a.md", "b.md"]);
    assert_eq!(fs::read_to_string(h.root.join("Ideas/b.md")).unwrap(), "b, edited");
    assert_eq!(versions(&h, "Ideas/b.md"), 2);
}

#[test]
fn a_note_the_user_capitalised_keeps_their_spelling() {
    let h = setup(&[("edited.md", "x"), ("removed.md", "y")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::write(copy.join("edited.md"), "after").unwrap();
    fs::remove_file(copy.join("removed.md")).unwrap();
    fs::rename(h.root.join("edited.md"), h.root.join("Edited.md")).unwrap();
    fs::rename(h.root.join("removed.md"), h.root.join("Removed.md")).unwrap();
    for (path, ..) in found(&h) {
        assert_eq!(apply(&h, &h.workspace_id, &path), Ok(DONE), "{path}");
    }
    assert_eq!(names(&h.root), ["Edited.md"]);
    assert_eq!(fs::read_to_string(h.root.join("Edited.md")).unwrap(), "after");
}

#[test]
fn a_capitalised_note_the_user_typed_in_is_in_doubt() {
    let h = setup(&[("Foo.md", "text")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::rename(copy.join("Foo.md"), copy.join("foo.md")).unwrap();
    fs::write(h.root.join("Foo.md"), "typed").unwrap();
    assert!(found(&h).iter().all(|(_, _, stale)| *stale));
}

#[test]
fn a_waiting_new_spelling_is_in_the_next_runs_copy() {
    let h = setup(&[("ideas/a.md", "a"), ("ideas/b.md", "b")]);
    let waiting = |path: &str, content: &str| SandboxFile {
        workspace_id: h.workspace_id.clone(),
        relative_path: path.to_owned(),
        content: Some(content.to_owned()),
        is_respelled: true,
    };
    let files = [waiting("Ideas/a.md", "a"), waiting("Ideas/b.md", "b, edited")];
    let folders = [RunFolder::alone(&h.workspace_id)];
    let copy = prepare_edit_guard(EditGuard::Clone, "run-1", &folders, &files, &h.registry, &h.metadata, &h.review).expect("prepare").cwd;
    assert_eq!((names(&copy), names(&copy.join("Ideas"))), (vec!["Ideas".to_owned()], vec!["a.md".to_owned(), "b.md".to_owned()]));
    let changes = review_diff(&h.review, "run-1").expect("diff");
    let told: Vec<_> = changes.iter().map(|found| (found.change.renamed_from.as_deref(), found.change.new_text.as_deref())).collect();
    assert_eq!(told, [(Some("ideas/a.md"), Some("a")), (Some("ideas/b.md"), Some("b, edited"))]);
}

#[test]
fn a_new_note_goes_in_its_folder_as_that_is_spelled() {
    let h = setup(&[("ideas/a.md", "a")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::rename(copy.join("ideas"), copy.join("Ideas")).unwrap();
    fs::write(copy.join("Ideas/new.md"), "new").unwrap();
    assert_eq!(apply(&h, &h.workspace_id, "Ideas/new.md"), Ok(DONE));
    assert_eq!((versions(&h, "ideas/new.md"), versions(&h, "Ideas/new.md")), (1, 0));
}
