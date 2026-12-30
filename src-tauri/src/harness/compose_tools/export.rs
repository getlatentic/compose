//! Notes as one PDF, saved in the workspace under a name nothing else has.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::folders::within;
use super::{Args, Tool, ToolScope};
use crate::cli::export_command::{self, ExportArgs, Format};
use crate::cli::note_texts::Remarks;

/// How many `name N.pdf` are tried before giving up.
const MAX_NAMES: usize = 100;

pub(super) const TOOL: Tool = Tool {
    name: "export_pdf",
    description: "Make one PDF from notes or folders of notes (each note starts a page) and save it in the workspace. \
                  It never replaces a file. It uses the notes as saved: edits awaiting the writer's review are not in it.",
    params: || {
        (
            json!({
                "paths": { "type": "array", "items": { "type": "string" }, "description": "Relative notes or folders, in order" },
                "name": { "type": "string", "description": "File name for the PDF, such as book.pdf" },
                "title": { "type": "string" }
            }),
            &["paths"],
        )
    },
    run: export_pdf,
};

fn inputs(scope: &ToolScope, args: &Args) -> Result<Vec<PathBuf>, String> {
    let paths = args.0["paths"].as_array().filter(|paths| !paths.is_empty()).ok_or("give \"paths\"")?;
    paths
        .iter()
        .map(|path| {
            let name = path.as_str().ok_or("each path is a string")?;
            let (folder, relative) = scope.find(name)?;
            let found = within(&folder.root, relative)?;
            found.exists().then_some(found).ok_or_else(|| format!("there is no note or folder {name}"))
        })
        .collect()
}

/// `name` as a PDF in the workspace's own folder that does not exist yet.
fn free_name(root: &Path, name: &str) -> Result<String, String> {
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return Err("the name is a file name, with no folders".to_owned());
    }
    let stem = name.strip_suffix(".pdf").unwrap_or(name);
    (1..=MAX_NAMES)
        .map(|n| if n == 1 { format!("{stem}.pdf") } else { format!("{stem} {n}.pdf") })
        .find(|candidate| root.join(candidate).symlink_metadata().is_err())
        .ok_or_else(|| format!("there is no free name like {name}"))
}

fn export_pdf(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let inputs = inputs(scope, args)?;
    let fallback = inputs[0].file_stem().map_or_else(|| "notes".to_owned(), |stem| stem.to_string_lossy().into_owned());
    // It goes with the first of the notes it is made of.
    let first = args.0["paths"][0].as_str().unwrap_or_default();
    let (folder, _) = scope.find(first)?;
    let saved = free_name(&folder.root, args.text("name").unwrap_or(&fallback))?;
    let host = scope.host.main_thread.as_ref().ok_or("PDF export is not available here")?;
    let export = ExportArgs {
        inputs,
        output: Some(folder.root.join(&saved)),
        format: Some(Format::Pdf),
        title: args.text("title").map(str::to_owned),
        card: Default::default(),
    };
    // Messages name files by their full path.
    let relative = |message: String| {
        scope.folders.iter().fold(message, |message, folder| {
            let shown = if folder.name.is_empty() { "." } else { &folder.name };
            message.replace(&*folder.root.to_string_lossy(), shown)
        })
    };
    let exported = export_command::run(&export, host).map_err(relative)?;
    Ok(relative(saved_message(&folder.named(&saved), &exported.remarks)))
}

fn saved_message(saved: &str, remarks: &Remarks) -> String {
    let saved = format!("saved {saved} in the workspace");
    let lines = remarks.lines();
    if lines.is_empty() {
        return saved;
    }
    format!("{saved}\nTell the writer about these notes:\n{}", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::note_texts::Remark;

    #[test]
    fn the_agent_is_told_which_notes_the_writer_should_look_at() {
        let remark = |path: &str| Remark { path: path.into(), reason: "why".to_owned() };
        let remarks = Remarks { converted: vec![remark("latin.md")], left_out: vec![remark("image.md")] };
        assert_eq!(saved_message("book.pdf", &Remarks::default()), "saved book.pdf in the workspace");
        assert!(saved_message("book.pdf", &remarks).ends_with("\nconverted latin.md: why\nleft out image.md: why"));
    }

    #[test]
    fn a_pdf_never_takes_a_name_in_use_and_never_leaves_the_folder() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("book.pdf"), "").unwrap();
        assert_eq!(free_name(root.path(), "book"), Ok("book 2.pdf".to_owned()));
        assert_eq!(free_name(root.path(), "new.pdf"), Ok("new.pdf".to_owned()));
        assert!(free_name(root.path(), "../x.pdf").is_err());
        assert!(free_name(root.path(), ".hidden").is_err());
    }
}
