//! Quitting a real app the way ⌘Q does waits for its windows to save, and then
//! ends. It runs without the test harness because AppKit is asked to quit on
//! the main thread, which ends the process.

#[cfg(target_os = "macos")]
fn main() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use compose_lib::live_notes::LiveNotes;
    use compose_lib::quit::{self, Quitting, SAVE_BEFORE_QUIT};
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel, MainThreadMarker};
    use objc2_app_kit::NSApplication;
    use tauri::test::{mock_context, noop_assets};
    use tauri::{Listener, Manager, RunEvent};

    static SAVED: AtomicBool = AtomicBool::new(false);

    let mut app = tauri::Builder::<tauri::Wry>::default()
        .manage(Quitting::default())
        .build(mock_context(noop_assets()))
        .expect("the app builds");
    app.manage(LiveNotes::new(app.handle()));
    app.set_activation_policy(tauri::ActivationPolicy::Prohibited);

    // Stands in for the page: it answers from outside the main thread, a moment later.
    let page = app.handle().clone();
    app.listen_any(SAVE_BEFORE_QUIT, move |_| {
        let page = page.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            SAVED.store(true, Ordering::SeqCst);
            quit::saved(&page, "main");
        });
    });

    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        eprintln!("the app never quit");
        std::process::exit(1);
    });
    app.run(|app, event| match event {
        RunEvent::Ready => {
            app.state::<Quitting>().joined("main");
            quit::install(app);
            // From the run loop, as a menu item does: inside one of tao's own
            // callbacks it could not deliver the events the wait needs.
            let mtm = MainThreadMarker::new().expect("the main thread");
            let ns_app = NSApplication::sharedApplication(mtm);
            // SAFETY: `terminate:` takes the one argument, which may be nil.
            let _: () = unsafe {
                msg_send![&*ns_app, performSelector: sel!(terminate:), withObject: None::<&AnyObject>, afterDelay: 0.1_f64]
            };
        }
        RunEvent::Exit => {
            if !SAVED.load(Ordering::SeqCst) {
                eprintln!("the app quit before its window saved");
                std::process::exit(1);
            }
            println!("quitting waits for the windows to save: ok");
        }
        _ => {}
    });
}

#[cfg(not(target_os = "macos"))]
fn main() {}
