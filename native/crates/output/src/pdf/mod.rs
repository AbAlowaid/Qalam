//! Vector PDF export. Pages are painted into Direct2D command lists and replayed as PDF content.
mod font;
mod geometry;
mod image;
mod sink;
mod truetype;
mod writer;

use crate::Meta;
use geometry::IDENTITY;
use sink::{Doc, Sink};
use std::{cell::RefCell, fmt::Write as _, hash::*, rc::Rc};
use warraq_ui::{
    editor::Pages,
    gfx::{gfx, Painter},
    theme::Color,
};
use windows::{
    core::Result as Win,
    Win32::{Graphics::Direct2D::*, System::SystemInformation::GetSystemTime},
};
use windows_numerics::Matrix3x2;

/// Points per DIP.
const PT: f32 = 0.75;
/// Largest page side readers accept, in user space units.
const MAX_SIDE: f32 = 14400.;
/// Hairlines and text positions snap to this many pixels per DIP while recording.
pub(crate) const DETAIL: f32 = 4.;

/// Records one page without rasterising it.
pub(crate) fn record(
    ctx: &ID2D1DeviceContext,
    pages: &dyn Pages,
    i: usize,
) -> Win<ID2D1CommandList> {
    unsafe {
        let list = ctx.CreateCommandList()?;
        ctx.SetTarget(&list);
        let p = Painter::new(ctx.clone(), DETAIL)?;
        ctx.BeginDraw();
        pages.paint(i, &p);
        let r = ctx.EndDraw(None, None);
        ctx.SetTarget(None::<&ID2D1Image>);
        ctx.SetTransform(&IDENTITY);
        r?;
        list.Close()?;
        Ok(list)
    }
}
pub(crate) fn context() -> Win<ID2D1DeviceContext> {
    unsafe {
        gfx()
            .d2d_device()?
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
    }
}
pub(crate) fn page_size(pages: &dyn Pages, i: usize) -> (f32, f32) {
    let (w, h) = pages.size(i);
    let ok = |v: f32| {
        if v.is_finite() {
            v.clamp(1., 200_000.)
        } else {
            1.
        }
    };
    (ok(w), ok(h))
}
pub fn write(pages: &dyn Pages, meta: &Meta, gray: bool) -> Win<Vec<u8>> {
    let ctx = context()?;
    let doc = Rc::new(RefCell::new(Doc::new(ctx.clone(), gray)));
    let tree = doc.borrow_mut().w.alloc();
    let mut kids = String::new();
    for i in 0..pages.count() {
        let size = page_size(pages, i);
        let unit = (size.0.max(size.1) * PT / MAX_SIDE).max(1.);
        let k = PT / unit;
        let (w, h) = (size.0 * k, size.1 * k);
        let place = Matrix3x2 {
            M11: k,
            M12: 0.,
            M21: 0.,
            M22: -k,
            M31: 0.,
            M32: h,
        };
        doc.borrow_mut().begin(size, place);
        let vector = record(&ctx, pages, i)
            .and_then(|l| unsafe { l.Stream(&Sink::over(doc.clone(), IDENTITY)) });
        let mut d = doc.borrow_mut();
        if vector.is_err() {
            // Something PDF cannot express, such as an effect. Keep the look as a picture.
            d.begin(size, place);
            d.raster(pages, i, size)?;
        }
        let (s, res) = d.end();
        let content = d.w.alloc();
        d.w.stream(content, "", s.as_bytes());
        let extra = if unit > 1. {
            format!("/UserUnit {}", writer::nums(&[unit], 5))
        } else {
            String::new()
        };
        let id = d.w.add(&format!(
            "<</Type/Page/Parent {tree} 0 R/MediaBox[0 0 {}]/Resources{}/Contents {content} 0 R{extra}>>",
            writer::nums(&[w, h], 3),
            res.dict()
        ));
        let _ = write!(kids, "{id} 0 R ");
    }
    let Ok(doc) = Rc::try_unwrap(doc) else {
        return Err(windows::Win32::Foundation::E_UNEXPECTED.into());
    };
    let mut d = doc.into_inner();
    for f in std::mem::take(&mut d.fonts.list) {
        f.finish(&mut d.w)
    }
    let mut w = d.w;
    w.object(
        tree,
        &format!("<</Type/Pages/Count {}/Kids[{kids}]>>", pages.count()),
    );
    let lang = if meta.language.is_empty() {
        String::new()
    } else {
        format!("/Lang {}", writer::text(&meta.language))
    };
    let root = w.add(&format!(
        "<</Type/Catalog/Pages {tree} 0 R{lang}/ViewerPreferences<</DisplayDocTitle {}>>>>",
        !meta.title.is_empty()
    ));
    let mut info = String::from("<</Producer(Warraq)");
    for (k, v) in [("Title", &meta.title), ("Author", &meta.author)] {
        if !v.is_empty() {
            let _ = write!(info, "/{k} {}", writer::text(v));
        }
    }
    let t = unsafe { GetSystemTime() };
    let _ = write!(
        info,
        "/CreationDate(D:{:04}{:02}{:02}{:02}{:02}{:02}Z)>>",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let info = w.add(&info);
    // Identifies the file, not a security measure.
    let half = |salt: u8| {
        let mut h = DefaultHasher::new();
        (salt, &w.out).hash(&mut h);
        h.finish() as u128
    };
    let id = half(0) << 64 | half(1);
    Ok(w.finish(root, info, id))
}
impl Doc {
    fn raster(&mut self, pages: &dyn Pages, i: usize, size: (f32, f32)) -> Win<()> {
        // About 240 dpi, less for very large pages.
        let k = (8000. / size.0.max(size.1)).min(2.5);
        let (w, h, px) = gfx().render(size.0, size.1, k, |p| {
            p.clear(Color::WHITE);
            pages.paint(i, p)
        })?;
        let id = self.images.pixels(w, h, px, self.gray, &mut self.w);
        let b = self.buf();
        b.res.add('X', id);
        let _ = writeln!(
            b.s,
            "q {}cm/X{id} Do Q",
            writer::nums(&[size.0, 0., 0., -size.1, 0., size.1], 3)
        );
        Ok(())
    }
}
