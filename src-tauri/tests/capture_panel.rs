//! The quick-capture window of a real app is a panel, the only kind of window
//! macOS shows over another app's full-screen Space. It runs without the test
//! harness because AppKit makes windows on the main thread only.

#[cfg(target_os = "macos")]
fn main() {
    use tauri::test::{mock_context, noop_assets};
    use tauri::Manager;

    let mut app = tauri::Builder::<tauri::Wry>::default()
        .build(mock_context(noop_assets()))
        .expect("the app builds");
    app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
    let is_panel = compose_lib::capture_window_is_panel(app.handle()).expect("the capture window is built");
    assert!(is_panel, "tao's window no longer has the layout capture/panel.rs expects");

    // Its observers, WebKit among them, leave as it closes.
    let window = app.get_webview_window("capture").expect("the capture window is there");
    window.destroy().expect("the capture window closes");
    #[allow(deprecated)] // One turn of the event loop is what carries out the close.
    app.run_iteration(|_, _| {});
    println!("the quick-capture window is a panel: ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
