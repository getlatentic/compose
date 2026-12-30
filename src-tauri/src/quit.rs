//! Quitting waits for the windows to save. Closing a window asks its page
//! first, but ⌘Q, the Dock's Quit and shutting the Mac down end the app without
//! asking any: tao answers AppKit's `applicationShouldTerminate:` with nothing.
//! Compose answers "later", has each page save what was just typed, and lets
//! the app end once all have, or once a page has had long enough.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::live_notes::LiveNotes;

/// Sent to each window that has something to save; it answers `quit_saved`.
pub const SAVE_BEFORE_QUIT: &str = "save-before-quit";

/// How long a page may take. Saving is a few small files, so only a page that
/// has hung gets here, and a quit that never ends would be worse.
const DEADLINE: Duration = Duration::from_secs(5);

/// The windows that save before a quit, and those a quit under way waits for.
#[derive(Default)]
pub struct Quitting(Mutex<Windows>);

#[derive(Default)]
struct Windows {
    savers: HashSet<String>,
    unsaved: HashSet<String>,
}

impl Quitting {
    fn with<T>(&self, change: impl FnOnce(&mut Windows) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub fn joined(&self, label: &str) {
        self.with(|windows| windows.savers.insert(label.to_owned()));
    }

    /// Starts a quit; returns the windows it waits for.
    fn begin(&self) -> Vec<String> {
        self.with(|windows| {
            windows.unsaved = windows.savers.clone();
            windows.unsaved.iter().cloned().collect()
        })
    }

    /// Whether `label` was the last window a quit under way waited for.
    fn saved(&self, label: &str) -> bool {
        self.with(|windows| windows.unsaved.remove(label) && windows.unsaved.is_empty())
    }

    /// A closed window has nothing left to save. Whether it was the last one waited for.
    fn left(&self, label: &str) -> bool {
        self.with(|windows| windows.savers.remove(label));
        self.saved(label)
    }

    /// Ends the wait; whether anything was still waited for.
    fn give_up(&self) -> bool {
        self.with(|windows| !std::mem::take(&mut windows.unsaved).is_empty())
    }
}

/// The page of `window` is listening for `SAVE_BEFORE_QUIT`.
#[tauri::command]
pub fn quit_waits_for_window(window: WebviewWindow) {
    window.state::<Quitting>().joined(window.label());
}

/// The page of `window` has saved.
#[tauri::command]
pub fn quit_saved(window: WebviewWindow) {
    saved(window.app_handle(), window.label());
}

pub fn saved(app: &AppHandle, label: &str) {
    if app.state::<Quitting>().saved(label) {
        finish(app);
    }
}

pub fn window_closed(app: &AppHandle, label: &str) {
    if app.state::<Quitting>().left(label) {
        finish(app);
    }
}

/// Asks the windows to save. `false` when there are none to wait for.
fn ask_windows(app: &AppHandle) -> bool {
    let waiting = app.state::<Quitting>().begin();
    if waiting.is_empty() {
        return false;
    }
    for label in &waiting {
        if let Err(error) = app.emit_to(label.as_str(), SAVE_BEFORE_QUIT, ()) {
            eprintln!("quit: could not ask {label} to save: {error}");
        }
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(DEADLINE);
        if app.state::<Quitting>().give_up() {
            eprintln!("quit: a window did not save in time");
            finish(&app);
        }
    });
    true
}

/// The windows have handed over what was typed: it is saved, and the app ends.
fn finish(app: &AppHandle) {
    app.state::<LiveNotes>().save_for_quit();
    if let Err(error) = app.run_on_main_thread(platform::allow) {
        eprintln!("quit: {error}");
    }
}

/// Makes a quit wait. Called once AppKit has the app's delegate.
pub fn install(app: &AppHandle) {
    if let Err(reason) = platform::install(app) {
        eprintln!("quit: windows will not be asked to save: {reason}");
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::OnceLock;

    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2::{sel, Encode, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};
    use tauri::AppHandle;

    static APP: OnceLock<AppHandle> = OnceLock::new();

    type ShouldTerminate = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> NSApplicationTerminateReply;

    extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> NSApplicationTerminateReply {
        match APP.get() {
            Some(app) if super::ask_windows(app) => NSApplicationTerminateReply::TerminateLater,
            _ => NSApplicationTerminateReply::TerminateNow,
        }
    }

    /// Adds the method to tao's delegate, which has none.
    pub(super) fn install(app: &AppHandle) -> Result<(), &'static str> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        let delegate = NSApplication::sharedApplication(mtm).delegate().ok_or("the app has no delegate")?;
        let object: &AnyObject = delegate.as_ref();
        let types = std::ffi::CString::new(format!("{}@:@", NSApplicationTerminateReply::ENCODING)).map_err(|_| "bad type encoding")?;
        // The method reads it, so it is set first.
        APP.get_or_init(|| app.clone());
        // SAFETY: the function has the arguments and return value `types` names,
        // those of `applicationShouldTerminate:`, and the class is registered.
        // `class_addMethod` leaves a method the class already has alone.
        let added = unsafe {
            let method: Imp = std::mem::transmute::<ShouldTerminate, Imp>(should_terminate);
            objc2::ffi::class_addMethod(std::ptr::from_ref(object.class()).cast_mut(), sel!(applicationShouldTerminate:), method, types.as_ptr())
        };
        if !added.as_bool() {
            return Err("the delegate answers applicationShouldTerminate: itself");
        }
        Ok(())
    }

    pub(super) fn allow() {
        if let Some(mtm) = MainThreadMarker::new() {
            NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(true);
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use tauri::AppHandle;

    /// Elsewhere quitting closes the windows, which asks each to save.
    pub(super) fn install(_: &AppHandle) -> Result<(), &'static str> {
        Ok(())
    }

    pub(super) fn allow() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quitting(labels: &[&str]) -> Quitting {
        let quitting = Quitting::default();
        labels.iter().for_each(|label| quitting.joined(label));
        quitting
    }

    #[test]
    fn a_quit_waits_for_every_window_that_saves_and_ends_once() {
        let quitting = quitting(&["main", "capture"]);
        assert_eq!(quitting.begin().len(), 2);
        assert!(!quitting.saved("main"));
        assert!(!quitting.saved("main"), "one window cannot answer for another");
        assert!(quitting.saved("capture"));
        assert!(!quitting.give_up(), "the deadline has nothing left to end");
    }

    #[test]
    fn a_window_that_closes_is_not_waited_for() {
        let quitting = quitting(&["main", "capture"]);
        quitting.left("main");
        assert_eq!(quitting.begin(), ["capture"]);
        assert!(quitting.left("capture"), "closing as the app quits counts as saved");
        assert_eq!(quitting.begin(), Vec::<String>::new());
    }

    #[test]
    fn a_window_that_never_answers_is_given_up_on_once() {
        let quitting = quitting(&["main"]);
        quitting.begin();
        assert!(quitting.give_up());
        assert!(!quitting.give_up());
        assert!(!quitting.saved("main"), "a late answer does not end the quit twice");
    }
}
