//! Pages for printing, painted from the finished file so paper and saved PDF always agree.
use crate::{model::State, raster::Sheets, read::Source, write};
use std::{cell::OnceCell, sync::Arc};
use warraq_ui::{
    editor::Pages,
    gfx::{Image, Painter},
    theme::{rect, Color},
};

const DPI: f32 = 300.;
const DIP: f32 = 96. / 72.;

pub struct Printed {
    st: State,
    main: Option<Arc<Source>>,
    sheets: OnceCell<Option<Sheets>>,
}
impl Printed {
    pub fn new(st: State, main: Option<Arc<Source>>) -> Printed {
        Printed {
            st,
            main,
            sheets: OnceCell::new(),
        }
    }
}
impl Pages for Printed {
    fn count(&self) -> usize {
        self.st.pages.len()
    }
    fn size(&self, page: usize) -> (f32, f32) {
        self.st.pages.get(page).map_or((1., 1.), |p| {
            let (w, h) = p.size();
            (w * DIP, h * DIP)
        })
    }
    fn paint(&self, page: usize, p: &Painter) {
        let (w, h) = self.size(page);
        let r = rect(0., 0., w, h);
        p.fill(r, Color::WHITE);
        let sheets = self.sheets.get_or_init(|| {
            write::save(&self.st, self.main.as_ref(), &write::Options::default())
                .ok()
                .map(|f| Sheets::new(f.0))
        });
        // Previews need far fewer pixels than paper.
        let k = (p.scale() * DIP).clamp(0.2, DPI / 72.);
        let size = (w / DIP, h / DIP);
        if let Some(b) = sheets.as_ref().and_then(|s| s.page(page, size, k)) {
            p.image(&Image::from_bgra(b.w, b.h, b.px), r)
        }
    }
}
