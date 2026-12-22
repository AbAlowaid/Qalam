//! Draws laid-out pages. The screen, print and PDF export share it, so paper colours never follow the theme.
use crate::{layout::*, model::*};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};
use warraq_ui::{
    editor,
    gfx::{rotate, Dash, Image, Painter},
    text::{Style, TextLayout},
    theme::*,
};
const MAX_SIDE: u32 = 2400;
/// Larger files are decoded on a worker.
const ASYNC_BYTES: usize = 60_000;
pub struct Decoded {
    key: usize,
    pixels: Option<(u32, u32, Vec<u8>)>,
}
pub fn decode_job(data: Arc<Vec<u8>>) -> Decoded {
    let key = Arc::as_ptr(&data) as usize;
    let pixels = Image::decode(&data, MAX_SIDE).map(|i| {
        let (w, h) = i.size();
        (w as u32, h as u32, i.pixels().to_vec())
    });
    Decoded { key, pixels }
}
enum Slot {
    Waiting,
    Ready(Image),
    Bad,
}
#[derive(Default)]
pub struct Images {
    /// The data stays alive, so an address cannot be reused while it is a key.
    map: HashMap<usize, (Slot, Arc<Vec<u8>>)>,
    pub wanted: Vec<Arc<Vec<u8>>>,
    /// Decode on the spot, for print.
    pub wait: bool,
}
impl Images {
    fn get(&mut self, data: &Arc<Vec<u8>>) -> &Slot {
        let (wait, wanted) = (self.wait, &mut self.wanted);
        &self
            .map
            .entry(Arc::as_ptr(data) as usize)
            .or_insert_with(|| {
                let s = if wait || data.len() < ASYNC_BYTES {
                    Image::decode(data, MAX_SIDE).map_or(Slot::Bad, Slot::Ready)
                } else {
                    wanted.push(data.clone());
                    Slot::Waiting
                };
                (s, data.clone())
            })
            .0
    }
    pub fn decoded(&mut self, d: Decoded) {
        if let Some(s) = self.map.get_mut(&d.key) {
            s.0 = d.pixels.map_or(Slot::Bad, |(w, h, p)| {
                Slot::Ready(Image::from_bgra(w, h, p))
            })
        }
    }
    pub fn clear(&mut self) {
        self.map.clear();
        self.wanted.clear()
    }
}
fn dash(k: LineKind) -> Dash {
    match k {
        LineKind::Dashed => Dash::Dash,
        LineKind::Dotted => Dash::Dot,
        _ => Dash::Solid,
    }
}
fn edge_line(p: &Painter, e: &Edge, a: Point, b: Point) {
    if e.kind == LineKind::None {
        return;
    }
    let w = e.w.max(p.px());
    if e.kind == LineKind::Double {
        let o = if a.x == b.x { pt(w, 0.) } else { pt(0., w) };
        for k in [-1., 1.] {
            p.line(
                pt(a.x + o.x * k, a.y + o.y * k),
                pt(b.x + o.x * k, b.y + o.y * k),
                e.color,
                (w * 0.6).max(p.px()),
            )
        }
    } else {
        p.line_dash(a, b, e.color, w, dash(e.kind))
    }
}
fn frame(p: &Painter, r: Rect, b: &[Edge; 4], rtl: bool, skip: (bool, bool)) {
    let (tl, tr) = (pt(r.x, r.y), pt(r.right(), r.y));
    let (bl, br) = (pt(r.x, r.bottom()), pt(r.right(), r.bottom()));
    let (right, left) = if rtl { (&b[3], &b[1]) } else { (&b[1], &b[3]) };
    if !skip.0 {
        edge_line(p, &b[0], tl, tr)
    }
    if !skip.1 {
        edge_line(p, &b[2], bl, br)
    }
    edge_line(p, left, tl, bl);
    edge_line(p, right, tr, br)
}
pub fn picture(p: &Painter, d: &Picture, r: Rect, img: &mut Images) {
    let draw = |p: &Painter, img: &mut Images| match img.get(&d.data) {
        Slot::Ready(i) => {
            let (w, h) = i.size();
            let c = d.crop;
            let src = rect(
                w * c[0],
                h * c[1],
                (w * (1. - c[0] - c[2])).max(1.),
                (h * (1. - c[1] - c[3])).max(1.),
            );
            p.image_part(i, r, (c != [0.; 4]).then_some(src), 1.)
        }
        s => {
            let bad = matches!(s, Slot::Bad);
            p.fill(r, rgb(0xf4f4f4));
            p.stroke(r.inset(0.5, 0.5), rgb(0xc8c8c8), 1.);
            if bad && r.w > 24. && r.h > 24. {
                p.icon("image", r, 20., rgb(0x808080))
            }
        }
    };
    if d.rot == 0. {
        draw(p, img)
    } else {
        p.with(rotate(d.rot, r.center()), |p| draw(p, img))
    }
}
/// Marks painted above shading and below text: byte ranges with a colour.
pub type Marks<'a> = &'a dyn Fn(Story, &Path) -> Vec<(std::ops::Range<usize>, Color)>;
pub fn frags(p: &Painter, d: &Doc, g: &Pages, v: &[Frag], img: &mut Images, marks: Marks) {
    let float = |f: &Frag, img: &mut Images, behind: bool| {
        if let FragKind::Float { r, id, .. } = &f.kind {
            if let Some(q) = d.picture(*id) {
                if (q.wrap == ImgWrap::Behind) == behind {
                    picture(p, q, *r, img)
                }
            }
        }
    };
    for f in v {
        float(f, img, true)
    }
    for f in v {
        if let FragKind::Cell {
            m, row, cell, r, ..
        } = &f.kind
        {
            if let Some(c) = m.t.rows[*row].cells[*cell].shade {
                p.fill(*r, c)
            }
        }
    }
    for f in v {
        match &f.kind {
            FragKind::Cell {
                m,
                row,
                cell,
                r,
                ends,
                ..
            } => {
                let c = &m.t.rows[*row].cells[*cell];
                frame(p, *r, &c.borders, m.t.rtl, (!ends.0, !ends.1))
            }
            FragKind::Lines {
                m,
                path,
                x,
                y,
                lines,
                join,
            } => {
                let r = f.rect();
                let (s, e) = (m.res.start.min(m.res.start + m.res.first), m.res.end);
                let (l, q) = if m.res.rtl { (e, s) } else { (s, e) };
                let bx = rect(r.x + l - 4., r.y - 1., r.w - l - q + 8., r.h + 2.);
                if let Some(c) = m.res.shade {
                    p.fill(bx, c)
                }
                if let Some(b) = &m.res.borders {
                    frame(p, bx, b, m.res.rtl, *join)
                }
                for (rg, c) in marks(f.story, path) {
                    for q in m.rects(d, rg, lines.clone()) {
                        p.fill(q.offset(*x, *y), c)
                    }
                }
                para(p, d, g, m, *x, *y, lines.clone(), img)
            }
            FragKind::Raw { r, b } => raw(p, *r, &b.text),
            FragKind::Rule(r) => p.fill(*r, rgb(0x808080)),
            FragKind::Float { .. } => {}
        }
    }
    for f in v {
        float(f, img, false)
    }
}
fn raw(p: &Painter, r: Rect, text: &str) {
    p.stroke(r.inset(0.5, 0.5), rgb(0xb8b8b8), 1.);
    let l = TextLayout::plain(
        text,
        &Style::ui(11.5, 400),
        &warraq_ui::text::Para {
            width: (r.w - 12.).max(1.),
            wrap: true,
            ..Default::default()
        },
    );
    p.clip(r, |p| p.text(&l, pt(r.x + 6., r.y + 4.), rgb(0x606060)))
}
#[allow(clippy::too_many_arguments)]
fn para(
    p: &Painter,
    d: &Doc,
    g: &Pages,
    m: &ParaM,
    x: f32,
    y: f32,
    lines: std::ops::Range<usize>,
    img: &mut Images,
) {
    let v = &m.lines[lines.clone()];
    let mut i = 0;
    while i < v.len() {
        let k = v[i].chunk;
        let n = v[i..].iter().take_while(|l| l.chunk == k).count();
        let c = &m.chunks[k];
        let whole = !c.partial && n == m.lines.iter().filter(|l| l.chunk == k).count();
        let l = m.layout(d, k);
        let at = pt(x + c.x, y + c.y);
        if whole {
            p.text(&l, at, Color::BLACK)
        } else {
            let (a, b) = (&v[i], &v[i + n - 1]);
            let r = rect(x - 60., y + a.y, m.width + 120., b.y + b.h - a.y);
            p.clip(r, |p| p.text(&l, at, Color::BLACK))
        }
        i += n
    }
    if lines.start == 0 {
        if let (Some(t), Some(first)) = (&m.label, m.lines.first()) {
            let l = label_layout(d, &m.para, t, m.res.rtl);
            let q = &l.lines()[0];
            let w = l.caret(t.len()).x.max(l.caret(0).x);
            let s = m.res.start + m.res.first;
            let lx = if m.res.rtl { m.width - s - w } else { s };
            p.text(&l, pt(x + lx, y + first.base - q.baseline), Color::BLACK)
        }
    }
    if !m.para.text.contains([OBJ, '\t']) {
        return;
    }
    let from = v.first().map_or(0, |l| l.range.start);
    let to = v.last().map_or(0, |l| l.range.end);
    for (b, ch) in m.para.text[from..to]
        .char_indices()
        .filter(|c| matches!(c.1, OBJ | '\t'))
    {
        let b = from + b;
        let s = m.para.style_at(b + ch.len_utf8());
        if ch == '\t' {
            if m.res
                .tabs
                .as_ref()
                .is_some_and(|t| t.iter().any(|t| t.leader != ' '))
            {
                leader(p, d, m, b, x, y)
            }
            continue;
        }
        let Some(o) = d.obj(s.object) else { continue };
        let Some(r) = m.rects(d, b..b + 3, lines.clone()).first().copied() else {
            continue;
        };
        let line = &m.lines[m.line_of(b)];
        match &**o {
            Obj::Picture(q) if q.wrap == ImgWrap::Inline => {
                let base = y + line.base;
                picture(p, q, rect(x + r.x, base - q.h, r.w, q.h), img)
            }
            Obj::PageNumber | Obj::PageCount | Obj::Footnote(_) => {
                let l = object_layout(d, s, &m.fields, &g.notes);
                p.text(
                    &l,
                    pt(x + r.x, y + line.base - l.lines()[0].baseline),
                    Color::BLACK,
                )
            }
            Obj::Raw { text, h, .. } => {
                let q = rect(x + r.x, y + line.base - h.min(line.h), r.w, h.min(line.h));
                raw(p, q, text)
            }
            _ => {}
        }
    }
}
fn leader(p: &Painter, d: &Doc, m: &ParaM, b: usize, x: f32, y: f32) {
    let k = m.line_of(b);
    let Some(r) = m.rects(d, b..b + 1, k..k + 1).first().copied() else {
        return;
    };
    // The stop is where the text after the tab begins, or what it is aligned to.
    let edge = if m.res.rtl { m.width - r.x } else { r.right() };
    let Some(t) = m
        .res
        .tabs
        .iter()
        .flat_map(|t| t.iter())
        .filter(|t| t.at > edge - r.w - 1.)
        .min_by(|a, b| a.at.total_cmp(&b.at))
    else {
        return;
    };
    let base = y + m.lines[k].base;
    let (a, z) = (x + r.x + 3., x + r.right() - 3.);
    if t.leader == ' ' || z <= a {
        return;
    }
    let ink = rgb(0x404040);
    match t.leader {
        '.' => {
            // Dots sit on a fixed grid, so rows of a table of contents line up.
            let mut q = (a / 5.).ceil() * 5.;
            while q < z {
                p.fill(rect(q, base - 1.2, 1.2, 1.2), ink);
                q += 5.
            }
        }
        '-' => p.line_dash(pt(a, base - 4.), pt(z, base - 4.), ink, 0.8, Dash::Dash),
        _ => p.line(pt(a, base), pt(z, base), ink, 0.8),
    }
}
/// The document as fixed pages for print and PDF.
pub struct Print {
    d: Doc,
    pages: Pages,
    e: RefCell<Engine>,
    img: RefCell<Images>,
}
impl Print {
    pub fn new(d: &Doc) -> Print {
        // Print layout, whatever the screen shows, and without deleted text marks changed.
        let mut e = Engine::default();
        let pages = e.run(d, None, 0.);
        Print {
            d: d.clone(),
            pages,
            e: RefCell::new(e),
            img: RefCell::new(Images {
                wait: true,
                ..Default::default()
            }),
        }
    }
}
impl editor::Pages for Print {
    fn count(&self) -> usize {
        self.pages.list.len()
    }
    fn size(&self, i: usize) -> (f32, f32) {
        self.pages.list.get(i).map_or((1., 1.), |p| (p.w, p.h))
    }
    fn paint(&self, i: usize, p: &Painter) {
        let Some(page) = self.pages.list.get(i) else {
            return;
        };
        let hf: Rc<Vec<Frag>> = self.e.borrow_mut().hf(&self.d, &self.pages, i);
        let mut img = self.img.borrow_mut();
        let none = |_: Story, _: &Path| vec![];
        frags(p, &self.d, &self.pages, &hf, &mut img, &none);
        frags(p, &self.d, &self.pages, &page.frags, &mut img, &none);
        // Keep memory flat over long documents.
        if i % 16 == 15 {
            img.clear();
            self.e.borrow().trim(&Default::default())
        }
    }
}
