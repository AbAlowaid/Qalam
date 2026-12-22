//! Midad, the word processor.
#![allow(
    clippy::too_many_arguments,
    clippy::collapsible_match,
    clippy::needless_range_loop,
    clippy::type_complexity,
    clippy::precedence,
    clippy::mut_range_bound,
    clippy::explicit_counter_loop
)]
pub mod build;
mod chrome;
mod clip;
mod commands;
mod dialogs;
pub mod docx;
pub mod editor;
pub mod files;
mod find;
pub mod fonts;
pub mod html;
pub mod layout;
mod losses;
pub mod md;
pub mod model;
pub mod ops;
pub mod paint;
pub mod rtf;
mod spell;
pub mod templates;
#[cfg(test)]
mod tests;
mod view;
use warraq_ui::editor::{Editor, Opened};
/// Extensions Midad reads. It writes the same ones.
pub const OPENS: &[&str] = &[
    "docx", "docm", "dotx", "rtf", "txt", "text", "md", "markdown", "html", "htm",
];
pub fn blank(ar: bool) -> Box<dyn Editor> {
    Box::new(editor::Midad::new(
        templates::build("blank", ar),
        "docx",
        vec![],
    ))
}
/// Reads a file on a worker. The returned closure builds the editor on the interface thread.
pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Opened, String> {
    let ext = ext.to_lowercase();
    let (doc, notes) = files::read(&bytes, &ext)?;
    Ok(Box::new(move || {
        Box::new(editor::Midad::new(doc, &ext, notes))
    }))
}
/// Starting documents: id, English name, Arabic name.
pub fn templates() -> Vec<(&'static str, &'static str, &'static str)> {
    templates::TEMPLATES[1..]
        .iter()
        .map(|t| (t.0, t.1, t.2))
        .collect()
}
pub fn from_template(id: &str, ar: bool) -> Box<dyn Editor> {
    Box::new(editor::Midad::new(templates::build(id, ar), "docx", vec![]))
}
