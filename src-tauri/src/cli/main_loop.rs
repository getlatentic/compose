//! A main thread for commands that need AppKit but have no app: the PDF engine
//! draws in a `WKWebView`, which only the process's main thread may touch, and
//! the main thread must be running AppKit's event loop for WebKit to deliver
//! its pages.
//!
//! The command itself runs on a worker thread and is handed a [`MainThread`]
//! that queues work onto the main loop. The process exits with the command's
//! status once it finishes.

use crate::export::main_thread::MainThread;

#[cfg(target_os = "macos")]
pub fn run_on_main_loop(command: impl FnOnce(MainThread) -> i32 + Send + 'static) -> ! {
    use dispatch2::DispatchQueue;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("compose: the command must start on the main thread");
        std::process::exit(1);
    };
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon, no menu bar, no window the writer could see.
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);

    let host = MainThread::new(|task| {
        DispatchQueue::main().exec_async(task);
        Ok(())
    });
    std::thread::spawn(move || {
        let status = command(host);
        std::process::exit(status);
    });
    app.run();
    std::process::exit(0)
}

#[cfg(not(target_os = "macos"))]
pub fn run_on_main_loop(_command: impl FnOnce(MainThread) -> i32 + Send + 'static) -> ! {
    eprintln!("compose: this command needs macOS");
    std::process::exit(1)
}
