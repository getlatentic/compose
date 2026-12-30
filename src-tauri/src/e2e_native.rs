//! The part of an end-to-end run that only a real AppKit app can do: turning a
//! note into a PDF with WebKit. It is the shipped `document_export_pdf`
//! command, called inside a real (Wry) app that has no window and no Dock icon,
//! so a test run neither shows anything nor touches the user's session.
//!
//! One request per process, JSON in and out:
//!   argv:   <profile-dir>   (the profile the bridge wrote; read for the workspace list)
//!   stdin:  {"document": …, "content": …, "destinationPath": …}
//!   stdout: {"ok": <ExportArtifact>} or {"err": "<message>"}

use crate::export::{document_export_pdf, DocumentRef};
use crate::external::ExternalFilesRegistry;
use crate::main_windows::MainWindows;
use crate::workspace::WorkspaceRegistry;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use tauri::ActivationPolicy;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportRequest {
    document: DocumentRef,
    content: String,
    destination_path: String,
}

fn export(app: &tauri::AppHandle, request: ExportRequest) -> Value {
    match document_export_pdf(
        request.document,
        request.content,
        request.destination_path,
        Default::default(),
        None,
        app.clone(),
    ) {
        Ok(artifact) => json!({ "ok": { "path": artifact.path } }),
        Err(message) => json!({ "err": message }),
    }
}

pub fn run(profile: PathBuf) -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let request: ExportRequest = serde_json::from_str(&input).map_err(|error| format!("bad request: {error}"))?;

    let registry = WorkspaceRegistry::default();
    registry.init_from_dir(&profile.join("config"))?;

    let mut context = crate::app_context();
    context.config_mut().app.windows.clear();
    let mut app = tauri::Builder::default()
        .manage(registry)
        .manage(ExternalFilesRegistry::default())
        .manage(MainWindows::default())
        .build(context)
        .map_err(|error| format!("build app: {error}"))?;
    app.set_activation_policy(ActivationPolicy::Prohibited);

    let handle = app.handle().clone();
    std::thread::spawn(move || {
        let answer = export(&handle, request);
        println!("{answer}");
        handle.exit(0);
    });
    app.run(|_, _| {});
    Ok(())
}
