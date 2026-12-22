//! Document fonts. The name in the file is kept; a missing family is drawn with the closest bundled face.
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use warraq_ui::gfx::gfx;
pub const MENU: [&str; 21] = [
    "Arial",
    "Times New Roman",
    "Calibri",
    "Cambria",
    "Georgia",
    "Courier New",
    "Lato",
    "PT Serif",
    "Amiri",
    "Noto Naskh Arabic",
    "Scheherazade New",
    "Lateef",
    "Cairo",
    "Tajawal",
    "Almarai",
    "Reem Kufi",
    "Aref Ruqaa",
    "IBM Plex Sans Arabic",
    "Caveat",
    "Dancing Script",
    "Tahoma",
];
pub const SIZES: [f32; 16] = [
    8., 9., 10., 11., 12., 13., 14., 16., 18., 20., 24., 28., 32., 36., 48., 72.,
];
fn stand_in(name: &str) -> &'static [&'static str] {
    match name {
        "Times New Roman" | "Garamond" | "Book Antiqua" | "Palatino Linotype" => &["Tinos"],
        "Cambria" | "Georgia" => &["PT Serif", "Tinos"],
        "Courier New" | "Consolas" => &["Cousine", "Courier New"],
        "Traditional Arabic"
        | "Simplified Arabic"
        | "Sakkal Majalla"
        | "Arabic Typesetting"
        | "Andalus"
        | "Times New Roman Arabic" => &["Amiri"],
        n if n.chars().any(crate::model::is_cs) => &["Amiri"],
        n if n.contains("Serif") || n.contains("Roman") => &["Tinos"],
        n if n.contains("Mono") => &["Cousine", "Courier New"],
        _ => &["Arimo", "Arial"],
    }
}
/// The family to draw with.
pub fn shown(name: &Arc<str>) -> Arc<str> {
    thread_local!(static CACHE: RefCell<HashMap<Arc<str>, Arc<str>>> = RefCell::default());
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(name.clone())
            .or_insert_with(|| {
                let g = gfx();
                if g.has_font(name) {
                    return name.clone();
                }
                stand_in(name)
                    .iter()
                    .find(|f| g.has_font(f))
                    .map_or_else(|| "Arial".into(), |f| (*f).into())
            })
            .clone()
    })
}
/// A font name from a file is data: keep letters, digits and a few separators.
pub fn clean(name: &str) -> Option<Arc<str>> {
    let s: String = name
        .split(',')
        .next()?
        .trim_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace())
        .chars()
        .filter(|c| c.is_alphanumeric() || " _.-".contains(*c))
        .take(60)
        .collect();
    (!s.trim().is_empty()).then(|| s.trim().into())
}
