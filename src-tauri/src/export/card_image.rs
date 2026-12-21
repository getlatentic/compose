//! A card spec drawn to pixels: the card's HTML with the note's own images
//! inlined beside it, then snapshotted. The export dialog, the share sheet and
//! `compose export -f png` all draw through here, so they make the same image.

use std::path::Path;

use super::card::{card_html, CardSpec};
use super::main_thread::MainThread;
use super::snapshot::{self, ImageFormat};
use super::html;

/// The card's HTML. `doc_dir` is the folder of the note the card is drawn
/// from, so a page card's images are found beside it; `None` leaves them out.
pub(crate) fn document(spec: &CardSpec, backgrounds_dir: Option<&Path>, doc_dir: Option<&Path>) -> String {
    let card = card_html(spec, backgrounds_dir);
    match doc_dir {
        Some(dir) => html::inline_local_images(&card, dir),
        None => card,
    }
}

pub(crate) fn render(
    host: &MainThread,
    spec: &CardSpec,
    backgrounds_dir: Option<&Path>,
    doc_dir: Option<&Path>,
    format: ImageFormat,
) -> Result<Vec<u8>, String> {
    snapshot::render(host, &document(spec, backgrounds_dir, doc_dir), spec.size.pixels(), format)
}
