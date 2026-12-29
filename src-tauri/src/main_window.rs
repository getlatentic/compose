//! Opening the main windows. The first is made at launch, with the others that
//! were open last time behind it. When macOS opened Compose at login it starts
//! with only the quick note, and the window is made when the user comes to it:
//! by the Dock icon, or a note opened from the Finder, Spotlight, a link or a
//! Service. Closing the last one leaves Compose running, so the quick note's
//! shortcuts keep working.

use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow, WebviewWindowBuilder};

use crate::launch_window::{self, Place};
use crate::main_windows::{self, MainWindows, FIRST_LABEL};
use crate::workspace::WorkspaceRegistry;
use crate::{app_identity, boot_payload};

/// How far a new window is from the corner of the one it opens over.
const STEP: f64 = 28.0;

/// Make the first window at launch, with the boot data read before the runtime
/// started. The folder it shows is known once the registry is read.
pub fn open_at_launch(app: &AppHandle, boot_script: String) {
    let label = app.state::<MainWindows>().add(None, Place::InFront);
    if let Err(error) = build(app, &label, None, None, Place::InFront, boot_script) {
        eprintln!("main window: {error}");
    }
}

/// Once the registry is read: the first window has its folder, and the other
/// windows of the last run open behind it. After a login launch there is no
/// first window yet, and they wait for it.
pub fn open_the_others(app: &AppHandle) {
    let Some(first) = app.get_webview_window(FIRST_LABEL) else { return };
    let Some(active) = active_folder(app) else { return };
    let others = others_of_the_last_run(app, &active);
    app.state::<MainWindows>().shows(FIRST_LABEL, &active);
    main_windows::name_after_folder(&first, &active);
    let app = app.clone();
    std::thread::spawn(move || open_behind(&app, others));
}

/// The folders of the last run's windows but the front one, which shows `front`.
/// None once they were opened.
fn others_of_the_last_run(app: &AppHandle, front: &str) -> Vec<String> {
    if !app.state::<MainWindows>().begins_to_restore() {
        return Vec::new();
    }
    let mut folders = app.state::<WorkspaceRegistry>().open_windows();
    if let Some(at) = folders.iter().rposition(|id| id == front) {
        folders.remove(at);
    }
    folders
}

/// From the front one back: each opens behind those already there.
fn open_behind(app: &AppHandle, folders: Vec<String>) {
    for workspace_id in folders.into_iter().rev() {
        open(app, Some(workspace_id), Place::Behind);
    }
}

fn active_folder(app: &AppHandle) -> Option<String> {
    app.state::<WorkspaceRegistry>().list().ok()?.active_workspace_id
}

/// Bring the window used last forward, or make one if there is none. One still on
/// its way up is left to its launch, which shows it once drawn.
pub fn ensure(app: &AppHandle) {
    if let Some(window) = front(app) {
        if launch_window::is_shown(window.label()) {
            bring_forward(&window);
        }
        return;
    }
    let Some(label) = app.state::<MainWindows>().add_first() else { return };
    let app = app.clone();
    // Off the main thread, as the folder may be a cold iCloud one.
    std::thread::spawn(move || {
        let shown = active_folder(&app);
        if let Some(id) = &shown {
            app.state::<MainWindows>().shows(&label, id);
        }
        // Read before this window is counted as all there is.
        let others = shown.as_deref().map(|id| others_of_the_last_run(&app, id)).unwrap_or_default();
        open_as(&app, &label, None, shown, Place::InFront);
        open_behind(&app, others);
    });
}

pub fn bring_forward<R: tauri::Runtime>(window: &WebviewWindow<R>) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// The main window the user was in last, of those that are made.
pub fn front(app: &AppHandle) -> Option<WebviewWindow> {
    app.state::<MainWindows>().labels_from_the_front().iter().find_map(|label| app.get_webview_window(label))
}

/// A choice in the menu goes to the window the user sees: a new one that is not
/// drawn yet does not hear it.
pub fn emit_menu_choice(app: &AppHandle, event: &str) {
    let labels = app.state::<MainWindows>().labels_from_the_front();
    let drawn = labels.iter().find(|label| app.get_webview_window(label).is_some() && launch_window::is_shown(label));
    let Some(label) = drawn.or(labels.first()) else { return };
    if let Err(error) = app.emit_to(label.as_str(), event, ()) {
        eprintln!("main window: could not send {event} to {label}: {error}");
    }
}

/// File → New Window: another on the folder of the front one. With none open, it
/// is the first, and the last run's come with it.
pub fn open_another(app: &AppHandle) {
    let windows = app.state::<MainWindows>();
    let Some(front) = windows.front() else { return ensure(app) };
    let shown = windows.folder_of(&front);
    let app = app.clone();
    // Off the main thread, as the folder may be a cold iCloud one.
    std::thread::spawn(move || open(&app, shown, Place::InFront));
}

/// Open in New Window: this folder in a window of its own.
#[tauri::command(async)]
pub fn window_open(workspace_id: String, app: AppHandle) -> Result<(), String> {
    app.state::<WorkspaceRegistry>().mark_opened(&workspace_id)?;
    open(&app, Some(workspace_id), Place::InFront);
    Ok(())
}

/// Opens a window on this folder, or on the one used last.
fn open(app: &AppHandle, workspace_id: Option<String>, place: Place) {
    let over = front(app);
    let shown = workspace_id.or_else(|| active_folder(app));
    let label = app.state::<MainWindows>().add(shown.clone(), place);
    open_as(app, &label, over, shown, place);
}

/// Its boot data is read now: that of the launch may be hours old.
fn open_as(app: &AppHandle, label: &str, over: Option<WebviewWindow>, shown: Option<String>, place: Place) {
    let boot_script = boot_payload::init_script(app_identity::profile_dir(), shown.as_deref());
    match build(app, label, over, shown, place, boot_script) {
        Ok(()) => main_windows::remember(app),
        Err(error) => eprintln!("main window: {error}"),
    }
}

/// Makes the window counted as `label`, a step from `over`.
fn build(
    app: &AppHandle,
    label: &str,
    over: Option<WebviewWindow>,
    workspace_id: Option<String>,
    place: Place,
    boot_script: String,
) -> tauri::Result<()> {
    let window = make(app, label, over, place, boot_script).inspect_err(|_| app.state::<MainWindows>().closed(label))?;
    if let Some(id) = &workspace_id {
        // Its page may have gone on to another folder already.
        main_windows::name_after_folder(&window, &app.state::<MainWindows>().folder_of(label).unwrap_or_else(|| id.clone()));
    }
    crate::boot_native_mark("pre-focus");
    // Safari's Web Inspector opens with it in a build made with
    // `COMPOSE_DEVTOOLS=1`; `option_env!` keeps a release build from ever doing so.
    if cfg!(debug_assertions) || option_env!("COMPOSE_DEVTOOLS").is_some() {
        window.open_devtools();
    }
    Ok(())
}

fn make(app: &AppHandle, label: &str, over: Option<WebviewWindow>, place: Place, boot_script: String) -> tauri::Result<WebviewWindow> {
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == FIRST_LABEL)
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    config.label = label.to_owned();
    let mut builder = WebviewWindowBuilder::from_config(app, &config)?.initialization_script(boot_script);
    if let Some((position, size)) = over.and_then(|over| beside(&over)) {
        builder = builder.position(position.x, position.y).inner_size(size.width, size.height);
    }
    launch_window::begin(app, label, place);
    builder.build()
}

/// Where a window opened over `over` goes: its size, a step down and right.
fn beside(over: &WebviewWindow) -> Option<(LogicalPosition<f64>, LogicalSize<f64>)> {
    // A full-screen window fills a space of its own.
    if over.is_fullscreen().unwrap_or(false) {
        return None;
    }
    let scale = over.scale_factor().ok()?;
    let at = over.outer_position().ok()?.to_logical::<f64>(scale);
    let size = over.inner_size().ok()?.to_logical::<f64>(scale);
    Some((LogicalPosition::new(at.x + STEP, at.y + STEP), size))
}
