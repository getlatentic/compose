//! Show a main window when the app inside it is finished drawing.
//!
//! A web view cannot paint its first frame until its bundle has loaded and
//! rendered, so a window that is visible from the start has to show *something*
//! in the meantime — which is what a skeleton is, and what a launch that
//! assembles itself in front of the reader is made of. A native app shows
//! nothing and then a finished window; this does the same.
//!
//! The deadline is the whole safety of it. The front end may be slow (a cold
//! vault), may fail, or may never run at all — a WKWebView whose window is
//! never visible is not guaranteed to execute the page's JavaScript. Past the
//! deadline the window is shown regardless, which is exactly the old behaviour:
//! the skeleton, and the app filling into it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};

/// How long the window stays hidden waiting to be told the app is drawn. Long
/// enough to cover a warm launch with room to spare, short enough that a launch
/// which is going badly still puts something on screen promptly.
const READY_DEADLINE: Duration = Duration::from_millis(900);

const DEADLINES: u32 = 10;

/// Where a window goes among the others when it is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    InFront,
    Behind,
}

static LAUNCHES: LazyLock<Launches> = LazyLock::new(Launches::default);

/// The windows not shown yet. Each is shown once, by whichever of its own drawing
/// or its deadline comes first. A later window of the same label is a new launch
/// that an old deadline cannot show.
#[derive(Default)]
struct Launches(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    so_far: u64,
    windows: HashMap<String, (u64, Place)>,
}

impl Launches {
    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn begin(&self, label: &str, place: Place) -> u64 {
        let mut waiting = self.waiting();
        waiting.so_far += 1;
        let launch = waiting.so_far;
        waiting.windows.insert(label.to_owned(), (launch, place));
        launch
    }

    /// Where to show the window now, unless it is shown already.
    fn drawn(&self, label: &str) -> Option<Place> {
        self.waiting().windows.remove(label).map(|(_, place)| place)
    }

    /// The same, when its deadline passed: only for the launch it was set for.
    fn overdue(&self, label: &str, launch: u64) -> Option<Place> {
        let mut waiting = self.waiting();
        if waiting.windows.get(label).is_none_or(|(current, _)| *current != launch) {
            return None;
        }
        waiting.windows.remove(label).map(|(_, place)| place)
    }

    fn is_shown(&self, label: &str) -> bool {
        !self.waiting().windows.contains_key(label)
    }
}

fn show(window: &WebviewWindow, place: Place, reason: &str) {
    crate::boot_native_mark(reason);
    if place == Place::Behind && show_behind_the_front(window) {
        return;
    }
    let _ = window.show();
    // What makes the web view start running in the first place when the window
    // was created behind another app, so it stays paired with the show.
    let _ = window.set_focus();
}

/// Whether it could be: not when there is no other window, or on another system.
#[cfg(target_os = "macos")]
fn show_behind_the_front(window: &WebviewWindow) -> bool {
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
    let Some(front) = crate::main_window::front(window.app_handle()).filter(|front| front.label() != window.label()) else {
        return false;
    };
    let behind = window.clone();
    let ordered = window.run_on_main_thread(move || {
        let (Ok(front), Ok(behind)) = (front.ns_window(), behind.ns_window()) else { return };
        // SAFETY: both windows are open, and this is the main thread.
        let (front, behind) = unsafe { (&*front.cast::<NSWindow>(), &*behind.cast::<NSWindow>()) };
        behind.orderWindow_relativeTo(NSWindowOrderingMode::Below, front.windowNumber());
    });
    ordered.is_ok()
}

#[cfg(not(target_os = "macos"))]
fn show_behind_the_front(_: &WebviewWindow) -> bool {
    false
}

/// The app has drawn a complete first screen.
#[tauri::command]
pub fn launch_window_ready(window: WebviewWindow) {
    if let Some(place) = LAUNCHES.drawn(window.label()) {
        show(&window, place, "window-shown-by-live-app");
    }
}

/// The web view has begun parsing the document. Nothing waits on this; it marks
/// the moment the web view actually started, which is otherwise invisible from
/// the Rust side of the launch.
#[tauri::command]
pub fn launch_document_parsed() {
    crate::boot_native_mark("document-parsing");
}

/// A main window is about to be made: start the deadline its front end is racing.
pub fn begin(app: &AppHandle, label: &str, place: Place) {
    let launch = LAUNCHES.begin(label, place);
    let (app, label) = (app.clone(), label.to_owned());
    std::thread::spawn(move || {
        // A window slow to be made is looked for again.
        for _ in 0..DEADLINES {
            std::thread::sleep(READY_DEADLINE);
            let Some(window) = app.get_webview_window(&label) else { continue };
            if let Some(place) = LAUNCHES.overdue(&label, launch) {
                show(&window, place, "window-shown-by-deadline");
            }
            return;
        }
    });
}

/// Whether the window has been shown since it was made; until then its launch
/// shows it.
pub fn is_shown(label: &str) -> bool {
    LAUNCHES.is_shown(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_shown_once_by_whichever_asks_first() {
        let launches = Launches::default();
        let launch = launches.begin("main", Place::InFront);
        assert!(!launches.is_shown("main"));
        assert_eq!(launches.drawn("main"), Some(Place::InFront));
        assert!(launches.is_shown("main"));
        assert_eq!(launches.overdue("main", launch), None, "the deadline after the drawing does nothing");
    }

    #[test]
    fn a_new_window_is_a_new_launch_an_old_deadline_cannot_show() {
        let launches = Launches::default();
        let first = launches.begin("main", Place::InFront);
        assert_eq!(launches.drawn("main"), Some(Place::InFront));
        let second = launches.begin("main", Place::InFront);
        assert_eq!(launches.overdue("main", first), None);
        assert!(!launches.is_shown("main"), "the new window waits for its own drawing");
        assert_eq!(launches.overdue("main", second), Some(Place::InFront));
    }

    #[test]
    fn each_window_waits_for_its_own_drawing() {
        let launches = Launches::default();
        launches.begin("main", Place::InFront);
        launches.begin("main-2", Place::Behind);
        assert_eq!(launches.drawn("main-2"), Some(Place::Behind));
        assert!(!launches.is_shown("main"));
    }
}
