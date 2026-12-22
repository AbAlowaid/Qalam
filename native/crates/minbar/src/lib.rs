//! Minbar, the presentation editor.
mod board;
mod body;
mod dialogs;
mod editor;
mod film;
mod inspector;
mod layouts;
mod model;
mod pages;
mod read;
mod render;
mod shapes;
mod show;
mod stage;
mod templates;
#[cfg(test)]
mod tests;
mod write;

use warraq_ui::editor::{Editor, Opened};

/// Extensions this editor opens. `minbar` is the plain text format of early native previews.
pub const OPENS: &[&str] = &["pptx", "ppsx", "potx", "pptm", "ppsm", "minbar"];

pub fn blank(ar: bool) -> Box<dyn Editor> {
    Box::new(editor::Minbar::new(templates::build("blank", ar)))
}
/// Starting decks as (id, English name, Arabic name).
pub fn templates() -> Vec<(&'static str, &'static str, &'static str)> {
    templates::LIST.iter().map(|t| (t.0, t.1, t.2)).collect()
}
pub fn from_template(id: &str, ar: bool) -> Box<dyn Editor> {
    Box::new(editor::Minbar::new(templates::build(id, ar)))
}
/// Parses on a worker thread.
pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Opened, String> {
    let deck = match ext {
        "pptx" | "ppsx" | "potx" | "pptm" | "ppsm" => read::pptx(&bytes)?,
        "minbar" => read::legacy(&bytes)?,
        _ => return Err(format!("Minbar cannot open .{ext} files.")),
    };
    Ok(Box::new(move || Box::new(editor::Minbar::new(deck))))
}
