//! The one thing the WebKit page engine needs from its host: a way to run a
//! closure on the process's main thread.
//!
//! `WKWebView`, `NSWindow` and `NSPrintOperation` are main-thread-only. The app
//! gets its main thread from Tauri's event loop; the command-line tool gets it
//! from its own AppKit run loop ([`crate::cli::main_loop`]). Both hand the
//! engine a [`MainThread`], so the engine never names Tauri.

use std::sync::Arc;
use tauri::AppHandle;

type Task = Box<dyn FnOnce() + Send + 'static>;
type Dispatch = dyn Fn(Task) -> Result<(), String> + Send + Sync;

#[cfg(target_os = "macos")]
type SheetWindow = dyn Fn() -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> + Send + Sync;

#[derive(Clone)]
pub struct MainThread {
    dispatch: Arc<Dispatch>,
    /// The visible window a print sheet attaches to; `None` when the host has
    /// no window (the command-line tool). Called on the main thread.
    #[cfg(target_os = "macos")]
    sheet_window: Option<Arc<SheetWindow>>,
}

impl MainThread {
    /// A host whose main thread runs whatever `dispatch` is given.
    pub fn new(dispatch: impl Fn(Task) -> Result<(), String> + Send + Sync + 'static) -> Self {
        Self {
            dispatch: Arc::new(dispatch),
            #[cfg(target_os = "macos")]
            sheet_window: None,
        }
    }

    /// The app's main thread: Tauri's event loop, with the main window as the
    /// print sheet's parent.
    pub fn of_app(app: &AppHandle) -> Self {
        let runner = app.clone();
        let mut host = Self::new(move |task| {
            runner.run_on_main_thread(task).map_err(|error| error.to_string())
        });
        #[cfg(target_os = "macos")]
        {
            use tauri::Manager;
            let windows = app.clone();
            host.sheet_window = Some(Arc::new(move || {
                let pointer = windows.get_webview_window("main")?.ns_window().ok()?;
                unsafe { objc2::rc::Retained::retain(pointer.cast::<objc2_app_kit::NSWindow>()) }
            }));
        }
        host
    }

    pub fn run(&self, task: impl FnOnce() + Send + 'static) -> Result<(), String> {
        (self.dispatch)(Box::new(task))
    }

    #[cfg(target_os = "macos")]
    pub fn sheet_window(&self) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
        self.sheet_window.as_ref().and_then(|find| find())
    }
}
