use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use open_notes::{Edits, Pushed};
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Listener, Manager, WebviewWindowBuilder};
use tempfile::TempDir;

use super::*;
use crate::db::MetadataStore;
use crate::external::ExternalFilesRegistry;
use crate::text_encoding::TextFile;
use crate::workspace::WorkspaceRegistry;

const SOON: Timing = Timing { quiet: Duration::from_millis(10), longest: Duration::from_millis(50) };

struct Desk {
    app: App<MockRuntime>,
    live: LiveNotes,
    folder: PathBuf,
    ids: Vec<String>,
    _dirs: [TempDir; 2],
}

/// A workspace, and one in the folder `inner` of it.
fn desk() -> Desk {
    let dirs = [TempDir::new().unwrap(), TempDir::new().unwrap()];
    let folder = dirs[0].path().canonicalize().unwrap();
    std::fs::create_dir(folder.join("inner")).unwrap();
    let registry = WorkspaceRegistry::default();
    let ids = ["", "inner"].map(|name| {
        let list = registry.add(folder.join(name).to_string_lossy().into_owned()).unwrap();
        list.workspaces.last().unwrap().id.clone()
    });
    let metadata = MetadataStore::default();
    metadata.init_from_dir(dirs[1].path()).unwrap();
    let app = mock_app();
    app.manage(registry);
    app.manage(metadata);
    let live = LiveNotes::with(app.handle(), SOON, dirs[1].path().join(DRAFTS));
    Desk { app, live, folder, ids: ids.to_vec(), _dirs: dirs }
}

impl Desk {
    fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.folder.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn versions(&self, workspace: usize, name: &str) -> usize {
        self.app.state::<MetadataStore>().list_document_versions(&self.ids[workspace], name, None, 10).unwrap().len()
    }

    fn type_first(&self, opened: &Opened, text: &str) {
        let edits: Edits = serde_json::from_value(serde_json::json!([[0, text], opened.snapshot.body.encode_utf16().count()])).unwrap();
        let pushed = self.live.notes.push(opened.note, opened.view, opened.snapshot.version, vec![edits]).unwrap().unwrap();
        assert!(matches!(pushed, Pushed::Taken { .. }));
    }

    fn hears(&self) -> Receiver<serde_json::Value> {
        let (heard, news) = channel();
        self.app.listen_any(LIVE_NOTE_EVENT, move |event| heard.send(serde_json::from_str(event.payload()).unwrap()).unwrap());
        news
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> =
            std::fs::read_dir(&self.folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

#[test]
fn a_save_goes_in_the_history_of_every_workspace_with_the_note() {
    let desk = desk();
    let path = desk.write("inner/Ìwé.md", "one\n");
    let opened = desk.live.open("main", &path).unwrap();
    desk.type_first(&opened, "typed ");
    desk.live.close("main", opened.note, opened.view);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "typed one\n");
    assert_eq!((desk.versions(0, "inner/Ìwé.md"), desk.versions(1, "Ìwé.md")), (1, 1));
}

#[test]
fn a_text_no_history_holds_goes_beside_the_file() {
    let desk = desk();
    let path = desk.write("todo.txt", "same\n");
    let opened = desk.live.open("main", &path).unwrap();
    desk.type_first(&opened, "mine ");
    std::fs::write(&path, "theirs\n").unwrap();
    desk.live.file_changed(&path);
    assert!(desk.live.notes.state(opened.note).unwrap().is_asking);
    assert_eq!(std::fs::read_to_string(desk.folder.join("todo (replaced).txt")).unwrap(), "theirs\n");
}

#[test]
fn tells_a_window_what_its_page_reads() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    let opened = desk.live.open("main", &path).unwrap();
    let news = desk.hears();
    desk.type_first(&opened, "typed ");
    let edited = news.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        edited,
        serde_json::json!({
            "note": opened.note, "kind": "edited",
            "news": { "from": 0, "updates": [{ "by": opened.view, "edits": [[0, "typed "], 4] }] },
        })
    );
    let state = news.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(state["state"], serde_json::json!({ "isUnsaved": true, "isAsking": false, "isGone": false, "error": null }));
}

#[test]
fn a_window_that_left_shows_nothing_and_its_notes_are_saved() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    let opened = desk.live.open("main", &path).unwrap();
    desk.type_first(&opened, "typed ");
    desk.live.window_left("main");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "typed one\n");
    assert!(desk.live.notes.state(opened.note).is_none());
}

#[test]
fn quitting_keeps_what_could_not_be_saved_beside_the_note_once() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    let opened = desk.live.open("main", &path).unwrap();
    desk.live.changing(&path, || std::fs::remove_file(&path)).unwrap();
    desk.type_first(&opened, "typed ");
    desk.live.save_for_quit();
    desk.live.save_for_quit();
    assert_eq!(desk.names(), ["a (unsaved changes).md", "inner"]);
}

#[test]
fn what_a_crash_left_goes_in_the_history() {
    let desk = desk();
    let path = desk.write("a.md", "new\n");
    desk.write(".a.md.compose-1", "old\n");
    desk.live.open("main", &path).unwrap();
    assert_eq!(desk.names(), ["a.md", "inner"]);
    assert_eq!(desk.versions(0, "a.md"), 1);
}

#[test]
fn a_file_that_is_too_large_or_no_text_is_said_to_be() {
    let desk = desk();
    let large = desk.write("large.md", vec![b'a'; 3 * 1024 * 1024]);
    let latin = desk.write("latin.md", b"caf\xe9");
    assert!(matches!(desk.live.open("main", &large), Err(FileError::TooLarge { .. })));
    assert!(matches!(desk.live.open("main", &latin), Err(FileError::NotUtf8)));
}

#[test]
fn a_file_outside_every_folder_opens_with_the_images_beside_it() {
    let desk = desk();
    let outside = TempDir::new().unwrap();
    let file = outside.path().canonicalize().unwrap().join("letter.md");
    std::fs::write(&file, "![](photo.png)").unwrap();
    let image = file.with_file_name("photo.png");
    std::fs::write(&image, "png").unwrap();

    let app = desk.app.handle();
    let external = ExternalFilesRegistry::default();
    external.init_from_dir(outside.path()).unwrap();
    let path = external.add(&file.to_string_lossy()).unwrap().path;
    app.manage(external);
    app.manage(LiveNotes::with(app, SOON, outside.path().join(DRAFTS)));
    let window = WebviewWindowBuilder::new(app, "main", Default::default()).build().unwrap();
    assert!(!app.asset_protocol_scope().is_allowed(&image));

    let file = TextFile::External { path };
    commands::live_note_open(file, window, app.state(), app.state(), app.state()).unwrap();
    assert!(app.asset_protocol_scope().is_allowed(&image));
}

#[test]
fn another_programs_change_to_a_file_outside_every_folder_is_heard() {
    let desk = desk();
    let outside = TempDir::new().unwrap();
    let file = outside.path().canonicalize().unwrap().join("letter.md");
    std::fs::write(&file, "one\n").unwrap();
    let app = desk.app.handle();
    app.manage(LiveNotes::with(app, SOON, outside.path().join(DRAFTS)));
    let live = app.state::<LiveNotes>();
    let opened = live.open_outside("main", &file).unwrap();
    let twice = live.open_outside("main-2", &file).unwrap();
    live.close("main-2", twice.note, twice.view);

    // As editors save: a new file takes the place of the old.
    let new = file.with_extension("tmp");
    std::fs::write(&new, "two\n").unwrap();
    std::fs::rename(&new, &file).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while live.notes.text(opened.note).as_deref() != Some("two\n") {
        assert!(std::time::Instant::now() < deadline, "the change was not heard");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_note_renamed_in_letter_case_alone_stays_one_note() {
    let desk = desk();
    let path = desk.write("plan.md", "one\n");
    let opened = desk.live.open("main", &path).unwrap();
    let to = desk.folder.join("Plan.md");
    desk.live.moving(&path, &to, || std::fs::rename(&path, &to)).unwrap();
    assert_eq!(desk.live.open("main", &to).unwrap().note, opened.note);
    desk.type_first(&opened, "x");
    desk.live.notes.save(opened.note);
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "xone\n");
    assert_eq!((desk.versions(0, "Plan.md"), desk.versions(0, "plan.md")), (1, 0));
}

#[cfg(unix)]
#[test]
fn a_link_to_a_note_elsewhere_has_a_history_and_moves_alone() {
    let desk = desk();
    let elsewhere = TempDir::new().unwrap();
    let file = elsewhere.path().canonicalize().unwrap().join("real.md");
    std::fs::write(&file, "one\n").unwrap();
    let link = desk.folder.join("link.md");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let opened = desk.live.open("main", &link).unwrap();
    desk.type_first(&opened, "x");
    desk.live.notes.save(opened.note);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "xone\n");
    assert_eq!(desk.versions(0, "link.md"), 1);

    let moved = desk.folder.join("moved.md");
    desk.live.moving(&link, &moved, || std::fs::rename(&link, &moved)).unwrap();
    desk.type_first(&desk.live.open("main", &moved).unwrap(), "y");
    desk.live.notes.save(opened.note);
    assert!(moved.is_symlink());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "yxone\n");
    assert_eq!((desk.versions(0, "link.md"), desk.versions(0, "moved.md")), (1, 1));
}

#[test]
fn a_text_goes_beside_the_note_when_its_history_fails() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    let keeping = Keeping::failing();
    keeping.replaced(&path, b"theirs").unwrap();
    assert_eq!(std::fs::read_to_string(desk.folder.join("a (replaced).md")).unwrap(), "theirs");
}

#[test]
fn typing_a_crash_left_of_a_deleted_note_is_in_a_file_one_can_see() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    desk.write(".gone.md.compose-1", "typed\n");
    desk.live.open("main", &path).unwrap();
    assert_eq!(std::fs::read_to_string(desk.folder.join("gone (unsaved changes).md")).unwrap(), "typed\n");
}

#[test]
fn what_a_crash_left_a_moment_ago_is_taken_later() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let young = desk.write(&format!(".a.md.compose-{now}"), "typed\n");
    desk.live.open("main", &path).unwrap();
    assert!(young.exists());
    std::fs::rename(&young, desk.folder.join(".a.md.compose-1")).unwrap();
    desk.live.open("main", &path).unwrap();
    assert!(!desk.folder.join(".a.md.compose-1").exists());
    assert_eq!(desk.versions(0, "a.md"), 1);
}

#[test]
fn typing_a_crash_left_is_in_a_file_beside_the_note_after_the_next_launch() {
    let desk = desk();
    let path = desk.write("a.md", "one\n");
    let opened = desk.live.open("main", &path).unwrap();
    desk.type_first(&opened, "mine ");
    std::fs::write(&path, "theirs\n").unwrap();
    desk.live.file_changed(&path);
    // The save that the typing waits for has been.
    std::thread::sleep(SOON.longest * 4);
    let drafts = desk._dirs[1].path().join(DRAFTS);
    assert_eq!(open_notes::drafts_left(&drafts).unwrap().len(), 1);

    // A crash ends the first run. Here it goes on, so the next has its own copy.
    let left = desk._dirs[1].path().join("left");
    std::fs::create_dir(&left).unwrap();
    for draft in open_notes::drafts_left(&drafts).unwrap() {
        // One may go as a newer takes its place.
        let _ = std::fs::copy(&draft, left.join(draft.file_name().unwrap()));
    }
    let _next = LiveNotes::with(desk.app.handle(), SOON, left.clone());
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !open_notes::drafts_left(&left).unwrap().is_empty() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(std::fs::read_to_string(desk.folder.join("a (unsaved changes).md")).unwrap(), "mine one\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs\n");
}

#[cfg(unix)]
#[test]
fn what_a_crash_left_beside_the_file_of_a_link_is_found() {
    let desk = desk();
    let elsewhere = TempDir::new().unwrap();
    let file = elsewhere.path().join("real.md");
    std::fs::write(&file, "new\n").unwrap();
    let left = elsewhere.path().join(".real.md.compose-1");
    std::fs::write(&left, "old\n").unwrap();
    let link = desk.folder.join("link.md");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    desk.live.open("main", &link).unwrap();
    assert!(!left.exists());
    assert_eq!(desk.versions(0, "link.md"), 1);
}

#[test]
fn what_is_typed_while_a_file_is_changed_is_put_together_with_the_change() {
    let desk = desk();
    let path = desk.write("a.md", "one\n\ntwo\n\nthree\n");
    let opened = desk.live.open("main", &path).unwrap();
    desk.live
        .changing(&path, || {
            desk.type_first(&opened, "typed ");
            // Long enough for a save, which waits.
            std::thread::sleep(Duration::from_millis(150));
            assert_eq!(std::fs::read_to_string(&path)?, "one\n\ntwo\n\nthree\n");
            std::fs::write(&path, "one\n\ntwo\n\nthree, changed\n")
        })
        .unwrap();
    desk.live.save_for_quit();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "typed one\n\ntwo\n\nthree, changed\n");
}
