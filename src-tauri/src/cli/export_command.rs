//! `compose export`: notes combined into one PDF (or HTML) file.

use std::path::{Path, PathBuf};

use super::gather::{gather_notes, NoteFile};
use super::image_export::{self, CardArgs};
use crate::export::main_thread::MainThread;
use crate::export::{html_to_pdf, render_collection, ExportTypefaces, Section};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Pdf,
    Html,
    /// One note as an image card.
    Png,
    /// One note as an image card.
    Jpg,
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
    #[command(flatten)]
    pub card: CardArgs,
}

impl ExportArgs {
    pub fn needs_main_loop(&self) -> bool {
        self.format != Format::Html
    }
}

/// Combine and write; returns the path written. `host` is used for PDF and images.
pub fn run(args: &ExportArgs, host: &MainThread) -> Result<PathBuf, String> {
    let name = default_name(&args.inputs[0]);
    let output = args.output.clone().unwrap_or_else(|| PathBuf::from(format!("{name}.{}", extension(args.format))));
    let bytes = match image_export::image_format(args.format) {
        Some(image) => card_bytes(args, image, host)?,
        None => document_bytes(args, &name, host)?,
    };
    crate::files::write_file_atomic(&output, &bytes)
        .map_err(|error| format!("could not write {}: {error}", output.display()))?;
    Ok(output)
}

fn document_bytes(args: &ExportArgs, name: &str, host: &MainThread) -> Result<Vec<u8>, String> {
    if args.card.is_set() {
        return Err("--card, --size, --quote, --background and --no-mark are for -f png or -f jpg".to_owned());
    }
    let notes = gather_notes(&args.inputs)?;
    let title = args.title.clone().unwrap_or_else(|| name.to_owned());
    let html = combined_html(&notes, &title)?;
    match args.format {
        Format::Html => Ok(html.into_bytes()),
        _ => html_to_pdf(host, &html),
    }
}

fn card_bytes(args: &ExportArgs, image: crate::export::snapshot::ImageFormat, host: &MainThread) -> Result<Vec<u8>, String> {
    let [input] = args.inputs.as_slice() else {
        return Err("an image card is drawn from one note; give one file".to_owned());
    };
    if input.is_dir() {
        return Err("an image card is drawn from one note; give one file, not a folder".to_owned());
    }
    let notes = gather_notes(std::slice::from_ref(input))?;
    image_export::render(&notes[0].path, args.title.as_deref(), &args.card, image, host)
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
        Format::Png => "png",
        Format::Jpg => "jpg",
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
        ExportArgs { inputs, output: Some(output), format, title: None, card: CardArgs::default() }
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
    fn image_options_with_a_document_format_are_refused() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "x").unwrap();
        let mut asked = args(vec![dir.path().join("a.md")], dir.path().join("o.html"), Format::Html);
        asked.card.no_mark = true;
        assert!(run(&asked, &MainThread::new(|_| Ok(()))).is_err());
        assert!(!dir.path().join("o.html").exists());
    }

    #[test]
    fn a_card_is_drawn_from_one_note_not_a_folder_or_several() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "x").unwrap();
        fs::write(dir.path().join("b.md"), "y").unwrap();
        let host = MainThread::new(|_| Ok(()));
        let out = dir.path().join("o.png");
        assert!(run(&args(vec![dir.path().to_path_buf()], out.clone(), Format::Png), &host).is_err());
        assert!(run(&args(vec![dir.path().join("a.md"), dir.path().join("b.md")], out.clone(), Format::Png), &host).is_err());
        assert!(!out.exists());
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
