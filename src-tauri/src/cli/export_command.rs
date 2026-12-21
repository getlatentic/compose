//! `compose export`: notes combined into one PDF (or HTML) file.

use std::path::{Path, PathBuf};

use super::gather::{gather_notes, NoteFile};
use crate::export::main_thread::MainThread;
use crate::export::{html_to_pdf, render_collection, ExportTypefaces, Section};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Pdf,
    Html,
}

/// What the writer asked to export.
#[derive(Debug, clap::Args)]
pub struct ExportArgs {
    /// Notes or folders of notes. A folder stands for every note inside it, in
    /// file-tree order; several inputs are joined in the order given.
    #[arg(required = true)]
    pub inputs: Vec<PathBuf>,
    /// Where to write the file. Defaults to the first input's name, in the
    /// current folder.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    #[arg(short, long, value_enum, default_value = "pdf")]
    pub format: Format,
    /// The document's title. Defaults to the first input's name.
    #[arg(short, long)]
    pub title: Option<String>,
}

impl ExportArgs {
    pub fn needs_main_loop(&self) -> bool {
        self.format == Format::Pdf
    }
}

/// Combine and write; returns the path written. `host` is only used for PDF.
pub fn run(args: &ExportArgs, host: &MainThread) -> Result<PathBuf, String> {
    let notes = gather_notes(&args.inputs)?;
    let name = default_name(&args.inputs[0]);
    let title = args.title.clone().unwrap_or_else(|| name.clone());
    let html = combined_html(&notes, &title)?;
    let output = args.output.clone().unwrap_or_else(|| PathBuf::from(format!("{name}.{}", extension(args.format))));
    let bytes = match args.format {
        Format::Pdf => html_to_pdf(host, &html)?,
        Format::Html => html.into_bytes(),
    };
    crate::files::write_file_atomic(&output, &bytes)
        .map_err(|error| format!("could not write {}: {error}", output.display()))?;
    Ok(output)
}

fn combined_html(notes: &[NoteFile], title: &str) -> Result<String, String> {
    let texts = notes
        .iter()
        .map(|note| std::fs::read_to_string(&note.path).map_err(|error| format!("{}: {error}", note.path.display())))
        .collect::<Result<Vec<_>, _>>()?;
    let sections: Vec<Section<'_>> = notes
        .iter()
        .zip(&texts)
        .map(|(note, markdown)| Section {
            title: &note.title,
            markdown,
            dir: note.path.parent().unwrap_or_else(|| Path::new(".")),
        })
        .collect();
    Ok(render_collection(title, &sections, &ExportTypefaces::default()))
}

fn extension(format: Format) -> &'static str {
    match format {
        Format::Pdf => "pdf",
        Format::Html => "html",
    }
}

/// A folder's name, or a note's name without its extension; resolved through
/// `.` and `..` so `compose export .` is named after the folder it is in.
fn default_name(first_input: &Path) -> String {
    let resolved = std::fs::canonicalize(first_input).unwrap_or_else(|_| first_input.to_path_buf());
    let stem = if resolved.is_dir() { resolved.file_name() } else { resolved.file_stem() };
    stem.map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "export".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn args(inputs: Vec<PathBuf>, output: PathBuf, format: Format) -> ExportArgs {
        ExportArgs { inputs, output: Some(output), format, title: None }
    }

    #[test]
    fn a_folder_exports_to_one_html_file_in_tree_order_each_note_titled() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("b.md"), "second note").unwrap();
        fs::write(dir.path().join("a.md"), "# Own Title\n\nfirst note").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/c.md"), "inside").unwrap();
        let out = dir.path().join("out.html");

        let written = run(&args(vec![dir.path().to_path_buf()], out.clone(), Format::Html), &MainThread::new(|_| Ok(())));

        assert_eq!(written.unwrap(), out);
        let html = fs::read_to_string(&out).unwrap();
        let at = |needle: &str| html.find(needle).unwrap_or_else(|| panic!("{needle} missing"));
        assert!(at("<h1>c</h1>") < at("Own Title") && at("Own Title") < at("<h1>b</h1>"), "{html}");
    }

    #[test]
    fn the_default_name_is_the_folder() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("Thesis Notes");
        fs::create_dir(&nested).unwrap();
        assert_eq!(default_name(&nested), "Thesis Notes");
        fs::write(nested.join("one.md"), "x").unwrap();
        assert_eq!(default_name(&nested.join("one.md")), "one");
    }
}
