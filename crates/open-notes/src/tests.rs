use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use live_note::{Choice, Edits, Format, Pushed};

use crate::file;
use crate::note::locked;
use crate::{Host, News, NoteId, NoteState, OpenNotes, Opened, Timing};

#[derive(Default)]
struct Heard {
    news: Vec<News>,
    states: Vec<NoteState>,
    saved: Vec<String>,
    replaced: Vec<String>,
    left: Vec<String>,
}

#[derive(Clone, Default)]
struct Listener(Arc<Mutex<Heard>>);

impl Host for Listener {
    fn format(&self, path: &Path) -> Format {
        if path.extension().is_some_and(|extension| extension == "txt") { Format::PlainText } else { Format::Markdown }
    }
    fn edited(&self, _: NoteId, news: News) {
        locked(&self.0).news.push(news);
    }
    fn state_changed(&self, _: NoteId, state: NoteState) {
        locked(&self.0).states.push(state);
    }
    fn saved(&self, _: &Path, text: &str) {
        locked(&self.0).saved.push(text.to_owned());
    }
    fn replaced(&self, _: &Path, text: &[u8]) {
        locked(&self.0).replaced.push(String::from_utf8_lossy(text).into_owned());
    }
    fn left(&self, _: &Path, text: &str) -> io::Result<()> {
        locked(&self.0).left.push(text.to_owned());
        Ok(())
    }
    fn may_read(&self, path: &Path) -> bool {
        path.metadata().is_ok_and(|file| file.len() < 100_000)
    }
}

const SOON: Timing = Timing { quiet: Duration::from_millis(20), longest: Duration::from_millis(100) };
const NEVER: Timing = Timing { quiet: Duration::from_secs(600), longest: Duration::from_secs(600) };

struct Desk {
    _dirs: [tempfile::TempDir; 2],
    drafts: PathBuf,
    folder: PathBuf,
    notes: OpenNotes<Listener>,
    heard: Listener,
}

impl Desk {
    fn new(timing: Timing) -> Self {
        let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let heard = Listener::default();
        let folder = dirs[0].path().canonicalize().unwrap();
        let drafts = dirs[1].path().join("drafts");
        let notes = OpenNotes::new(heard.clone(), timing, drafts.clone());
        Self { _dirs: dirs, drafts, folder, notes, heard }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.folder.join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn open(&self, path: &Path) -> Opened {
        self.notes.open::<io::Error>(path, |path| fs::read_to_string(path)).unwrap()
    }

    /// Types `text` at the UTF-16 place `at`, with nothing else going on.
    fn type_at(&self, opened: &Opened, at: usize, text: &str) {
        assert!(self.try_type_at(opened, at, text));
    }

    /// `false` when another edit came first.
    fn try_type_at(&self, opened: &Opened, at: usize, text: &str) -> bool {
        // Any version past the newest is answered with the whole text.
        let Pushed::TooFarBehind { snapshot, .. } = self.notes.since(opened.note, opened.view, u64::MAX).unwrap() else { panic!("no text") };
        let edits = edits(snapshot.body.encode_utf16().count(), at, text);
        let pushed = self.notes.push(opened.note, opened.view, snapshot.version, vec![edits]).unwrap().unwrap();
        matches!(pushed, Pushed::Taken { .. })
    }
}

fn edits(length: usize, at: usize, text: &str) -> Edits {
    let mut change = vec![serde_json::json!(0)];
    change.extend(text.split('\n').map(Into::into));
    let mut sections = vec![serde_json::Value::from(change)];
    if at > 0 {
        sections.insert(0, at.into());
    }
    if length > at {
        sections.push((length - at).into());
    }
    serde_json::from_value(sections.into()).unwrap()
}

fn eventually(what: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !what() {
        assert!(Instant::now() < end, "it did not happen in time");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_note_renamed_to_plain_text_is_shown_whole_and_back() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "---\nk: 1\n---\none\n");
    let opened = desk.open(&path);
    let shown = || match desk.notes.since(opened.note, opened.view, u64::MAX).unwrap() {
        Pushed::TooFarBehind { snapshot, .. } => (snapshot.head, snapshot.body),
        other => panic!("{other:?}"),
    };
    let plain = desk.folder.join("a.txt");
    desk.notes.moving(&path, &plain, || fs::rename(&path, &plain)).unwrap();
    assert_eq!(shown(), (String::new(), "---\nk: 1\n---\none\n".to_owned()));
    assert!(!desk.notes.state(opened.note).unwrap().is_unsaved);
    desk.type_at(&opened, 13, "x");
    desk.notes.moving(&plain, &path, || fs::rename(&plain, &path)).unwrap();
    assert_eq!(shown(), ("---\nk: 1\n---\n".to_owned(), "xone\n".to_owned()));
    desk.notes.save(opened.note);
    assert_eq!(text(&path), "---\nk: 1\n---\nxone\n");
}

#[test]
fn saves_a_moment_after_typing_and_tells_every_window() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 3, " ọ̀rọ̀");
    eventually(|| text(&path) == "one ọ̀rọ̀\n");
    eventually(|| desk.notes.state(opened.note) == Some(NoteState::default()));
    let heard = locked(&desk.heard.0);
    assert_eq!(heard.news.len(), 1);
    assert_eq!(heard.saved, ["one ọ̀rọ̀\n"]);
    assert_eq!(heard.replaced, [""; 0]);
    assert_eq!(heard.states.iter().map(|state| state.is_unsaved).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn saves_while_the_typing_does_not_stop() {
    let desk = Desk::new(Timing { quiet: Duration::from_secs(600), longest: Duration::from_millis(30) });
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    eventually(|| text(&path) == "xone\n");
}

#[cfg(unix)]
#[test]
fn is_one_note_whatever_way_leads_to_it() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let other = desk.folder.join("link");
    std::os::unix::fs::symlink(&desk.folder, &other).unwrap();
    let (first, second) = (desk.open(&path), desk.open(&other.join("a.md")));
    assert_eq!(first.note, second.note);
    assert_ne!(first.view, second.view);
}

#[test]
fn lets_a_note_go_with_its_last_window_and_saves_it_first() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let (first, second) = (desk.open(&path), desk.open(&path));
    desk.type_at(&first, 0, "x");
    desk.notes.close(first.note, first.view);
    assert!(desk.notes.state(second.note).is_some());
    desk.notes.close(second.note, second.view);
    assert_eq!(text(&path), "xone\n");
    assert!(desk.notes.state(second.note).is_none());
}

#[test]
fn puts_an_edit_from_another_program_with_ours() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n\ntwo\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    desk.write("a.md", "one\n\ntwo, theirs\n");
    desk.notes.file_changed(&path);
    eventually(|| text(&path) == "xone\n\ntwo, theirs\n");
    assert_eq!(desk.notes.text(opened.note).unwrap(), "xone\n\ntwo, theirs\n");
}

#[test]
fn finds_an_edit_that_landed_just_before_the_save() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n\ntwo\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    // No word of it reaches Compose before the save.
    desk.write("a.md", "one\n\ntwo, theirs\n");
    desk.notes.save(opened.note);
    assert_eq!(locked(&desk.heard.0).replaced, ["one\n\ntwo, theirs\n"]);
    desk.notes.save(opened.note);
    assert_eq!(text(&path), "xone\n\ntwo, theirs\n");
}

#[test]
fn asks_about_one_line_changed_twice_and_loses_neither() {
    for (choice, expected) in [(Choice::Mine, "xone\n"), (Choice::Theirs, "one, theirs\n")] {
        let desk = Desk::new(NEVER);
        let path = desk.write("a.md", "one\n");
        let opened = desk.open(&path);
        desk.type_at(&opened, 0, "x");
        desk.write("a.md", "one, theirs\n");
        desk.notes.file_changed(&path);
        assert!(desk.notes.state(opened.note).unwrap().is_asking);
        desk.notes.save(opened.note);
        assert_eq!(text(&path), "one, theirs\n", "nothing is saved while the user is asked");
        assert_eq!(desk.notes.resolve(opened.note, choice), Some(NoteState::default()));
        assert_eq!(text(&path), expected);
        assert!(locked(&desk.heard.0).replaced.contains(&"one, theirs\n".to_owned()));
    }
}

#[test]
fn only_the_user_brings_a_deleted_file_back() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    fs::remove_file(&path).unwrap();
    desk.notes.file_changed(&path);
    assert!(desk.notes.state(opened.note).unwrap().is_gone);
    desk.type_at(&opened, 0, "x");
    std::thread::sleep(SOON.longest * 2);
    assert!(!path.exists());
    assert_eq!(desk.notes.save_all(), [(path.clone(), "xone\n".to_owned())]);
    assert!(desk.notes.save_if_there(opened.note).unwrap().is_unsaved);
    assert!(!path.exists());
    assert_eq!(desk.notes.save(opened.note), Some(NoteState::default()));
    assert_eq!(text(&path), "xone\n");
}

#[test]
fn brings_back_a_deleted_note_with_nothing_unsaved() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    fs::remove_file(&path).unwrap();
    desk.notes.file_changed(&path);
    assert_eq!(desk.notes.save(opened.note), Some(NoteState::default()));
    assert_eq!(text(&path), "one\n");
}

#[test]
fn a_note_closed_without_saving_is_let_go() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    fs::remove_file(&path).unwrap();
    desk.notes.file_changed(&path);
    desk.type_at(&opened, 0, "x");
    desk.notes.discard(opened.note, opened.view);
    assert_eq!(desk.notes.state(opened.note), None);
    assert_eq!(desk.notes.save_all(), []);
    assert!(!path.exists());
}

#[test]
fn a_note_another_window_shows_keeps_its_text_when_one_discards_it() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let (first, second) = (desk.open(&path), desk.open(&path));
    desk.type_at(&first, 0, "x");
    desk.notes.discard(first.note, first.view);
    assert_eq!(desk.notes.text(second.note).unwrap(), "xone\n");
    eventually(|| text(&path) == "xone\n");
}

#[test]
fn a_question_closed_without_saving_keeps_the_text_of_the_file() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "my ");
    fs::write(&path, "their one\n").unwrap();
    desk.notes.file_changed(&path);
    assert!(desk.notes.state(opened.note).unwrap().is_asking);
    desk.notes.discard(opened.note, opened.view);
    assert_eq!(desk.notes.state(opened.note), None);
    assert_eq!(text(&path), "their one\n");
}

#[test]
fn a_note_goes_where_its_folder_goes() {
    let desk = Desk::new(NEVER);
    let (from, to) = (desk.folder.join("from"), desk.folder.join("to"));
    fs::create_dir(&from).unwrap();
    let path = desk.write("from/a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    desk.notes.moving(&from, &to, || fs::rename(&from, &to)).unwrap();
    desk.notes.save(opened.note);
    assert_eq!(text(&to.join("a.md")), "xone\n");
    assert!(!from.exists());
    desk.notes.moving(&to.join("a.md"), &to.join("b.md"), || fs::rename(to.join("a.md"), to.join("b.md"))).unwrap();
    desk.type_at(&opened, 0, "y");
    desk.notes.save(opened.note);
    assert_eq!(text(&to.join("b.md")), "yxone\n");
}

#[test]
fn a_move_that_fails_leaves_the_note_where_it_is() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    let moved = desk.notes.moving(&path, &desk.folder.join("b.md"), || Err::<(), _>("no"));
    assert_eq!(moved, Err("no"));
    desk.type_at(&opened, 0, "x");
    desk.notes.save(opened.note);
    assert_eq!(text(&path), "xone\n");
}

#[cfg(unix)]
#[test]
fn says_why_a_save_failed_and_keeps_the_text() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    fs::set_permissions(&desk.folder, fs::Permissions::from_mode(0o500)).unwrap();
    let state = desk.notes.save(opened.note).unwrap();
    fs::set_permissions(&desk.folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(state.is_unsaved && state.error.is_some(), "{state:?}");
    assert_eq!(desk.notes.save(opened.note), Some(NoteState::default()));
    assert_eq!(text(&path), "xone\n");
}

/// Another program and the user write the same note as fast as they can, each
/// in its own part of it. Every mark either wrote is in the end in the file, or
/// where the user can get it back. The other program may itself write over a save
/// it has not read, which looks like someone deleting the text: those marks, and
/// no others, may be missing.
#[test]
fn loses_nothing_when_both_write_at_once() {
    let desk = Desk::new(Timing { quiet: Duration::from_millis(1), longest: Duration::from_millis(3) });
    let path = desk.write("a.md", "mine\n\nkept\n\ntheirs\n");
    let opened = desk.open(&path);
    let overwritten = Mutex::new(Vec::new());
    // It read the note while a save had taken its last mark out, and wrote on from there.
    let has_missed_its_own = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for mark in 0..150 {
                let read = text(&path);
                if (0..mark).any(|earlier| !read.contains(&format!("T{earlier}\n"))) {
                    has_missed_its_own.store(true, Ordering::Relaxed);
                }
                let found = file::replace(&path, &format!("{read}T{mark}\n")).unwrap().unwrap();
                let found = String::from_utf8(found).unwrap();
                locked(&overwritten).extend((0..150).filter(|mark| {
                    let typed = format!("M{mark}\n");
                    found.contains(&typed) && !read.contains(&typed)
                }));
                desk.notes.file_changed(&path);
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        for mark in 0..150 {
            while !desk.try_type_at(&opened, 0, &format!("M{mark}\n")) {}
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    desk.notes.file_changed(&path);
    // Either way both changed the same place, so Compose may ask.
    if desk.notes.state(opened.note).unwrap().is_asking {
        assert!(!locked(&overwritten).is_empty() || has_missed_its_own.load(Ordering::Relaxed));
        desk.notes.resolve(opened.note, Choice::Mine);
    }
    eventually(|| desk.notes.state(opened.note) == Some(NoteState::default()) && text(&path) == desk.notes.text(opened.note).unwrap());
    let end = text(&path);
    let overwritten = locked(&overwritten).clone();
    assert!(overwritten.len() < 75, "too little is checked: {}", overwritten.len());
    let kept: Vec<String> = locked(&desk.heard.0).replaced.clone();
    for mark in 0..150 {
        let times = end.matches(&format!("M{mark}\n")).count();
        assert!(times == 1 || times == 0 && overwritten.contains(&mark), "M{mark} is there {times} times, overwritten {overwritten:?}");
        let theirs = format!("T{mark}\n");
        assert!(end.contains(&theirs) || kept.iter().any(|text| text.contains(&theirs)), "T{mark}");
    }
}

#[test]
fn a_deleted_note_goes_with_its_last_typing_and_stays_gone() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "typed ");
    let trash = desk.folder.join("trash");
    desk.notes.changing(&path, || fs::rename(&path, &trash)).unwrap();
    assert_eq!(text(&trash), "typed one\n");
    desk.type_at(&opened, 0, "later ");
    std::thread::sleep(Duration::from_millis(150));
    assert!(!path.exists());
    assert_eq!(desk.notes.state(opened.note).unwrap(), NoteState { is_unsaved: true, is_gone: true, ..NoteState::default() });
    // Put back, as by undo.
    fs::rename(&trash, &path).unwrap();
    desk.notes.file_changed(&path);
    eventually(|| text(&path) == "later typed one\n");
}

#[test]
fn a_change_with_no_event_is_found() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    fs::write(&path, "two\n").unwrap();
    desk.notes.look_at_files();
    assert_eq!(desk.notes.text(opened.note).unwrap(), "two\n");
}

/// The texts kept for a crash, without the paths of their notes.
fn drafts(desk: &Desk) -> Vec<String> {
    let drafts = crate::drafts_left(&desk.drafts).unwrap();
    // One may go as it is read.
    let texts = drafts.iter().filter_map(|draft| fs::read_to_string(draft).ok());
    texts.filter_map(|content| Some(content.split_once('\0')?.1.to_owned())).collect()
}

#[test]
fn a_new_file_where_a_closed_note_was_deleted_is_another_note() {
    let desk = Desk::new(NEVER);
    let path = desk.write("Untitled.md", "old\n");
    let opened = desk.open(&path);
    desk.notes.changing(&path, || fs::remove_file(&path)).unwrap();
    desk.type_at(&opened, 0, "late ");
    desk.notes.close(opened.note, opened.view);
    desk.write("Untitled.md", "new\n");
    let new = desk.open(&path);
    assert_eq!((new.snapshot.body.as_str(), new.state), ("new\n", NoteState::default()));
    assert_eq!(locked(&desk.heard.0).left, ["late old\n"]);
    assert_eq!(drafts(&desk), [""; 0]);
}

#[test]
fn discarded_typing_is_not_saved_by_a_save_that_waits() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    desk.notes.discard(opened.note, opened.view);
    std::thread::sleep(SOON.longest * 2);
    assert_eq!(text(&path), "one\n");
}

#[test]
fn typing_that_cannot_go_in_the_file_is_on_the_disk() {
    let desk = Desk::new(SOON);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "my ");
    desk.write("a.md", "their one\n");
    desk.notes.file_changed(&path);
    assert!(desk.notes.state(opened.note).unwrap().is_asking);
    desk.type_at(&opened, 0, "more of ");
    eventually(|| drafts(&desk) == ["more of my one\n"]);
    desk.notes.resolve(opened.note, Choice::Mine);
    assert_eq!(text(&path), "more of my one\n");
    assert_eq!(drafts(&desk), [""; 0]);

    desk.notes.changing(&path, || fs::remove_file(&path)).unwrap();
    desk.type_at(&opened, 0, "still ");
    eventually(|| drafts(&desk) == ["still more of my one\n"]);
    assert_eq!(desk.notes.save_all().len(), 1);
    desk.notes.is_kept(&path);
    assert_eq!(drafts(&desk), [""; 0]);
}

#[test]
fn typing_leaves_no_draft_while_it_can_be_saved() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    desk.notes.look_at_files();
    desk.notes.save(opened.note);
    assert_eq!(drafts(&desk), [""; 0]);
}

#[test]
fn a_note_goes_where_its_file_went_when_the_move_failed_later() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let to = desk.folder.join("b.md");
    let opened = desk.open(&path);
    let moved = desk.notes.moving(&path, &to, || {
        fs::rename(&path, &to).unwrap();
        Err::<(), _>("no history")
    });
    assert_eq!(moved, Err("no history"));
    desk.type_at(&opened, 0, "x");
    desk.notes.save(opened.note);
    assert_eq!(text(&to), "xone\n");
    assert!(!path.exists());
}

#[test]
fn a_file_that_grew_too_large_is_left_alone_until_a_save() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    let large = "line\n".repeat(50_000);
    fs::write(&path, &large).unwrap();
    desk.notes.file_changed(&path);
    assert_eq!(desk.notes.text(opened.note).unwrap(), "one\n");
    assert_eq!(desk.notes.state(opened.note), Some(NoteState::default()));
}

#[test]
fn a_file_back_where_a_closed_note_was_is_another_note_when_it_is_heard_of_first() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "old\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "typed ");
    fs::remove_file(&path).unwrap();
    desk.notes.close(opened.note, opened.view);
    assert_eq!(locked(&desk.heard.0).left, ["typed old\n"]);
    assert_eq!(desk.notes.state(opened.note), None);
    desk.write("a.md", "new\n");
    desk.notes.file_changed(&path);
    let new = desk.open(&path);
    assert_eq!((new.snapshot.body.as_str(), new.state), ("new\n", NoteState::default()));
}

#[test]
fn a_question_about_a_file_since_deleted_can_be_closed_without_saving() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "my ");
    desk.write("a.md", "their one\n");
    desk.notes.file_changed(&path);
    fs::remove_file(&path).unwrap();
    desk.notes.save_all();
    desk.notes.discard(opened.note, opened.view);
    assert_eq!(desk.notes.state(opened.note), None);
    assert_eq!(desk.notes.save_all(), []);
    assert_eq!(drafts(&desk), [""; 0]);
    assert!(locked(&desk.heard.0).left.is_empty());
}

#[cfg(unix)]
#[test]
fn typing_in_a_folder_that_takes_no_files_is_on_the_disk() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "x");
    fs::set_permissions(&desk.folder, fs::Permissions::from_mode(0o500)).unwrap();
    desk.notes.save(opened.note);
    fs::set_permissions(&desk.folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(drafts(&desk), ["xone\n"]);
    let names: Vec<_> = fs::read_dir(&desk.folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["a.md"], "nothing is left among the user's notes");
}

#[test]
fn closing_a_question_without_saving_puts_their_text_back_when_a_save_took_its_place() {
    let desk = Desk::new(NEVER);
    let path = desk.write("a.md", "one\n");
    let opened = desk.open(&path);
    desk.type_at(&opened, 0, "my ");
    desk.write("a.md", "their one\n");
    // The save finds it, with no word of it before.
    desk.notes.save(opened.note);
    assert!(desk.notes.state(opened.note).unwrap().is_asking);
    desk.notes.discard(opened.note, opened.view);
    assert_eq!(text(&path), "their one\n");
    assert_eq!(desk.notes.state(opened.note), None);
    assert_eq!(drafts(&desk), [""; 0]);
}

#[test]
fn a_question_nobody_sees_is_handed_over_when_its_file_goes() {
    for is_ours in [true, false] {
        let desk = Desk::new(NEVER);
        let path = desk.write("a.md", "one\n");
        let opened = desk.open(&path);
        desk.type_at(&opened, 0, "my ");
        desk.write("a.md", "their one\n");
        desk.notes.file_changed(&path);
        desk.notes.close(opened.note, opened.view);
        assert!(desk.notes.state(opened.note).is_some(), "it is still to be answered");
        if is_ours {
            desk.notes.changing(&path, || fs::remove_file(&path)).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
            desk.notes.file_changed(&path);
        }
        assert_eq!(locked(&desk.heard.0).left, ["my one\n"]);
        desk.write("a.md", "new\n");
        assert_eq!(desk.open(&path).snapshot.body, "new\n");
    }
}
