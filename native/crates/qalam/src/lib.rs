//! Qalam, the PDF editor.
mod date;
mod dialogs;
mod draw;
mod editor;
#[cfg(test)]
mod file_tests;
mod font;
mod model;
mod output;
mod panels;
mod picture;
mod raster;
mod read;
mod scan;
mod sign;
#[cfg(test)]
mod tests;
mod textmap;
mod view;
mod widths;
mod write;

use model::{Kind, Obj, Page, A4};
use read::{OpenError, Source};
use std::sync::Arc;
use warraq_ui::{
    editor::{Editor, Opened},
    theme::rect,
};

/// Extensions this editor opens. Pictures become a page.
pub const OPENS: &[&str] = &["pdf", "png", "jpg", "jpeg", "bmp", "webp"];

pub fn blank(ar: bool) -> Box<dyn Editor> {
    Box::new(editor::Qalam::new(
        vec![Arc::new(Page::blank(A4.0, A4.1))],
        None,
        ar,
    ))
}
/// Parses on a worker thread.
pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Opened, String> {
    if ext != "pdf" {
        if !editor::IMAGES.contains(&ext) {
            return Err(format!("Qalam cannot open .{ext} files."));
        }
        let a = picture::load(&bytes)
            .ok_or("This picture is damaged or in a format that cannot be read.")?;
        // Pictures count as 96 dpi, limited so that huge photos stay a printable page.
        let (w, h) = (a.w as f32 * 0.75, a.h as f32 * 0.75);
        let k = (1190. / w.max(h)).min(1.);
        let (w, h) = ((w * k).max(24.), (h * k).max(24.));
        let mut o = Obj::new(Kind::Image, rect(0., 0., w, h));
        o.width = 0.;
        o.asset = Some(Arc::new(a));
        let mut p = Page::blank(w, h);
        p.objs.push(Arc::new(o));
        return Ok(Box::new(move || {
            Box::new(editor::Qalam::new(vec![Arc::new(p)], None, false))
        }));
    }
    let keep = bytes.clone();
    match Source::open(bytes, None) {
        Ok(s) => Ok(Box::new(move || {
            Box::new(editor::Qalam::from_source(s, false))
        })),
        Err(OpenError::Password) => Ok(Box::new(move || {
            Box::new(editor::Qalam::from_locked(keep, false))
        })),
        Err(OpenError::Damaged) => Err("The file is damaged or is not a valid PDF.".into()),
        Err(OpenError::TooLarge) => Err("This PDF is too large to open safely.".into()),
        Err(OpenError::Unsupported) => {
            Err("This PDF uses a protection method that is not supported.".into())
        }
    }
}
