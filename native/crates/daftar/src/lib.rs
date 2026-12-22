//! Daftar, the spreadsheet editor.
mod app;
pub mod engine;

use warraq_ui::editor::{Editor, Opened};

/// Formats Daftar can open.
pub const OPENS: &[&str] = app::OPENS;

/// A new workbook with one empty sheet.
pub fn blank(ar: bool) -> Box<dyn Editor> {
    Box::new(app::template("blank", ar))
}
/// The starter workbooks: identifier, English name and Arabic name.
pub fn templates() -> Vec<(&'static str, &'static str, &'static str)> {
    app::TEMPLATES.to_vec()
}
pub fn from_template(id: &str, ar: bool) -> Box<dyn Editor> {
    Box::new(app::template(id, ar))
}
/// Reads a file. This is the slow part and runs on a worker thread.
pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Opened, String> {
    app::open(bytes, ext)
}
