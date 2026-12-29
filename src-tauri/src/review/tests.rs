use super::*;
use crate::files::diff::FileChangeKind;
use std::fs;
use tempfile::tempdir;

/// A registry + metadata store + review store over a fresh workspace with
/// the given seed files, returning everything plus the workspace id and
/// root path.
struct Harness {
    _data: tempfile::TempDir,
    _workspace: tempfile::TempDir,
    registry: WorkspaceRegistry,
    metadata: MetadataStore,
    review: ReviewSessionStore,
    workspace_id: String,
    root: PathBuf,
}

fn setup(seed: &[(&str, &str)]) -> Harness {
    let data = tempdir().expect("data dir");
    let workspace = tempdir().expect("workspace dir");
    for (relative, content) in seed {
        let path = workspace.path().join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }
    let registry = WorkspaceRegistry::default();
    let list = registry
        .add(workspace.path().to_string_lossy().to_string())
        .expect("add workspace");
    let workspace_id = list.workspaces[0].id.clone();
    let metadata = MetadataStore::default();
    metadata.init_from_dir(data.path()).expect("init metadata");
    Harness {
        root: workspace.path().to_path_buf(),
        _data: data,
        _workspace: workspace,
        registry,
        metadata,
        review: ReviewSessionStore::default(),
        workspace_id,
    }
}

/// Where the run "run-1" over the folder works.
fn prepare(h: &Harness, guard: EditGuard) -> PathBuf {
    let folders = [RunFolder::alone(&h.workspace_id)];
    prepare_edit_guard(guard, "run-1", &folders, &[], &h.registry, &h.metadata, &h.review).expect("prepare").cwd
}

fn apply(h: &Harness, workspace_id: &str, relative_path: &str) -> Result<Accepted, String> {
    let change = AcceptedChange { workspace_id: workspace_id.to_owned(), relative_path: relative_path.to_owned() };
    apply_review_change(&h.review, &h.registry, &h.metadata, "run-1", &change)
}

#[test]
fn clone_guard_records_baseline_and_runs_in_an_isolated_sandbox() {
    let h = setup(&[("note.md", "original")]);
    let clone_root = prepare(&h, EditGuard::Clone);

    // The sandbox is a separate directory holding a copy of the file.
    assert_ne!(clone_root, h.root);
    assert_eq!(
        fs::read_to_string(clone_root.join("note.md")).unwrap(),
        "original"
    );
    // The baseline is restorable.
    let versions = h
        .metadata
        .list_document_versions(&h.workspace_id, "note.md", None, 10)
        .expect("versions");
    assert_eq!(versions.len(), 1);
}

#[test]
fn diff_then_accept_applies_clone_edits_to_real_files() {
    let h = setup(&[("keep.md", "keep"), ("edit.md", "before")]);
    let clone_root = prepare(&h, EditGuard::Clone);

    // Simulate the harness editing the clone: modify, create, delete.
    fs::write(clone_root.join("edit.md"), "after").unwrap();
    fs::write(clone_root.join("new.md"), "fresh").unwrap();
    fs::remove_file(clone_root.join("keep.md")).unwrap();

    let changes: Vec<FileChange> =
        review_diff(&h.review, "run-1").expect("diff").into_iter().map(|found| found.change).collect();
    let paths: Vec<_> = changes.iter().map(|c| c.relative_path.as_str()).collect();
    assert_eq!(paths, vec!["edit.md", "new.md", "keep.md"]);
    assert!(changes.iter().all(|c| !c.stale), "nothing changed under us");

    // Real files are still untouched mid-review.
    assert_eq!(fs::read_to_string(h.root.join("edit.md")).unwrap(), "before");
    assert!(h.root.join("keep.md").exists());

    for change in &changes {
        apply(&h, &h.workspace_id, &change.relative_path)
        .expect("apply");
    }

    assert_eq!(fs::read_to_string(h.root.join("edit.md")).unwrap(), "after");
    assert_eq!(fs::read_to_string(h.root.join("new.md")).unwrap(), "fresh");
    assert!(!h.root.join("keep.md").exists(), "accepted deletion removed it");

    // The accepted edit is undoable back to the baseline.
    let versions = h
        .metadata
        .list_document_versions(&h.workspace_id, "edit.md", None, 10)
        .expect("versions");
    assert!(versions.len() >= 2);
}

#[test]
fn diff_flags_a_file_the_user_changed_during_the_run() {
    let h = setup(&[("edit.md", "before")]);
    let clone_root = prepare(&h, EditGuard::Clone);

    // Agent edits the clone; meanwhile the user edits the real file.
    fs::write(clone_root.join("edit.md"), "agent version").unwrap();
    fs::write(h.root.join("edit.md"), "user typed here").unwrap();

    let changes: Vec<FileChange> =
        review_diff(&h.review, "run-1").expect("diff").into_iter().map(|found| found.change).collect();
    let change = changes
        .iter()
        .find(|c| c.relative_path == "edit.md")
        .expect("change");
    assert!(change.stale, "user's concurrent edit must flag the change");
}

#[test]
fn snapshot_guard_records_baseline_without_a_sandbox() {
    let h = setup(&[("note.md", "v1")]);
    let cwd = prepare(&h, EditGuard::Snapshot);

    // Snapshot mode runs in the real workspace, not a sandbox, and opens
    // no review session. Compared via canonicalize: macOS resolves the
    // registry root (/var → /private/var) while the tempdir path doesn't.
    assert_eq!(
        cwd.canonicalize().unwrap(),
        h.root.canonicalize().unwrap()
    );
    assert!(h.review.folders("run-1").is_err());
    assert_eq!(
        h.metadata
            .list_document_versions(&h.workspace_id, "note.md", None, 10)
            .expect("versions")
            .len(),
        1
    );
}

#[test]
fn snapshot_diff_reports_what_a_direct_edit_run_changed() {
    let h = setup(&[("keep.md", "keep"), ("edit.md", "before"), ("gone.md", "remove me")]);
    prepare(&h, EditGuard::Snapshot);

    // Snapshot mode: the agent edits the REAL files directly (no clone).
    fs::write(h.root.join("edit.md"), "after").unwrap();
    fs::write(h.root.join("new.md"), "fresh").unwrap();
    fs::remove_file(h.root.join("gone.md")).unwrap();

    let changes = snapshot_diff(&h.review, &h.metadata, "run-1").expect("snapshot diff");
    let paths: Vec<_> = changes.iter().map(|c| c.relative_path.as_str()).collect();
    assert_eq!(paths, vec!["edit.md", "gone.md", "new.md"]);

    let modified = changes.iter().find(|c| c.relative_path == "edit.md").unwrap();
    assert_eq!(modified.kind, FileChangeKind::Modified);
    assert_eq!(modified.original_text.as_deref(), Some("before"));
    assert_eq!(modified.new_text.as_deref(), Some("after"));

    let created = changes.iter().find(|c| c.relative_path == "new.md").unwrap();
    assert_eq!(created.kind, FileChangeKind::Created);
    assert_eq!(created.original_text, None);
    assert_eq!(created.new_text.as_deref(), Some("fresh"));

    let deleted = changes.iter().find(|c| c.relative_path == "gone.md").unwrap();
    assert_eq!(deleted.kind, FileChangeKind::Deleted);
    assert_eq!(deleted.original_text.as_deref(), Some("remove me"));
    assert_eq!(deleted.new_text, None);
}

#[test]
fn snapshot_diff_is_empty_when_the_run_changed_nothing() {
    let h = setup(&[("note.md", "unchanged")]);
    prepare(&h, EditGuard::Snapshot);

    let changes = snapshot_diff(&h.review, &h.metadata, "run-1").expect("snapshot diff");
    assert!(changes.is_empty(), "no edits ⇒ no changes");
}

#[test]
fn snapshot_diff_errors_without_a_recorded_baseline() {
    let h = setup(&[("note.md", "x")]);
    assert!(snapshot_diff(&h.review, &h.metadata, "never-prepared").is_err());
}

#[test]
fn closing_clears_a_snapshot_baseline() {
    let h = setup(&[("note.md", "x")]);
    prepare(&h, EditGuard::Snapshot);
    assert!(snapshot_diff(&h.review, &h.metadata, "run-1").is_ok());
    h.review.close("run-1");
    assert!(snapshot_diff(&h.review, &h.metadata, "run-1").is_err());
}

#[test]
fn apply_rejects_path_traversal() {
    let h = setup(&[("note.md", "x")]);
    prepare(&h, EditGuard::Clone);
    assert!(apply(&h, &h.workspace_id, "../escape.md")
    .is_err());
}

#[test]
fn cleanup_removes_the_sandbox() {
    let h = setup(&[("note.md", "x")]);
    let clone_root = prepare(&h, EditGuard::Clone);
    assert!(clone_root.exists());
    h.review.close("run-1");
    assert!(!clone_root.exists(), "closing drops the temp dir");
    assert!(h.review.folders("run-1").is_err());
}

/// A run over the folder and a second one, called "Thesis" and "Notes".
fn prepare_two(h: &Harness, seed: &[(&str, &str)], files: &[SandboxFile]) -> (PathBuf, tempfile::TempDir, String) {
    let second = tempdir().expect("second folder");
    for (relative, content) in seed {
        fs::write(second.path().join(relative), content).unwrap();
    }
    let list = h.registry.add(second.path().to_string_lossy().to_string()).expect("add");
    let second_id = list.active_workspace_id.expect("active");
    let named = |workspace_id: &str, name: &str| RunFolder { workspace_id: workspace_id.to_owned(), name: name.to_owned() };
    let folders = [named(&h.workspace_id, "Thesis"), named(&second_id, "Notes")];
    let files: Vec<SandboxFile> =
        files.iter().map(|file| SandboxFile { workspace_id: second_id.clone(), ..file.clone() }).collect();
    let refused = prepare_edit_guard(EditGuard::Snapshot, "run-0", &folders, &[], &h.registry, &h.metadata, &h.review);
    assert!(refused.is_err(), "there is no one folder to work in");
    let place = prepare_edit_guard(EditGuard::Clone, "run-1", &folders, &files, &h.registry, &h.metadata, &h.review).expect("prepare");
    assert_eq!(place.views, [place.cwd.join("Thesis"), place.cwd.join("Notes")]);
    (place.cwd, second, second_id)
}

#[test]
fn a_run_over_two_folders_changes_each_file_in_its_own() {
    let h = setup(&[("same.md", "thesis")]);
    let (cwd, second, second_id) = prepare_two(&h, &[("same.md", "notes"), ("old.md", "old")], &[]);
    fs::write(cwd.join("Notes/same.md"), "notes, edited").unwrap();
    fs::remove_file(cwd.join("Notes/old.md")).unwrap();
    fs::write(cwd.join("Thesis/new.md"), "new").unwrap();

    let changes = review_diff(&h.review, "run-1").expect("diff");
    let found: Vec<_> = changes.iter().map(|found| (found.workspace_id.as_str(), found.change.relative_path.as_str())).collect();
    assert_eq!(found, [(h.workspace_id.as_str(), "new.md"), (&second_id, "same.md"), (&second_id, "old.md")]);
    for found in &changes {
        apply(&h, &found.workspace_id, &found.change.relative_path).expect("apply");
    }
    assert_eq!(fs::read_to_string(second.path().join("same.md")).unwrap(), "notes, edited");
    assert!(!second.path().join("old.md").exists());
    assert_eq!(fs::read_to_string(h.root.join("same.md")).unwrap(), "thesis");
    assert_eq!(fs::read_to_string(h.root.join("new.md")).unwrap(), "new");
    assert!(apply(&h, "another", "same.md").is_err());
}

/// What the run "run-1" changed, by path, and whether each is in doubt.
fn found(h: &Harness) -> Vec<(String, FileChangeKind, bool)> {
    let changes = review_diff(&h.review, "run-1").expect("diff");
    changes.into_iter().map(|found| (found.change.relative_path, found.change.kind, found.change.stale)).collect()
}

#[test]
fn what_the_user_does_during_a_run_is_not_the_runs() {
    let h = setup(&[("typed.md", "before"), ("renamed.md", "r"), ("gone.md", "g"), ("picture.png", "old")]);
    prepare(&h, EditGuard::Clone);
    crate::files::write_and_record(&h.registry, &h.metadata, &h.workspace_id, "typed.md", "typed since").unwrap();
    crate::files::write_and_record(&h.registry, &h.metadata, &h.workspace_id, "made.md", "made since").unwrap();
    fs::rename(h.root.join("renamed.md"), h.root.join("new name.md")).unwrap();
    fs::remove_file(h.root.join("gone.md")).unwrap();
    fs::write(h.root.join("picture.png"), "drawn since").unwrap();
    assert_eq!(found(&h), []);
}

#[test]
fn a_file_both_changed_is_in_doubt_however_the_user_changed_it() {
    let h = setup(&[("both.md", "before"), ("moved.md", "m"), ("deleted.md", "d"), ("same.md", "s")]);
    let copy = prepare(&h, EditGuard::Clone);
    for path in ["both.md", "moved.md", "same.md", "made.md"] {
        fs::write(copy.join(path), "the agent's").unwrap();
    }
    fs::remove_file(copy.join("deleted.md")).unwrap();
    for (path, text) in [("both.md", "typed"), ("deleted.md", "typed"), ("made.md", "typed"), ("same.md", "the agent's")] {
        crate::files::write_and_record(&h.registry, &h.metadata, &h.workspace_id, path, text).unwrap();
    }
    fs::remove_file(h.root.join("moved.md")).unwrap();
    let expected = [
        ("both.md", FileChangeKind::Modified),
        ("made.md", FileChangeKind::Modified),
        ("moved.md", FileChangeKind::Created),
        ("deleted.md", FileChangeKind::Deleted),
    ];
    assert_eq!(found(&h), expected.map(|(path, kind)| (path.to_owned(), kind, true)));
    let shown = review_diff(&h.review, "run-1").unwrap();
    assert_eq!(shown[0].change.original_text.as_deref(), Some("typed"), "what accepting would replace");
}

#[test]
fn a_change_to_a_note_that_is_another_by_now_is_asked_about_again() {
    let h = setup(&[("typed.md", "before"), ("moved.md", "before"), ("gone.md", "before")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::write(copy.join("typed.md"), "after").unwrap();
    fs::write(copy.join("moved.md"), "after").unwrap();
    fs::remove_file(copy.join("gone.md")).unwrap();
    assert!(found(&h).iter().all(|(_, _, stale)| !stale));

    fs::write(h.root.join("typed.md"), "typed since").unwrap();
    fs::write(h.root.join("gone.md"), "typed since").unwrap();
    fs::rename(h.root.join("moved.md"), h.root.join("elsewhere.md")).unwrap();
    for path in ["typed.md", "moved.md", "gone.md"] {
        assert_eq!(apply(&h, &h.workspace_id, path), Ok(Accepted::ChangedSince), "{path}");
    }
    assert_eq!(fs::read_to_string(h.root.join("typed.md")).unwrap(), "typed since");
    assert!(!h.root.join("moved.md").exists() && h.root.join("gone.md").exists());

    assert_eq!(apply(&h, &h.workspace_id, "typed.md"), Ok(Accepted::Applied), "the user was told");
    assert_eq!(fs::read_to_string(h.root.join("typed.md")).unwrap(), "after");
}

#[test]
fn a_note_moved_during_the_run_is_in_doubt() {
    let h = setup(&[("note.md", "before")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::write(copy.join("note.md"), "after").unwrap();
    fs::rename(h.root.join("note.md"), h.root.join("moved.md")).unwrap();
    assert_eq!(found(&h), [("note.md".to_owned(), FileChangeKind::Created, true)]);
}

/// The names in the folder, as the disk spells them.
#[cfg(target_os = "macos")]
fn names(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[cfg(target_os = "macos")]
#[test]
fn a_name_the_agent_only_capitalised_keeps_its_note() {
    for (old, new) in [("foo.md", "Foo.md"), ("Foo.md", "foo.md")] {
        for deletion_first in [false, true] {
            let h = setup(&[(old, "text")]);
            let copy = prepare(&h, EditGuard::Clone);
            fs::rename(copy.join(old), copy.join(new)).unwrap();
            let mut changes = found(&h);
            assert_eq!(
                changes,
                [(new.to_owned(), FileChangeKind::Created, false), (old.to_owned(), FileChangeKind::Deleted, false)]
            );
            if deletion_first {
                changes.reverse();
            }
            for (path, ..) in &changes {
                assert_eq!(apply(&h, &h.workspace_id, path), Ok(Accepted::Applied));
            }
            assert_eq!(names(&h.root), [new]);
            assert_eq!(fs::read_to_string(h.root.join(new)).unwrap(), "text");
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_folder_the_agent_only_capitalised_keeps_its_notes_and_their_history() {
    let h = setup(&[("ideas/a.md", "a"), ("ideas/b.md", "b")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::rename(copy.join("ideas"), copy.join("Ideas")).unwrap();
    fs::write(copy.join("Ideas/b.md"), "b, edited").unwrap();
    for (path, _, stale) in found(&h) {
        assert!(!stale);
        assert_eq!(apply(&h, &h.workspace_id, &path), Ok(Accepted::Applied), "{path}");
    }
    assert_eq!((names(&h.root), names(&h.root.join("Ideas"))), (vec!["Ideas".to_owned()], vec!["a.md".to_owned(), "b.md".to_owned()]));
    assert_eq!(fs::read_to_string(h.root.join("Ideas/b.md")).unwrap(), "b, edited");
    let versions = h.metadata.list_document_versions(&h.workspace_id, "Ideas/b.md", None, 10).expect("versions");
    assert!(versions.len() >= 2, "the one before the run is there");
}

#[cfg(target_os = "macos")]
#[test]
fn a_capitalised_note_the_user_typed_in_is_in_doubt() {
    let h = setup(&[("Foo.md", "text")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::rename(copy.join("Foo.md"), copy.join("foo.md")).unwrap();
    fs::write(h.root.join("Foo.md"), "typed").unwrap();
    assert!(found(&h).iter().all(|(_, _, stale)| *stale));
}

#[test]
fn a_file_written_beside_the_folders_goes_to_the_chats_own() {
    let h = setup(&[("summary.md", "an older one")]);
    let (cwd, _second, second_id) = prepare_two(&h, &[("a.md", "a")], &[]);
    fs::write(cwd.join("summary.md"), "of both").unwrap();
    fs::create_dir(cwd.join("Drafts")).unwrap();
    fs::write(cwd.join("Drafts/one.md"), "one").unwrap();
    fs::write(cwd.join(".lock"), "").unwrap();
    let changes = review_diff(&h.review, "run-1").expect("diff");
    let found: Vec<_> = changes.iter().map(|found| (found.workspace_id.as_str(), found.change.relative_path.as_str())).collect();
    assert_eq!(found, [(h.workspace_id.as_str(), "Drafts/one.md"), (&h.workspace_id, "summary 2.md")]);
    assert_ne!(second_id, h.workspace_id);
    apply(&h, &h.workspace_id, "summary 2.md").expect("apply");
    assert_eq!(fs::read_to_string(h.root.join("summary 2.md")).unwrap(), "of both");
    assert_eq!(fs::read_to_string(h.root.join("summary.md")).unwrap(), "an older one");
}

#[test]
fn a_folder_the_agent_renamed_is_not_a_folder_of_deleted_notes() {
    let h = setup(&[("same.md", "thesis")]);
    let (cwd, _second, _) = prepare_two(&h, &[("a.md", "a")], &[]);
    fs::rename(cwd.join("Notes"), cwd.join("Notes old")).unwrap();
    assert!(review_diff(&h.review, "run-1").unwrap_err().contains("Notes"));
}

#[test]
fn a_waiting_proposal_starts_in_the_copy_of_its_own_folder() {
    let h = setup(&[("same.md", "thesis")]);
    let waiting = SandboxFile { workspace_id: String::new(), relative_path: "same.md".to_owned(), content: Some("waiting".to_owned()) };
    let (cwd, _second, _) = prepare_two(&h, &[("same.md", "notes")], &[waiting]);
    assert_eq!(fs::read_to_string(cwd.join("Notes/same.md")).unwrap(), "waiting");
    assert_eq!(fs::read_to_string(cwd.join("Thesis/same.md")).unwrap(), "thesis");
}

#[test]
fn a_change_goes_to_the_window_with_its_folder_beside_its_fields() {
    let h = setup(&[("note.md", "before")]);
    let copy = prepare(&h, EditGuard::Clone);
    fs::write(copy.join("note.md"), "after").unwrap();
    let sent = serde_json::to_value(&review_diff(&h.review, "run-1").expect("diff")[0]).unwrap();
    assert_eq!(sent["workspaceId"], h.workspace_id.as_str());
    assert_eq!((&sent["relativePath"], &sent["newText"]), (&"note.md".into(), &"after".into()));
}
