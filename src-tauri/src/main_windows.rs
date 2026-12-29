//! Which main windows are open, the folder each shows, and the news they send
//! each other. Every window's page has a store of its own, so a change to what
//! two of them show is told to the others here.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::launch_window::Place;
use crate::paged::PagedDocuments;
use crate::workspace::{WindowFolders, WorkspaceList, WorkspaceRegistry};

/// The first window. Its configuration is every main window's.
pub const FIRST_LABEL: &str = "main";
/// The later ones are `main-2`, `main-3` and so on, as the capability file says.
const LATER_LABELS: &str = "main-";

pub const NEWS_EVENT: &str = "window-news";

pub fn is_main(label: &str) -> bool {
    label == FIRST_LABEL || label.starts_with(LATER_LABELS)
}

/// What the other windows are told. Most of it says only what to read again.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum News {
    Folders,
    OutsideFiles,
    Comments { workspace_id: String },
    Conversations { workspace_id: String },
    /// A file or folder is about to get a new path: what its folder's watch says
    /// of it until it has `Moved` is not another program's doing.
    Moving { from: String, to: String },
    Moved { from: String, to: String, is_done: bool },
    /// This window has the conversation another one asked for.
    ShowConversation { workspace_id: String, conversation_id: String },
}

/// What a main window shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// The folders of the window used last: at launch they are not read yet.
    LastUsed,
    /// None yet: its page asks the user for one.
    Choosing,
    Folders(WindowFolders),
}

impl Shown {
    pub fn only(id: &str) -> Self {
        Shown::Folders(WindowFolders::only(id))
    }

    pub fn folders(&self) -> Option<&WindowFolders> {
        match self {
            Shown::Folders(folders) => Some(folders),
            Shown::LastUsed | Shown::Choosing => None,
        }
    }

    /// `list` with the folders shown and the active one of them. With all of them
    /// gone it has the ones used last.
    pub fn activate_in(&self, list: &mut WorkspaceList) {
        match self {
            Shown::LastUsed => {}
            Shown::Choosing => {
                list.active_workspace_id = None;
                list.shown_workspace_ids.clear();
            }
            Shown::Folders(folders) => {
                let is_there = |id: &str| list.workspaces.iter().any(|workspace| workspace.id == id);
                if let Some(folders) = folders.clone().keeping(is_there) {
                    list.active_workspace_id = Some(folders.active().to_owned());
                    list.shown_workspace_ids = folders.shown().to_vec();
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct MainWindow {
    label: String,
    shown: Shown,
}

/// The open main windows, the one used last at the end.
#[derive(Default)]
pub struct MainWindows {
    open: Mutex<Vec<MainWindow>>,
    opened_so_far: AtomicU64,
    has_restored: AtomicBool,
}

fn add_to(open: &mut Vec<MainWindow>, so_far: &AtomicU64, shown: Shown, place: Place) -> String {
    let number = so_far.fetch_add(1, Ordering::SeqCst) + 1;
    let label = if open.is_empty() { FIRST_LABEL.to_owned() } else { format!("{LATER_LABELS}{number}") };
    let window = MainWindow { label: label.clone(), shown };
    match place {
        Place::InFront => open.push(window),
        Place::Behind => open.insert(0, window),
    }
    label
}

fn folders_in<'a>(windows: impl Iterator<Item = &'a MainWindow>) -> Vec<WindowFolders> {
    windows.filter_map(|window| window.shown.folders().cloned()).collect()
}

impl MainWindows {
    fn open(&self) -> MutexGuard<'_, Vec<MainWindow>> {
        self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Counts a new window among the open ones, and gives its label. None is
    /// given twice while others are open: the end of the old window could then be
    /// taken for the new one's.
    pub fn add(&self, shown: Shown, place: Place) -> String {
        add_to(&mut self.open(), &self.opened_so_far, shown, place)
    }

    /// The same, when there is none: of two that ask at once, one gets a label.
    pub fn add_first(&self) -> Option<String> {
        let mut open = self.open();
        open.is_empty().then(|| add_to(&mut open, &self.opened_so_far, Shown::LastUsed, Place::InFront))
    }

    /// Whether the windows of the last run are still to be opened. Once a run.
    pub fn begins_to_restore(&self) -> bool {
        !self.has_restored.swap(true, Ordering::SeqCst)
    }

    pub fn came_to_front(&self, label: &str) {
        let mut open = self.open();
        if let Some(at) = open.iter().position(|window| window.label == label) {
            let window = open.remove(at);
            open.push(window);
        }
    }

    pub fn shows(&self, label: &str, folders: WindowFolders) {
        if let Some(window) = self.open().iter_mut().find(|window| window.label == label) {
            window.shown = Shown::Folders(folders);
        }
    }

    pub fn closed(&self, label: &str) {
        self.open().retain(|window| window.label != label);
    }

    pub fn front(&self) -> Option<String> {
        self.open().last().map(|window| window.label.clone())
    }

    pub fn is_front(&self, label: &str) -> bool {
        self.front().as_deref() == Some(label)
    }

    pub fn labels_from_the_front(&self) -> Vec<String> {
        self.open().iter().rev().map(|window| window.label.clone()).collect()
    }

    /// None for a window that is not a main one.
    pub fn shown_in(&self, label: &str) -> Option<Shown> {
        self.open().iter().find(|window| window.label == label).map(|window| window.shown.clone())
    }

    pub fn folders_of(&self, label: &str) -> Option<WindowFolders> {
        self.shown_in(label)?.folders().cloned()
    }

    pub fn is_shown_by_another(&self, label: &str, workspace_id: &str) -> bool {
        self.folders_of_others(label).iter().any(|id| id == workspace_id)
    }

    pub fn folders_of_others(&self, label: &str) -> Vec<String> {
        let others = folders_in(self.open().iter().filter(|window| window.label != label));
        others.iter().flat_map(|folders| folders.shown().to_vec()).collect()
    }

    /// The folders of each window that has any, the front one's last.
    pub fn folders(&self) -> Vec<WindowFolders> {
        folders_in(self.open().iter())
    }

    fn others(&self, label: &str) -> Vec<String> {
        self.open().iter().filter(|window| window.label != label).map(|window| window.label.clone()).collect()
    }
}

/// Tells every main window but `window`.
pub fn tell_others<R: Runtime>(window: &WebviewWindow<R>, news: News) {
    for label in window.state::<MainWindows>().others(window.label()) {
        tell(window.app_handle(), &label, &news);
    }
}

pub fn tell<R: Runtime>(app: &AppHandle<R>, label: &str, news: &News) {
    if let Err(error) = app.emit_to(label, NEWS_EVENT, news) {
        eprintln!("window news: could not tell {label}: {error}");
    }
}

/// An event for the window the user is in.
pub fn emit_to_front<R: Runtime>(app: &AppHandle<R>, event: &str) {
    let Some(label) = app.state::<MainWindows>().front() else { return };
    if let Err(error) = app.emit_to(label.as_str(), event, ()) {
        eprintln!("main windows: could not send {event} to {label}: {error}");
    }
}

/// Whether `window` is the one that opens what was handed to the app from outside.
/// Another that asks first, as it starts, leaves it to the front one.
pub fn opens_from_outside<R: Runtime>(window: &WebviewWindow<R>, event: &str) -> bool {
    let is_front = window.state::<MainWindows>().is_front(window.label());
    if !is_front {
        emit_to_front(window.app_handle(), event);
    }
    is_front
}

/// Runs `work`, which moves the file or folder `from` to `to`, and lets the other
/// windows follow it.
pub fn moving<R: Runtime, T, E>(window: &WebviewWindow<R>, from: &Path, to: &Path, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let names = || (from.to_string_lossy().into_owned(), to.to_string_lossy().into_owned());
    let (before, after) = names();
    tell_others(window, News::Moving { from: before, to: after });
    let done = window.state::<PagedDocuments>().moving(from, to, work);
    let (before, after) = names();
    tell_others(window, News::Moved { from: before, to: after, is_done: done.is_ok() });
    done
}

/// The folders the other main windows show.
#[tauri::command]
pub fn window_folders_elsewhere<R: Runtime>(window: WebviewWindow<R>, windows: tauri::State<'_, MainWindows>) -> Vec<String> {
    windows.folders_of_others(window.label())
}

/// `list` as this window has it: its own folders are the ones shown, and none is
/// while it asks for one.
pub fn list_for<R: Runtime>(window: &WebviewWindow<R>, mut list: WorkspaceList) -> WorkspaceList {
    if let Some(shown) = window.state::<MainWindows>().shown_in(window.label()) {
        shown.activate_in(&mut list);
    }
    list
}

/// `window` shows these folders from now on.
pub fn show_folders<R: Runtime>(window: &WebviewWindow<R>, folders: WindowFolders) {
    name_after_folders(window, &folders);
    window.state::<MainWindows>().shows(window.label(), folders);
    remember(window.app_handle());
}

/// The title is not drawn, but it tells the windows apart in the Window menu,
/// Mission Control and to a screen reader.
pub fn name_after_folders<R: Runtime>(window: &WebviewWindow<R>, folders: &WindowFolders) {
    let Ok(list) = window.state::<WorkspaceRegistry>().list() else { return };
    let name_of = |id: &String| list.workspaces.iter().find(|workspace| workspace.id == *id).map(|workspace| workspace.name.as_str());
    let names: Vec<&str> = folders.shown().iter().filter_map(name_of).collect();
    if !names.is_empty() {
        let _ = window.set_title(&names.join(", "));
    }
}

/// Keeps the folders of each window, for the next launch. The last window's
/// stay when it closes: Compose opens there again.
pub fn remember<R: Runtime>(app: &AppHandle<R>) {
    let folders = app.state::<MainWindows>().folders();
    if folders.is_empty() {
        return;
    }
    if let Err(error) = app.state::<WorkspaceRegistry>().set_windows(folders) {
        eprintln!("main windows: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_window_in_front_is_the_front_one() {
        let windows = with_two();
        assert!(windows.is_front("main-2") && !windows.is_front("main"));
        windows.came_to_front("main");
        assert!(windows.is_front("main") && !windows.is_front("main-2"));
    }

    fn folder(id: &str) -> Shown {
        Shown::only(id)
    }

    fn each_alone(ids: &[&str]) -> Vec<WindowFolders> {
        ids.iter().map(|id| WindowFolders::only(id)).collect()
    }

    fn notes_and_thesis() -> WindowFolders {
        let mut folders = WindowFolders::only("notes");
        folders.add("thesis");
        folders
    }

    fn with_two() -> MainWindows {
        let windows = MainWindows::default();
        assert_eq!(windows.add(folder("notes"), Place::InFront), "main");
        assert_eq!(windows.add(folder("thesis"), Place::InFront), "main-2");
        windows
    }

    #[test]
    fn the_window_used_last_is_the_front_one() {
        let windows = with_two();
        assert_eq!(windows.front().as_deref(), Some("main-2"));
        windows.came_to_front("main");
        assert_eq!(windows.front().as_deref(), Some("main"));
        assert_eq!(windows.folders(), each_alone(&["thesis", "notes"]));
        windows.closed("main");
        assert_eq!(windows.front().as_deref(), Some("main-2"));
    }

    #[test]
    fn a_window_opened_behind_leaves_the_front_one_in_front() {
        let windows = with_two();
        windows.add(folder("notes"), Place::Behind);
        assert_eq!(windows.front().as_deref(), Some("main-2"));
        assert_eq!(windows.folders(), each_alone(&["notes", "notes", "thesis"]));
    }

    #[test]
    fn each_window_shows_its_own_folder() {
        let windows = with_two();
        assert!(!windows.is_shown_by_another("main", "notes"));
        windows.shows("main-2", notes_and_thesis());
        assert!(windows.is_shown_by_another("main", "notes"));
        assert_eq!(windows.folders_of_others("main"), ["notes", "thesis"], "each of the folders it shows together");
        assert_eq!(windows.folders_of("main"), Some(WindowFolders::only("notes")));
        windows.shows("capture", WindowFolders::only("notes"));
        assert_eq!(windows.folders_of("capture"), None, "the quick note is no main window");
    }

    #[test]
    fn a_window_that_asks_for_a_folder_has_none_to_remember_until_one_is_chosen() {
        let windows = with_two();
        let asking = windows.add(Shown::Choosing, Place::InFront);
        assert_eq!(windows.shown_in(&asking), Some(Shown::Choosing));
        assert_eq!(windows.folders(), each_alone(&["notes", "thesis"]));
        assert_eq!(windows.folders_of_others(&asking), ["notes", "thesis"]);
        windows.shows(&asking, WindowFolders::only("notes"));
        assert_eq!(windows.folders(), each_alone(&["notes", "thesis", "notes"]));
        assert_eq!(windows.folders_of_others(&asking), ["notes", "thesis"]);
    }

    #[test]
    fn a_list_has_the_folders_the_window_shows() {
        let active = |shown: Shown| {
            let record = |id: &str| crate::workspace::WorkspaceRecord {
                id: id.to_owned(),
                name: id.to_owned(),
                path: format!("/{id}"),
                tabs: None,
                last_opened_at: None,
            };
            let mut list = WorkspaceList {
                active_workspace_id: Some("notes".to_owned()),
                shown_workspace_ids: vec!["notes".to_owned()],
                onboarding: Default::default(),
                workspaces: vec![record("notes"), record("thesis")],
            };
            shown.activate_in(&mut list);
            (list.active_workspace_id.unwrap_or_default(), list.shown_workspace_ids.join(" "))
        };
        let has = |active: &str, shown: &str| (active.to_owned(), shown.to_owned());
        assert_eq!(active(Shown::LastUsed), has("notes", "notes"));
        assert_eq!(active(Shown::Choosing), has("", ""));
        assert_eq!(active(folder("thesis")), has("thesis", "thesis"));
        assert_eq!(active(folder("gone")), has("notes", "notes"));
        assert_eq!(active(Shown::Folders(notes_and_thesis())), has("notes", "notes thesis"));
    }

    #[test]
    fn a_label_is_not_given_again_while_a_window_is_open() {
        let windows = with_two();
        windows.closed("main-2");
        assert_eq!(windows.add(Shown::LastUsed, Place::InFront), "main-3");
        windows.closed("main-3");
        windows.closed("main");
        assert_eq!(windows.add(Shown::LastUsed, Place::InFront), "main", "with none open it is the first again");
    }

    #[test]
    fn one_window_opens_however_many_ask_for_the_first() {
        let windows = MainWindows::default();
        let given: Vec<_> = std::thread::scope(|scope| {
            let asking: Vec<_> = (0..8).map(|_| scope.spawn(|| windows.add_first())).collect();
            asking.into_iter().filter_map(|one| one.join().unwrap()).collect()
        });
        assert_eq!(given, ["main"]);
        assert_eq!(windows.others("none"), ["main"]);
    }

    #[test]
    fn every_later_window_has_the_permissions_of_the_first() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).expect("the capability file");
        assert_eq!(capability["windows"], serde_json::json!([FIRST_LABEL, format!("{LATER_LABELS}*")]));
        assert!(is_main("main") && is_main("main-2") && !is_main("capture"));
    }

    #[test]
    fn news_is_spelled_as_the_page_reads_it() {
        let news = News::ShowConversation { workspace_id: "w".to_owned(), conversation_id: "c".to_owned() };
        assert_eq!(
            serde_json::to_value(news).expect("json"),
            serde_json::json!({ "kind": "showConversation", "workspaceId": "w", "conversationId": "c" })
        );
        assert_eq!(serde_json::to_value(News::OutsideFiles).expect("json"), serde_json::json!({ "kind": "outsideFiles" }));
    }
}
