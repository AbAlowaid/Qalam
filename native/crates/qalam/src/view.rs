//! The page canvas: layout, scrolling, zoom, painting, tools and typing.
use crate::{
    dialogs::Dialog,
    draw,
    editor::{Act, Qalam},
    model::*,
    read::{Field, FieldKind, Source},
    scan,
    textmap::PageText,
    write,
};
use std::{ops::Range, sync::Arc, time::Instant};
use warraq_ui::{
    edit::TextEdit,
    editor::{Cx, Request},
    gfx::{gfx, then, translate, Dash, Image, Matrix3x2},
    text::{Align, TextLayout},
    theme::*,
    ui::*,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SPACE};

const PAD: f32 = 20.;
const GAP: f32 = 14.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    Free = 0,
    #[default]
    Width = 1,
    Page = 2,
}
/// Keeps a spot of a page at a place in the window through layout changes.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    page: usize,
    x: f32,
    y: f32,
    at: Point,
}
pub struct View {
    pub area: Rect,
    /// 1.0 is actual size.
    pub zoom: f32,
    pub fit: Fit,
    pub two: bool,
    /// The page in view.
    pub page: usize,
    /// Scroll to this page and share of its height.
    pub stay: Option<(usize, f32)>,
    pub goto: TextEdit,
    pub x: f32,
    pub y: f32,
    boxes: Vec<Rect>,
    size: (f32, f32),
    key: Option<(u64, u32, u32, u32, bool)>,
    anchor: Option<Anchor>,
    zoomed: Option<Instant>,
    /// The page the user went to stays current until the view scrolls away.
    pin: Option<(usize, Option<f32>)>,
    px: f32,
}
impl Default for View {
    fn default() -> Self {
        View {
            area: Rect::default(),
            zoom: 1.,
            fit: Fit::Width,
            two: false,
            page: 0,
            stay: None,
            goto: TextEdit::default(),
            x: 0.,
            y: 0.,
            boxes: vec![],
            size: (0., 0.),
            key: None,
            anchor: None,
            zoomed: None,
            pin: None,
            px: 1.,
        }
    }
}
#[derive(Clone)]
pub enum What {
    Obj(u64),
    Field(Arc<Source>, usize),
}
pub struct Typing {
    pub what: What,
    pub edit: TextEdit,
    pub before: State,
    /// The object was made for this typing.
    pub fresh: bool,
    original: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Side(i8, i8),
    Turn,
    End(usize),
}
pub enum Gesture {
    Pan {
        from: (f32, f32),
        at: Point,
    },
    Caret,
    Select {
        jump: Option<usize>,
    },
    Marquee {
        page: usize,
        from: Point,
        to: Point,
        keep: Vec<u64>,
    },
    Move {
        page: usize,
        from: Point,
        before: State,
        objs: Vec<Arc<Obj>>,
        moved: bool,
        single: Option<u64>,
        guides: Vec<(bool, f32)>,
    },
    Grip {
        page: usize,
        grip: Grip,
        before: State,
        start: Arc<Obj>,
        moved: bool,
    },
    Draw {
        page: usize,
        pts: Vec<Point>,
    },
    Create {
        page: usize,
        kind: Kind,
        from: Point,
        to: Point,
    },
    Mark {
        page: usize,
        kind: Kind,
        from: Point,
        to: Point,
    },
    Erase {
        before: State,
        hit: bool,
    },
}
/// Two corners as a rectangle.
fn span(a: Point, b: Point) -> Rect {
    bounds(&[a, b])
}
fn page_id(p: &Page) -> Option<u64> {
    p.src.as_ref().map(|(s, i)| s.uid << 32 | *i as u64)
}
impl Qalam {
    pub fn k(&self) -> f32 {
        self.view.zoom * 96. / 72.
    }
    fn page_rect(&self, i: usize) -> Rect {
        let v = &self.view;
        let b = v.boxes.get(i).copied().unwrap_or_default();
        let snap = |a: f32| (a * v.px).round() / v.px;
        rect(
            snap(b.x + v.area.x - v.x),
            snap(b.y + v.area.y - v.y),
            b.w,
            b.h,
        )
    }
    fn mat(&self, i: usize) -> Matrix3x2 {
        let r = self.page_rect(i);
        self.st.pages[i].matrix(pt(r.x, r.y), self.k())
    }
    fn to_page(&self, i: usize, p: Point) -> Point {
        apply(&invert(&self.mat(i)), p)
    }
    /// Page under a window point.
    fn page_at(&self, p: Point) -> Option<usize> {
        (0..self.view.boxes.len()).find(|i| self.page_rect(*i).contains(p))
    }
    /// Page nearest to a window point.
    fn page_near(&self, p: Point) -> usize {
        let far = |i: &usize| {
            let r = self.page_rect(*i);
            (r.x - p.x).max(p.x - r.right()).max(0.) + (r.y - p.y).max(p.y - r.bottom()).max(0.)
        };
        (0..self.view.boxes.len())
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(0)
    }
    /// Page and spot in the middle of what is visible.
    pub fn view_center(&self) -> (usize, Point) {
        let c = self.view.area.center();
        let i = self.view.page.min(self.st.pages.len() - 1);
        if self.view.boxes.len() != self.st.pages.len() {
            return (i, self.st.pages[i].view().center());
        }
        let r = self.page_rect(i).intersect(&self.view.area);
        let c = if r.w > 0. && r.h > 0. { r.center() } else { c };
        (i, self.to_page(i, c))
    }
    pub fn goto(&mut self, page: usize) {
        let page = page.min(self.st.pages.len() - 1);
        self.view.stay = Some((page, 0.));
        self.view.pin = Some((page, None));
        self.view.page = page
    }
    pub fn zoom_to(&mut self, z: f32, at: Option<Point>) {
        let v = &self.view;
        let at = at.unwrap_or(v.area.center());
        if !v.boxes.is_empty() {
            let page = self.page_near(at);
            let r = self.page_rect(page);
            self.view.anchor = Some(Anchor {
                page,
                x: (at.x - r.x) / r.w.max(1.),
                y: (at.y - r.y) / r.h.max(1.),
                at,
            })
        }
        self.view.zoom = z.clamp(0.1, 16.)
    }
    fn arrange(&mut self, area: Rect) {
        let cols = if self.view.two { 2 } else { 1 };
        let sizes: Vec<(f32, f32)> = self.st.pages.iter().map(|p| p.size()).collect();
        self.view.page = self.view.page.min(sizes.len() - 1);
        if self.view.fit != Fit::Free {
            let row = |r: &[(f32, f32)]| {
                (
                    r.iter().map(|s| s.0).sum::<f32>(),
                    r.iter().map(|s| s.1).fold(0., f32::max),
                )
            };
            let room = (area.w - PAD * 2. - GAP * (cols - 1) as f32 - 6.).max(40.);
            let k = if self.view.fit == Fit::Width {
                let w = sizes.chunks(cols).map(|r| row(r).0).fold(1., f32::max);
                // Reading size on wide windows instead of giant pages.
                (room / w).min(2. * 96. / 72.)
            } else {
                let (w, h) = row(sizes
                    .chunks(cols)
                    .nth(self.view.page / cols)
                    .unwrap_or(&sizes[..1]));
                (room / w).min((area.h - PAD * 2.).max(40.) / h)
            };
            self.view.zoom = (k * 72. / 96.).clamp(0.1, 16.)
        }
        let k = self.k();
        let key = (
            self.st.rev,
            k.to_bits(),
            area.w.to_bits(),
            area.h.to_bits(),
            self.view.two,
        );
        let v = &mut self.view;
        if v.key != Some(key) || v.boxes.len() != sizes.len() || v.area != area {
            // Without a wish, the line at the top stays where it is.
            if v.anchor.is_none() && v.stay.is_none() && !v.boxes.is_empty() {
                let i = v.boxes.iter().position(|b| b.bottom() > v.y).unwrap_or(0);
                let b = v.boxes[i];
                v.anchor = Some(Anchor {
                    page: i,
                    x: (v.x + v.area.w / 2. - b.x) / b.w.max(1.),
                    y: (v.y - b.y) / b.h.max(1.),
                    at: pt(area.center().x, area.y),
                })
            }
            let rtl = self.main.as_ref().is_some_and(|m| m.rtl);
            let widest = sizes
                .chunks(cols)
                .map(|r| r.iter().map(|s| s.0 * k).sum::<f32>() + GAP * (r.len() - 1) as f32)
                .fold(0., f32::max);
            let width = (widest + PAD * 2.).max(area.w);
            let mut y = PAD;
            v.boxes.clear();
            for r in sizes.chunks(cols) {
                let w: f32 = r.iter().map(|s| s.0 * k).sum::<f32>() + GAP * (r.len() - 1) as f32;
                let h = r.iter().map(|s| s.1 * k).fold(0., f32::max);
                let mut x = (width - w) / 2.;
                let at = v.boxes.len();
                for s in r {
                    v.boxes.push(rect(x, y, s.0 * k, s.1 * k));
                    x += s.0 * k + GAP
                }
                if rtl && r.len() == 2 {
                    let left = v.boxes[at].x;
                    v.boxes[at + 1].x = left;
                    v.boxes[at].x = left + r[1].0 * k + GAP
                }
                y += h + GAP
            }
            v.size = (width, y - GAP + PAD);
            v.key = Some(key)
        }
        v.area = area;
        if let Some((i, f)) = v.stay.take() {
            let b = v.boxes[i.min(v.boxes.len() - 1)];
            v.y = b.y - if f == 0. { PAD.min(10.) } else { 0. } + b.h * f;
            v.x = (v.size.0 - area.w) / 2.;
            v.anchor = None
        }
        if let Some(a) = v.anchor.take() {
            let b = v.boxes[a.page.min(v.boxes.len() - 1)];
            v.x = b.x + b.w * a.x - (a.at.x - area.x);
            v.y = b.y + b.h * a.y - (a.at.y - area.y)
        }
        v.x = v.x.clamp(0., (v.size.0 - area.w).max(0.));
        v.y = v.y.clamp(0., (v.size.1 - area.h).max(0.));
        let mid = v.y + area.h * 0.35;
        let now = v
            .boxes
            .iter()
            .position(|b| b.bottom() + GAP / 2. >= mid)
            .unwrap_or(v.boxes.len() - 1);
        if let Some((page, y)) = v.pin {
            if page < v.boxes.len() && y.is_none_or(|y| (y - v.y).abs() < 1.) {
                v.pin = Some((page, Some(v.y)));
                v.page = page;
                return;
            }
            v.pin = None
        }
        // In a spread, keep the page the user went to.
        if v.boxes[v.page].y != v.boxes[now].y {
            v.page = now
        }
    }
    pub fn page_text(&self, i: usize) -> Option<Arc<PageText>> {
        let (s, k) = self.st.pages.get(i)?.src.as_ref()?;
        Some(s.text(*k))
    }
    /// Was the page text at this spot replaced?
    pub fn gone(&self, p: &Page, at: Point) -> bool {
        p.objs.iter().any(|o| {
            o.replaces
                .as_ref()
                .is_some_and(|r| r.regions.iter().any(|q| Rect::from(*q).contains(at)))
        })
    }
    fn sel_range(&self, page: usize) -> Option<Range<usize>> {
        let (a, b) = self.text_sel?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        if page < a.0 || page > b.0 || a == b {
            return None;
        }
        let s = if page == a.0 { a.1 } else { 0 };
        let e = if page == b.0 { b.1 } else { usize::MAX };
        Some(s..e)
    }
    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.text_sel?;
        let mut out = String::new();
        for i in a.0.min(b.0)..=a.0.max(b.0) {
            let (Some(r), Some(t)) = (self.sel_range(i), self.page_text(i)) else {
                continue;
            };
            let p = &self.st.pages[i];
            let e = r.end.min(t.text.len());
            for l in &t.lines {
                let (s, e) = (l.bytes.start.max(r.start), l.bytes.end.min(e));
                if s < e && !self.gone(p, l.rect.center()) {
                    if !out.is_empty() {
                        out.push('\n')
                    }
                    out.push_str(t.slice(s..e))
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
    pub fn selected_rects(&self) -> Vec<(usize, Vec<Rect>)> {
        let Some((a, b)) = self.text_sel else {
            return vec![];
        };
        (a.0.min(b.0)..=a.0.max(b.0))
            .filter_map(|i| {
                let t = self.page_text(i)?;
                let p = &self.st.pages[i];
                let mut v = t.rects(self.sel_range(i)?);
                v.retain(|r| !self.gone(p, r.center()));
                (!v.is_empty()).then_some((i, v))
            })
            .collect()
    }
    /// Scrolls so an area of a page is visible.
    pub fn reveal(&mut self, page: usize, r: Rect) {
        self.view.pin = Some((page, None));
        if self.view.boxes.len() != self.st.pages.len()
            || self.view.key.map(|k| k.0) != Some(self.st.rev)
        {
            let p = &self.st.pages[page];
            let q = map_rect(&p.matrix(pt(0., 0.), 1.), r);
            let f = (q.y / p.size().1 - 0.1).clamp(0.001, 1.);
            // A page that fits needs no share of its height.
            self.view.stay = Some((page, if self.view.fit == Fit::Page { 0. } else { f }));
            self.view.page = page;
            return;
        }
        let q = map_rect(&self.mat(page), r);
        let a = self.view.area.inset(24., 24.);
        if q.y < a.y || q.bottom() > a.bottom() {
            self.view.y += q.center().y - a.center().y
        }
        if q.x < a.x || q.right() > a.right() {
            self.view.x += if q.w > a.w {
                q.x - a.x
            } else {
                q.center().x - a.center().x
            }
        }
        self.view.page = page
    }
    pub fn reveal_sel(&mut self) {
        if let Some((i, b)) = self
            .sel
            .first()
            .and_then(|id| self.st.page_of(*id))
            .map(|(i, o)| (i, o.bounds()))
        {
            if self.view.boxes.len() == self.st.pages.len() {
                let q = map_rect(&self.mat(i), b);
                if q.overlaps(&self.view.area) {
                    return;
                }
            }
            self.reveal(i, b)
        }
    }
    fn ready(&mut self, o: &Arc<Obj>) -> &draw::Ready {
        if self.ready.len() > 4000 {
            self.ready.clear()
        }
        if self.images.len() > 200 {
            self.images.clear()
        }
        let fresh = self
            .ready
            .get(&o.id)
            .is_none_or(|r| !Arc::ptr_eq(&r.obj, o));
        if fresh {
            let images = &mut self.images;
            let r = draw::Ready::new(o, &mut |a| {
                images
                    .entry(Arc::as_ptr(a) as usize)
                    .or_insert_with(|| (a.clone(), Image::decode(&a.bytes, 3000)))
                    .1
                    .clone()
            });
            self.ready.insert(o.id, r);
        }
        &self.ready[&o.id]
    }
    /// Paints a page with its objects at `at`, `k` units per point.
    pub fn draw_page(&mut self, ui: &mut Ui, i: usize, at: Rect, k: f32, ask: bool) {
        let p = self.st.pages[i].clone();
        let m = p.matrix(pt(at.x, at.y), k);
        let seen = at.intersect(&ui.clip_rect());
        if seen.w <= 0. || seen.h <= 0. {
            return;
        }
        ui.p.fill(at, Color::WHITE);
        let base = map_rect(&invert(&m), seen);
        let mut pieces = vec![];
        let mut broken = false;
        if let Some((s, n)) = &p.src {
            let edit = write::PageEdit::of(&self.st, &p);
            let id = edit.as_ref().map_or(s.uid << 32 | *n as u64, |e| e.0);
            pieces = self.raster.page(s, *n, edit, k * ui.p.scale(), base, ask);
            broken = pieces.is_empty() && self.raster.failed(id)
        }
        let typing = match &self.typing {
            Some(Typing {
                what: What::Obj(id),
                ..
            }) => Some(*id),
            _ => None,
        };
        let painter = ui.p;
        painter.clip(at, |c| {
            c.with(m, |c| {
                for q in &pieces {
                    c.image(&q.img, q.at)
                }
                for o in p.objs.iter().filter(|o| !o.native) {
                    let b = o.bounds();
                    let near = rect(b.x - 30., b.y - 30., b.w + 60., b.h + 60.);
                    if !near.overlaps(&base) {
                        continue;
                    }
                    if let Some(r) = o.replaces.as_ref().filter(|r| r.covered) {
                        for q in &r.regions {
                            c.fill((*q).into(), r.cover)
                        }
                    }
                    self.ready(o).paint(c, typing == Some(o.id))
                }
            })
        });
        if broken {
            let s = ui
                .tr("This page could not be drawn.", "تعذّر عرض هذه الصفحة.")
                .to_owned();
            ui.label(at, &s, 13., 400, rgb(0x6e7b81), Align::Center)
        }
    }
    fn field_of(&self) -> Option<(usize, Field)> {
        match &self.typing.as_ref()?.what {
            What::Field(s, i) => {
                let f = s.fields.get(*i)?;
                let page = self.st.pages.iter().position(|p| {
                    p.src
                        .as_ref()
                        .is_some_and(|x| x.0.uid == s.uid && x.1 == f.page)
                })?;
                Some((page, f.clone()))
            }
            _ => None,
        }
    }
    /// Where typed text is: page, local space to window, layout, its place and shown text.
    fn typing_box(&self) -> Option<(usize, Matrix3x2, TextLayout, Point, String)> {
        let t = self.typing.as_ref()?;
        let mut shown = t.edit.text.clone();
        if !t.edit.compose.is_empty() {
            shown.insert_str(t.edit.caret.min(shown.len()), &t.edit.compose)
        }
        match &t.what {
            What::Obj(id) => {
                let (i, o) = self.st.page_of(*id)?;
                let (l, at) = draw::text_of(o, &shown);
                Some((i, then(o.matrix(), self.mat(i)), l, at, shown))
            }
            What::Field(..) => {
                let (i, f) = self.field_of()?;
                let mut f = f;
                // Edit a plain line; the finished field spreads into its cells.
                (f.comb, f.kind) = (false, FieldKind::Text);
                f.options.clear();
                if f.password {
                    shown = "*".repeat(shown.chars().count());
                    f.password = false
                }
                let m = then(translate(f.rect.x, f.rect.y), self.mat(i));
                let text = if shown.is_empty() { "\u{200b}" } else { &shown };
                let (l, at, _) = write::field_text(&f, text, f.rect.w, f.rect.h).pop()?;
                Some((i, m, l, at, shown))
            }
        }
    }
    /// Position in the shown text for a position in the edited text, and back.
    fn masked(&self, at: usize, back: bool) -> usize {
        let Some(t) = &self.typing else { return at };
        let secret = matches!(&t.what, What::Field(s, i) if s.fields[*i].password);
        if !secret {
            return at;
        }
        if back {
            t.edit
                .text
                .char_indices()
                .nth(at)
                .map_or(t.edit.text.len(), |x| x.0)
        } else {
            t.edit.text[..at].chars().count()
        }
    }
    /// Copies typed text into the object.
    pub fn typed(&mut self) {
        let Some(t) = &self.typing else { return };
        if let What::Obj(id) = t.what {
            let s = t.edit.text.clone();
            self.st.edit(id, |o| {
                o.text = s;
                draw::fit(o)
            })
        }
        self.st.rev = uid()
    }
    pub fn finish_typing(&mut self, cx: &mut Cx) {
        let Some(t) = self.typing.take() else { return };
        match t.what {
            What::Obj(id) => {
                let Some(o) = self.st.page_of(id).map(|x| x.1.clone()) else {
                    return;
                };
                let empty = o.text.trim().is_empty();
                let same = t.edit.text == t.original
                    && t.before.page_of(id).is_some_and(|b| b.1.style == o.style);
                if t.fresh
                    && (empty && o.replaces.is_none()
                        || o.replaces.is_some() && o.text == t.original)
                    || same
                {
                    self.st = t.before;
                    self.sel.retain(|i| *i != id);
                    return;
                }
                if empty && o.kind == Kind::Text && o.replaces.is_none() {
                    self.st.remove(id);
                    self.sel.clear()
                } else {
                    self.sel = vec![id]
                }
                if o.replaces.as_ref().is_some_and(|r| r.covered) {
                    cx.toast(
                        cx.tr(
                            "The original text could not be removed from the file here, so it was covered instead.",
                            "تعذّرت إزالة النص الأصلي من الملف هنا، لذلك غُطِّي بدلًا من ذلك.",
                        )
                        .to_owned(),
                    )
                }
                self.commit(t.before)
            }
            What::Field(s, i) => {
                if t.edit.text == t.original {
                    self.st = t.before;
                    return;
                }
                let key = (s.uid, s.fields[i].field);
                Arc::make_mut(&mut self.st.forms).insert(key, t.edit.text);
                self.commit(t.before)
            }
        }
    }
    fn begin(&mut self, what: What, edit: TextEdit, before: State, fresh: bool) {
        self.typing = Some(Typing {
            original: edit.text.clone(),
            what,
            edit,
            before,
            fresh,
        });
        self.sel.clear();
        self.text_sel = None
    }
    /// Starts typing in an object, with the caret at a window point.
    pub fn type_in(&mut self, id: u64, at: Option<Point>) {
        let Some(o) = self.st.page_of(id).map(|x| x.1.clone()) else {
            return;
        };
        if !o.kind.typed() {
            return;
        }
        self.begin(
            What::Obj(id),
            TextEdit::multi(o.text.clone()),
            self.st.clone(),
            false,
        );
        if let Some(c) = at.and_then(|p| self.caret_at(p)) {
            if let Some(t) = &mut self.typing {
                t.edit.move_to(c, false)
            }
        }
    }
    fn caret_at(&self, p: Point) -> Option<usize> {
        let (_, m, l, at, _) = self.typing_box()?;
        let q = apply(&invert(&m), p);
        let i = l.hit(pt(q.x - at.x, q.y - at.y));
        let n = self.typing.as_ref()?.edit.text.len();
        Some(self.masked(i, true).min(n))
    }
    pub fn new_text(&mut self, page: usize, at: Point, width: Option<f32>) {
        let mut o = Obj::new(Kind::Text, rect(at.x, at.y, width.unwrap_or(2.), 10.));
        o.style = self.props.style.clone();
        o.auto = width.is_none();
        let turn = self.st.pages[page].rot;
        o.rot = -turn as f32;
        draw::fit(&mut o);
        if turn == 0 && width.is_none() {
            o.y -= o.h / 2.
        }
        let before = self.st.clone();
        let id = o.id;
        if let Some(p) = self.st.page_mut(page) {
            p.objs.push(Arc::new(o))
        }
        self.begin(What::Obj(id), TextEdit::multi(""), before, true)
    }
    /// An object that stands in for lines of page text.
    pub fn lift(&self, page: usize, lines: Range<usize>) -> Option<Obj> {
        let p = &self.st.pages[page];
        let (src, index) = p.src.as_ref()?;
        let t = src.text(*index);
        let part = t.lines.get(lines)?;
        let first = part.first()?;
        let font = t.fonts.get(first.font)?;
        let text: Vec<String> = part
            .iter()
            .map(|l| t.slice(l.bytes.clone()).replace('\u{fffd}', ""))
            .collect();
        let regions: Vec<Rect2> = part.iter().map(|l| l.rect.into()).collect();
        let b = part.iter().map(|l| l.rect).reduce(|a, b| a.union(&b))?;
        let mut o = Obj::new(Kind::Text, b);
        o.text = text.join("\n");
        o.auto = true;
        o.style = TextStyle {
            family: family_for(font, first.rtl).into(),
            size: (first.size * 10.).round() / 10.,
            bold: font.bold,
            italic: font.italic,
            color: first.color,
            rtl: Some(first.rtl),
            ..Default::default()
        };
        if part.len() > 1 {
            let step = (part[part.len() - 1].baseline - first.baseline) / (part.len() - 1) as f32;
            o.style.line = (step / o.style.size).clamp(0.7, 4.);
            let spread = |f: &dyn Fn(&Rect) -> f32| {
                let v: Vec<f32> = part.iter().map(|l| f(&l.rect)).collect();
                v.iter().copied().fold(f32::MIN, f32::max)
                    - v.iter().copied().fold(f32::MAX, f32::min)
            };
            let (l, c, r) = (
                spread(&|r| r.x),
                spread(&|r| r.center().x),
                spread(&|r| r.right()),
            );
            let tight = o.style.size * 0.3;
            if c < tight && l > tight && r > tight {
                o.style.align = Align::Center
            } else if !first.rtl && r < tight && l > tight {
                o.style.align = Align::Right
            }
        }
        if first.turned {
            return None;
        }
        draw::fit(&mut o);
        o.x = match o.style.align {
            Align::Center => b.center().x - o.w / 2.,
            Align::Right => b.right() - o.w,
            _ if first.rtl => b.right() - o.w,
            _ => b.x,
        };
        let (l, _) = draw::text_of(&o, &o.text);
        o.y = first.baseline - l.lines().first().map_or(0., |l| l.y + l.baseline);
        let covered = t.scan.glyphs.iter().any(|g| {
            g.op.is_none()
                && regions
                    .iter()
                    .any(|r| Rect::from(*r).contains(g.rect.center()))
        });
        o.replaces = Some(Arc::new(Replaces {
            cover: page_id(p)
                .and_then(|id| self.raster.background(id, (p.w, p.h), b))
                .unwrap_or(Color::WHITE),
            covered,
            regions,
            original: o.text.clone(),
        }));
        Some(o)
    }
    pub fn edit_page_text(&mut self, page: usize, at: Point, cx: &mut Cx) -> bool {
        let Some(t) = self.page_text(page) else {
            return false;
        };
        let Some(l) = t.line_at(at, 3.) else {
            return false;
        };
        if self.gone(&self.st.pages[page], t.lines[l].rect.center()) {
            return false;
        }
        let block = t.block(l);
        let lost = t.lines[block.clone()].iter().any(|l| l.lost);
        let Some(o) = self.lift(page, block) else {
            cx.toast(
                cx.tr(
                    "Turned text cannot be edited in place. Cover it and add new text.",
                    "لا يمكن تعديل النص المائل في مكانه. غطِّه وأضف نصًا جديدًا.",
                )
                .to_owned(),
            );
            return true;
        };
        if lost {
            cx.toast(
                cx.tr(
                    "The PDF is missing letter information. Check the original before replacing.",
                    "بيانات الحروف ناقصة. راجع النص الأصلي قبل الاستبدال.",
                )
                .to_owned(),
            )
        }
        let before = self.st.clone();
        let (id, text) = (o.id, o.text.clone());
        if let Some(p) = self.st.page_mut(page) {
            p.objs.push(Arc::new(o))
        }
        self.begin(What::Obj(id), TextEdit::multi(text), before, true);
        let p = apply(&self.mat(page), at);
        if let (Some(c), Some(t)) = (self.caret_at(p), self.typing.as_mut()) {
            t.edit.move_to(c, false)
        }
        true
    }
    /// Current value of a field.
    fn value(&self, s: &Source, f: &Field) -> String {
        self.st
            .forms
            .get(&(s.uid, f.field))
            .cloned()
            .unwrap_or_else(|| f.value.clone())
    }
    fn field_at(&self, page: usize, at: Point) -> Option<(Arc<Source>, usize)> {
        let (s, n) = self.st.pages[page].src.as_ref()?;
        let i = s
            .fields
            .iter()
            .position(|f| f.page == *n && !f.readonly && f.rect.contains(at))?;
        Some((s.clone(), i))
    }
    fn set_field(&mut self, s: &Source, i: usize, v: String) {
        let key = (s.uid, s.fields[i].field);
        self.change(0, |st| {
            Arc::make_mut(&mut st.forms).insert(key, v);
        })
    }
    fn use_field(&mut self, ui: &mut Ui, page: usize, s: Arc<Source>, i: usize, at: Option<Point>) {
        let f = s.fields[i].clone();
        self.at_field = Some((page, i));
        let v = self.value(&s, &f);
        match f.kind {
            FieldKind::Check => {
                let v = if v == f.on {
                    String::new()
                } else {
                    f.on.clone()
                };
                self.set_field(&s, i, v)
            }
            FieldKind::Radio => {
                if v != f.on {
                    self.set_field(&s, i, f.on.clone())
                }
            }
            FieldKind::Combo | FieldKind::List => {
                let r = map_rect(&self.mat(page), f.rect);
                let id = ui.id("field-menu");
                ui.open_popup(id, r)
            }
            FieldKind::Text => {
                let e = if f.multiline {
                    TextEdit::multi(v)
                } else {
                    TextEdit::new(v)
                };
                self.begin(What::Field(s, i), e, self.st.clone(), false);
                match at.and_then(|p| self.caret_at(p)) {
                    Some(c) => {
                        if let Some(t) = &mut self.typing {
                            t.edit.move_to(c, false)
                        }
                    }
                    None => {
                        if let Some(t) = &mut self.typing {
                            t.edit.select_all()
                        }
                    }
                }
            }
        }
    }
    /// Moves keyboard focus through form fields.
    fn next_field(&mut self, ui: &mut Ui, back: bool, cx: &mut Cx) -> bool {
        let now = match &self.typing {
            Some(Typing {
                what: What::Field(_, i),
                ..
            }) => self.field_of().map(|f| (f.0, *i)),
            _ => self.at_field,
        };
        let mut all = vec![];
        for (n, p) in self.st.pages.iter().enumerate() {
            if let Some((s, k)) = &p.src {
                for (i, f) in s.fields.iter().enumerate() {
                    if f.page == *k && !f.readonly {
                        all.push((n, i))
                    }
                }
            }
        }
        if all.is_empty() {
            return false;
        }
        let at = now.and_then(|x| all.iter().position(|a| *a == x));
        let to = match (at, back) {
            (Some(0), true) => return false,
            (Some(a), true) => a - 1,
            (Some(a), false) if a + 1 == all.len() => return false,
            (Some(a), false) => a + 1,
            (None, true) => return false,
            (None, false) => all.iter().position(|a| a.0 >= self.view.page).unwrap_or(0),
        };
        self.finish_typing(cx);
        let (page, i) = all[to];
        let Some((s, _)) = self.st.pages[page].src.clone() else {
            return false;
        };
        self.at_field = Some((page, i));
        self.sel.clear();
        let r = s.fields[i].rect;
        self.reveal(page, r);
        if s.fields[i].kind == FieldKind::Text {
            self.use_field(ui, page, s, i, None)
        }
        true
    }
    fn grips(&self) -> Vec<(Grip, Point)> {
        if self.typing.is_some() || self.act != Act::Select {
            return vec![];
        }
        let [id] = self.sel[..] else { return vec![] };
        let Some((i, o)) = self.st.page_of(id) else {
            return vec![];
        };
        let m = then(o.matrix(), self.mat(i));
        if let Some((a, b)) = o.ends().filter(|_| o.kind.line()) {
            return vec![(Grip::End(0), apply(&m, a)), (Grip::End(1), apply(&m, b))];
        }
        let mut v = vec![];
        let at = |x: f32, y: f32| apply(&m, pt(o.w * x, o.h * y));
        if o.kind.resizes() {
            for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
                v.push((
                    Grip::Side(x, y),
                    at((x + 1) as f32 / 2., (y + 1) as f32 / 2.),
                ))
            }
            let (w, h) = (dist(at(0., 0.), at(1., 0.)), dist(at(0., 0.), at(0., 1.)));
            let free = !keeps_shape(o.kind);
            if free && h > 30. || o.kind == Kind::Text {
                v.push((Grip::Side(-1, 0), at(0., 0.5)));
                v.push((Grip::Side(1, 0), at(1., 0.5)))
            }
            if free && w > 30. && o.kind != Kind::Text {
                v.push((Grip::Side(0, -1), at(0.5, 0.)));
                v.push((Grip::Side(0, 1), at(0.5, 1.)))
            }
        }
        if o.kind.rotates() {
            let (t, c) = (at(0.5, 0.), at(0.5, 0.5));
            let d = dist(t, c).max(0.1);
            v.push((
                Grip::Turn,
                pt(t.x + (t.x - c.x) / d * 24., t.y + (t.y - c.y) / d * 24.),
            ))
        }
        v
    }
    fn grip_at(&self, p: Point, touch: bool) -> Option<Grip> {
        let reach = if touch { 18. } else { 8. };
        self.grips()
            .into_iter()
            .filter(|g| dist(g.1, p) <= reach)
            .min_by(|a, b| dist(a.1, p).total_cmp(&dist(b.1, p)))
            .map(|g| g.0)
    }
    fn obj_at(&self, page: usize, at: Point) -> Option<Arc<Obj>> {
        let slack = 4. / self.k();
        let p = &self.st.pages[page];
        let hit = |o: &&Arc<Obj>| o.hit(at, slack);
        // A selected object stays reachable under others.
        p.objs
            .iter()
            .filter(|o| self.sel.contains(&o.id))
            .find(hit)
            .or_else(|| p.objs.iter().rev().find(hit))
            .cloned()
    }
    fn text_hit(&self, page: usize, at: Point, reach: f32) -> Option<usize> {
        let t = self.page_text(page)?;
        let l = t.line_at(at, reach)?;
        if self.gone(&self.st.pages[page], t.lines[l].rect.center()) {
            return None;
        }
        t.hit(at, reach)
    }
    fn jump_at(&self, page: usize, at: Point) -> Option<usize> {
        let (s, n) = self.st.pages[page].src.as_ref()?;
        let to = s.jumps.iter().find(|j| j.0 == *n && j.1.contains(at))?.2;
        self.page_of_source(s.uid, to)
    }
    pub fn page_of_source(&self, uid: u64, index: usize) -> Option<usize> {
        self.st.pages.iter().position(|p| {
            p.src
                .as_ref()
                .is_some_and(|s| s.0.uid == uid && s.1 == index)
        })
    }
    fn press(&mut self, ui: &mut Ui, clicks: u8, touch: bool, cx: &mut Cx) {
        let p = ui.pos();
        let mods = ui.mods();
        self.at_field = None;
        if self.typing.is_some() {
            let inside = self.typing_box().is_some_and(|(i, m, l, at, _)| {
                let q = apply(&invert(&m), p);
                let r = match self.field_of() {
                    Some((_, f)) => rect(0., 0., f.rect.w, f.rect.h),
                    None => match &self.typing.as_ref().map(|t| &t.what) {
                        Some(What::Obj(id)) => self
                            .st
                            .page_of(*id)
                            .map_or(Rect::default(), |x| rect(0., 0., x.1.w, x.1.h)),
                        _ => rect(at.x, at.y, l.width, l.height),
                    },
                };
                let s = 5. / self.k();
                let _ = i;
                rect(r.x - s, r.y - s, r.w + s * 2., r.h + s * 2.).contains(q)
            });
            if inside {
                let c = self.caret_at(p);
                if let (Some(c), Some(t)) = (c, &mut self.typing) {
                    match clicks {
                        1 => t.edit.move_to(c, mods.shift),
                        2 => {
                            let w = warraq_ui::edit::word_at(&t.edit.text, c);
                            t.edit.move_to(w.start, false);
                            t.edit.move_to(w.end, true)
                        }
                        _ => t.edit.select_all(),
                    }
                }
                self.gesture = Some(Gesture::Caret);
                return;
            }
            self.finish_typing(cx);
            if self.act == Act::Text {
                self.act = Act::Select;
                return;
            }
        }
        let space = unsafe { GetKeyState(VK_SPACE.0 as i32) } < 0;
        let pan = Gesture::Pan {
            from: (self.view.x, self.view.y),
            at: p,
        };
        if self.act == Act::Pan || space {
            self.gesture = Some(pan);
            return;
        }
        // A double-click near an edge opens the object instead of grabbing a handle.
        if self.act == Act::Select && clicks < 2 {
            if let Some(grip) = self.grip_at(p, touch) {
                if let Some((page, o)) = self.st.page_of(self.sel[0]) {
                    self.gesture = Some(Gesture::Grip {
                        page,
                        grip,
                        before: self.st.clone(),
                        start: o.clone(),
                        moved: false,
                    });
                    return;
                }
            }
        }
        let Some(page) = self.page_at(p) else {
            self.sel.clear();
            self.text_sel = None;
            if touch {
                self.gesture = Some(pan)
            }
            return;
        };
        let at = self.to_page(page, p);
        match self.act {
            Act::Select => {
                if let Some(o) = self.obj_at(page, at) {
                    self.text_sel = None;
                    if clicks >= 2 {
                        self.open_obj(&o, p);
                        return;
                    }
                    let has = self.sel.contains(&o.id);
                    if mods.ctrl && o.kind == Kind::Link && !o.url.is_empty() {
                        cx.requests.push(Request::Link(o.url.clone()));
                        return;
                    }
                    if mods.shift || mods.ctrl {
                        if has {
                            self.sel.retain(|i| *i != o.id);
                            return;
                        }
                        self.sel.retain(|i| self.st.pages[page].obj(*i).is_some());
                        self.sel.push(o.id)
                    } else if !has {
                        self.sel = vec![o.id]
                    }
                    self.gesture = Some(Gesture::Move {
                        page,
                        from: at,
                        before: self.st.clone(),
                        objs: self.selected(),
                        moved: false,
                        single: has.then_some(o.id),
                        guides: vec![],
                    });
                    return;
                }
                self.sel.clear();
                if let Some((s, i)) = self.field_at(page, at) {
                    self.text_sel = None;
                    self.use_field(ui, page, s, i, Some(p));
                    return;
                }
                if clicks == 2 && self.edit_page_text(page, at, cx) {
                    return;
                }
                let jump = self.jump_at(page, at);
                if let Some(c) = self.text_hit(page, at, 2.) {
                    self.text_sel = Some(match self.text_sel {
                        Some((a, _)) if mods.shift => (a, (page, c)),
                        _ => ((page, c), (page, c)),
                    });
                    self.gesture = Some(if touch { pan } else { Gesture::Select { jump } });
                    return;
                }
                self.text_sel = None;
                if let Some(j) = jump {
                    self.goto(j);
                    return;
                }
                self.gesture = Some(if touch {
                    pan
                } else {
                    Gesture::Marquee {
                        page,
                        from: at,
                        to: at,
                        keep: vec![],
                    }
                })
            }
            Act::Text => {
                if let Some(o) = self.obj_at(page, at).filter(|o| o.kind.typed()) {
                    self.type_in(o.id, Some(p));
                    return;
                }
                if !self.edit_page_text(page, at, cx) {
                    self.new_text(page, at, None)
                }
            }
            Act::Pen => {
                self.gesture = Some(Gesture::Draw {
                    page,
                    pts: vec![at],
                })
            }
            Act::Eraser => {
                self.gesture = Some(Gesture::Erase {
                    before: self.st.clone(),
                    hit: false,
                });
                self.erase(p)
            }
            Act::Markup(kind) => {
                self.text_sel = self.text_hit(page, at, 6.).map(|c| ((page, c), (page, c)));
                self.gesture = Some(Gesture::Mark {
                    page,
                    kind,
                    from: at,
                    to: at,
                })
            }
            Act::Shape(kind) | Act::Mark(kind) => {
                self.gesture = Some(Gesture::Create {
                    page,
                    kind,
                    from: at,
                    to: at,
                })
            }
            Act::Link | Act::Whiteout | Act::Redact => {
                let kind = match self.act {
                    Act::Link => Kind::Link,
                    Act::Redact => Kind::Redact,
                    _ => Kind::Whiteout,
                };
                self.gesture = Some(Gesture::Create {
                    page,
                    kind,
                    from: at,
                    to: at,
                })
            }
            Act::Date => {
                let mut o = Obj::new(Kind::Text, rect(at.x, at.y, 2., 2.));
                o.style = self.props.style.clone();
                o.text = self.stamp.text();
                o.style.rtl = Some(self.stamp.ar);
                o.auto = true;
                o.rot = -self.st.pages[page].rot as f32;
                draw::fit(&mut o);
                (o.x, o.y) = (at.x - o.w / 2., at.y - o.h / 2.);
                self.add(page, vec![o]);
                self.act = Act::Select
            }
            Act::Note => {
                let mut o = Obj::new(Kind::Note, rect(at.x - 10., at.y - 10., 20., 20.));
                o.color = rgb(0xffd54a);
                self.act = Act::Select;
                self.dialog = Some(Dialog::note(Some((page, o)), String::new()))
            }
            Act::Pan => {}
        }
    }
    fn open_obj(&mut self, o: &Arc<Obj>, p: Point) {
        self.sel = vec![o.id];
        if o.kind.typed() {
            self.type_in(o.id, Some(p))
        } else if o.kind == Kind::Note {
            self.dialog = Some(Dialog::note(None, o.text.clone()))
        } else if o.kind == Kind::Link {
            self.link_dialog(false)
        } else if o.kind == Kind::Qr {
            self.link_dialog(true)
        }
    }
    fn erase(&mut self, p: Point) {
        let Some(page) = self.page_at(p) else { return };
        let at = self.to_page(page, p);
        let near = 6. / self.k();
        let mut any = false;
        for o in self.st.pages[page].clone().objs.iter() {
            if o.kind != Kind::Ink || !o.hit(at, near) {
                continue;
            }
            let q = apply(&invert(&o.matrix()), at);
            let reach = o.width / 2. + near;
            let abs = |s: &Vec<(f32, f32)>| -> Vec<Point> {
                s.iter().map(|p| pt(p.0 * o.w, p.1 * o.h)).collect()
            };
            let keep: Vec<Vec<Point>> = o
                .paths
                .iter()
                .map(abs)
                .filter(|s| {
                    !(s.windows(2).any(|w| seg_dist(q, w[0], w[1]) <= reach)
                        || s.len() == 1 && dist(s[0], q) <= reach)
                })
                .collect();
            if keep.len() == o.paths.len() {
                continue;
            }
            any = true;
            if keep.is_empty() {
                self.st.remove(o.id)
            } else {
                let m = o.matrix();
                let keep: Vec<Vec<Point>> = keep
                    .iter()
                    .map(|s| s.iter().map(|p| apply(&m, *p)).collect())
                    .collect();
                self.st.edit(o.id, |o| {
                    o.rot = 0.;
                    o.set_paths(&keep)
                })
            }
        }
        if let Some(Gesture::Erase { hit, .. }) = &mut self.gesture {
            *hit |= any
        }
    }
    /// The object a drag would create.
    fn draft(&self, kind: Kind, from: Point, to: Point, mods: Mods) -> Obj {
        let mut to = to;
        if mods.shift {
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            if kind.line() {
                // Steps of 45 degrees.
                let a = (dy.atan2(dx) / std::f32::consts::FRAC_PI_4).round()
                    * std::f32::consts::FRAC_PI_4;
                let l = dx.hypot(dy);
                to = pt(from.x + l * a.cos(), from.y + l * a.sin())
            } else {
                let d = dx.abs().max(dy.abs());
                to = pt(from.x + d * dx.signum(), from.y + d * dy.signum())
            }
        }
        let mut o = Obj::new(kind, span(from, to));
        o.width = self.props.stroke_width;
        o.color = self.props.stroke;
        if kind.line() {
            o.set_paths(&[vec![from, to]])
        }
        if kind.shape() {
            o.fill = self.props.fill;
            o.style = TextStyle {
                align: Align::Center,
                ..self.props.style.clone()
            }
        }
        if kind.mark() {
            o.color = self.props.mark
        }
        if kind == Kind::Link {
            o.width = 0.
        }
        o
    }
    fn drag(&mut self, ui: &mut Ui) {
        let p = ui.pos();
        let mods = ui.mods();
        let Some(mut g) = self.gesture.take() else {
            return;
        };
        match &mut g {
            Gesture::Pan { from, at } => {
                self.view.x = from.0 - (p.x - at.x);
                self.view.y = from.1 - (p.y - at.y);
                ui.cursor(Cursor::Hand)
            }
            Gesture::Caret => {
                let c = self.caret_at(p);
                if let (Some(c), Some(t)) = (c, &mut self.typing) {
                    t.edit.move_to(c, true)
                }
            }
            Gesture::Select { .. } => self.extend_text(p),
            Gesture::Mark { page, to, .. } => {
                *to = self.to_page(*page, p);
                if self.text_sel.is_some() {
                    self.extend_text(p)
                }
            }
            Gesture::Marquee {
                page,
                from,
                to,
                keep,
            } => {
                *to = self.to_page(*page, p);
                let r = span(*from, *to);
                self.sel = keep.clone();
                for o in &self.st.pages[*page].objs {
                    if r.overlaps(&o.bounds()) && !keep.contains(&o.id) {
                        self.sel.push(o.id)
                    }
                }
            }
            Gesture::Move {
                page,
                from,
                before,
                objs,
                moved,
                guides,
                ..
            } => {
                let at = self.to_page(*page, p);
                let k = self.k();
                let mut d = pt(at.x - from.x, at.y - from.y);
                if !*moved && d.x.hypot(d.y) * k < 4. {
                    self.gesture = Some(g);
                    return;
                }
                *moved = true;
                if mods.shift {
                    if d.x.abs() > d.y.abs() {
                        d.y = 0.
                    } else {
                        d.x = 0.
                    }
                }
                guides.clear();
                if !mods.alt {
                    snap(&before.pages[*page], objs, &mut d, 5. / k, guides)
                }
                self.st = before.clone();
                for o in objs.iter() {
                    self.st.edit(o.id, |n| {
                        n.x = o.x + d.x;
                        n.y = o.y + d.y
                    })
                }
                ui.cursor(Cursor::Move)
            }
            Gesture::Grip {
                page,
                grip,
                before,
                start,
                moved,
            } => {
                let at = self.to_page(*page, p);
                *moved = true;
                self.st = before.clone();
                let o = regrip(start, *grip, at, mods);
                self.st.edit(start.id, |n| *n = o)
            }
            Gesture::Draw { page, pts } => {
                let at = self.to_page(*page, p);
                if pts.last().is_none_or(|l| dist(*l, at) * self.k() > 1.) {
                    pts.push(at)
                }
            }
            Gesture::Create { page, to, .. } => *to = self.to_page(*page, p),
            Gesture::Erase { .. } => {
                self.gesture = Some(g);
                self.erase(p);
                return;
            }
        }
        self.gesture = Some(g)
    }
    fn extend_text(&mut self, p: Point) {
        let page = self.page_near(p);
        let at = self.to_page(page, p);
        if let Some(t) = self.page_text(page) {
            if let (Some(c), Some(s)) = (t.hit(at, f32::MAX), &mut self.text_sel) {
                s.1 = (page, c)
            }
        }
    }
    fn release(&mut self, ui: &mut Ui) {
        let mods = ui.mods();
        let Some(g) = self.gesture.take() else { return };
        match g {
            Gesture::Pan { .. } | Gesture::Caret | Gesture::Marquee { .. } => {}
            Gesture::Select { jump } => {
                if self.text_sel.is_some_and(|s| s.0 == s.1) {
                    self.text_sel = None;
                    if let Some(j) = jump {
                        self.goto(j)
                    }
                }
            }
            Gesture::Move {
                page,
                before,
                moved,
                single,
                ..
            } => {
                if moved {
                    self.change_page(page, ui.pos());
                    self.commit(before)
                } else if let Some(id) = single.filter(|_| !mods.ctrl && !mods.shift) {
                    self.sel = vec![id]
                }
            }
            Gesture::Grip { before, moved, .. } => {
                if moved {
                    self.commit(before)
                }
            }
            Gesture::Draw { page, pts } => {
                let mut o = Obj::new(Kind::Ink, Rect::default());
                o.color = self.props.ink;
                o.width = self.props.ink_width;
                o.set_paths(&[simplify(&pts, 0.35 / self.k())]);
                self.add(page, vec![o]);
                self.sel.clear()
            }
            Gesture::Create {
                page,
                kind,
                from,
                to,
            } => {
                let small = dist(from, to) * self.k() < 5.;
                let mut o = self.draft(kind, from, to, mods);
                if small {
                    let (w, h) = match kind {
                        k if k.mark() => (20., 20.),
                        Kind::Line | Kind::Arrow => (120., 0.),
                        Kind::Whiteout | Kind::Redact | Kind::Link => return,
                        _ => (130., 80.),
                    };
                    let r = rect(from.x - w / 2., from.y - h / 2., w, h);
                    if kind.line() {
                        o.set_paths(&[vec![pt(r.x, r.y), pt(r.right(), r.y)]])
                    } else {
                        o.set_rect(r)
                    }
                }
                self.add(page, vec![o]);
                if kind == Kind::Link {
                    self.act = Act::Select;
                    self.link_dialog(false)
                } else if kind.shape() || kind.line() {
                    self.act = Act::Select
                } else {
                    self.sel.clear()
                }
            }
            Gesture::Mark {
                page,
                kind,
                from,
                to,
            } => {
                let mut objs = vec![];
                for (i, r) in self.selected_rects() {
                    objs.push((i, self.markup(kind, &r)))
                }
                let r = span(from, to);
                if self.text_sel.is_none() && kind == Kind::Highlight && r.w > 3. && r.h > 3. {
                    objs.push((page, self.markup(kind, &[r])))
                }
                self.text_sel = None;
                if !objs.is_empty() {
                    self.change(0, |s| {
                        for (i, o) in objs {
                            if let Some(p) = s.page_mut(i) {
                                p.objs.push(Arc::new(o))
                            }
                        }
                    })
                }
            }
            Gesture::Erase { before, hit } => {
                if hit {
                    self.commit(before)
                }
            }
        }
    }
    /// Objects dropped over another page move there.
    fn change_page(&mut self, page: usize, p: Point) {
        let Some(to) = self.page_at(p).filter(|t| *t != page) else {
            return;
        };
        let m = then(self.mat(page), invert(&self.mat(to)));
        let turn = (self.st.pages[page].rot - self.st.pages[to].rot) as f32;
        for id in self.sel.clone() {
            let Some(mut o) = self.st.pages[page].obj(id).map(|o| (**o).clone()) else {
                continue;
            };
            self.st.remove(id);
            let c = apply(&m, o.rect().center());
            o.x = c.x - o.w / 2.;
            o.y = c.y - o.h / 2.;
            if o.kind.rotates() {
                o.rot = (o.rot + turn).rem_euclid(360.)
            }
            // The annotation stays with its old page and is written anew here.
            (o.origin, o.native) = (None, false);
            if let Some(p) = self.st.page_mut(to) {
                p.objs.push(Arc::new(o))
            }
        }
    }
    pub fn cancel(&mut self) {
        match self.gesture.take() {
            Some(Gesture::Pan { from, .. }) => (self.view.x, self.view.y) = from,
            Some(
                Gesture::Move { before, .. }
                | Gesture::Grip { before, .. }
                | Gesture::Erase { before, .. },
            ) => self.st = before,
            Some(Gesture::Marquee { keep, .. }) => self.sel = keep,
            Some(Gesture::Select { .. } | Gesture::Mark { .. }) => self.text_sel = None,
            _ => {}
        }
    }
    /// Keys while no text is being typed. Returns false for keys it does not use.
    fn keys(&mut self, ui: &mut Ui, k: u16, cx: &mut Cx) -> bool {
        let m = ui.mods();
        let page = self.view.area.h - 40.;
        let step = if m.shift { 10. } else { 1. };
        let arrow = match k {
            key::LEFT => Some((-1., 0.)),
            key::RIGHT => Some((1., 0.)),
            key::UP => Some((0., -1.)),
            key::DOWN => Some((0., 1.)),
            _ => None,
        };
        if let Some((dx, dy)) = arrow {
            if m.ctrl || m.alt {
                return false;
            }
            if self.sel.is_empty() {
                self.view.x += dx * 48.;
                self.view.y += dy * 48.
            } else {
                let turn = self
                    .st
                    .page_of(self.sel[0])
                    .map_or(0, |x| self.st.pages[x.0].rot);
                let d = apply(
                    &warraq_ui::gfx::rotate(-turn as f32, pt(0., 0.)),
                    pt(dx * step, dy * step),
                );
                self.edit_sel(3, |o| {
                    o.x += d.x;
                    o.y += d.y
                })
            }
            return true;
        }
        match k {
            key::ESC => {
                if self.gesture.is_some() {
                    self.cancel()
                } else if !self.sel.is_empty() || self.text_sel.is_some() || self.at_field.is_some()
                {
                    self.sel.clear();
                    self.text_sel = None;
                    self.at_field = None
                } else if self.act != Act::Select {
                    self.act = Act::Select
                } else {
                    return false;
                }
            }
            key::DELETE | key::BACK if !self.sel.is_empty() => self.delete_sel(),
            key::PGUP => self.view.y -= page,
            key::PGDN => self.view.y += page,
            key::HOME => self.goto(0),
            key::END => self.goto(self.st.pages.len() - 1),
            key::ENTER | key::SPACE if self.at_field.is_some() => {
                if let Some((page, i)) = self.at_field {
                    if let Some((s, _)) = self.st.pages[page].src.clone() {
                        self.use_field(ui, page, s, i, None)
                    }
                }
            }
            key::ENTER => {
                let Some(o) = self.current() else {
                    return false;
                };
                let c = self.view.area.center();
                self.open_obj(&o, c);
                if let Some(t) = &mut self.typing {
                    t.edit.select_all()
                }
            }
            key::SPACE => {}
            key::TAB if !m.ctrl && !m.alt => return self.next_field(ui, m.shift, cx),
            _ if !m.ctrl && !m.alt => {
                let cmd = match k as u8 {
                    b'V' => "select",
                    b'T' => "text",
                    b'P' => "pen",
                    b'E' => "eraser",
                    b'H' => "highlight",
                    b'R' => "rect",
                    b'I' => "image",
                    b'S' => "sign",
                    b'L' => "link",
                    b'N' => "note",
                    _ => return false,
                };
                if k > 255 {
                    return false;
                }
                self.command_now(cmd, cx)
            }
            _ => return false,
        }
        true
    }
    fn command_now(&mut self, cmd: &str, cx: &mut Cx) {
        use warraq_ui::editor::Editor;
        self.command(cmd, "", cx);
    }
    fn type_event(&mut self, ui: &mut Ui, ev: &Event, cx: &mut Cx) -> bool {
        match ev {
            Event::Key(key::ESC) => {
                self.finish_typing(cx);
                if self.act == Act::Text {
                    self.act = Act::Select
                }
                return true;
            }
            Event::Key(key::TAB) => {
                let field = matches!(
                    &self.typing,
                    Some(Typing {
                        what: What::Field(..),
                        ..
                    })
                );
                return field && self.next_field(ui, ui.mods().shift, cx);
            }
            Event::Key(key::ENTER) if self.typing.as_ref().is_some_and(|t| !t.edit.multiline) => {
                self.finish_typing(cx);
                return true;
            }
            _ => {}
        }
        let Some((_, _, l, _, _)) = self.typing_box() else {
            return false;
        };
        let max = match self.typing.as_ref().map(|t| &t.what) {
            Some(What::Field(s, i)) => s.fields[*i].max,
            _ => 0,
        };
        let m = ui.mods();
        let Some(t) = &mut self.typing else {
            return false;
        };
        let old = t.edit.text.clone();
        let used = edit_event(&mut t.edit, ev, m, &l);
        if max > 0 && t.edit.text.chars().count() > max && t.edit.text.len() > old.len() {
            t.edit.undo();
        }
        if t.edit.text != old {
            self.typed();
            self.show_caret()
        }
        used
    }
    fn show_caret(&mut self) {
        let Some((_, m, l, at, _)) = self.typing_box() else {
            return;
        };
        let c = self.typing.as_ref().map_or(0, |t| t.edit.caret);
        let r = l.caret(self.masked(c, false));
        let q = map_rect(&m, rect(at.x + r.x, at.y + r.y, 1., r.h));
        let a = self.view.area.inset(12., 12.);
        if q.y < a.y {
            self.view.y -= a.y - q.y
        } else if q.bottom() > a.bottom() {
            self.view.y += q.bottom() - a.bottom()
        }
        if q.x < a.x {
            self.view.x -= a.x - q.x
        } else if q.right() > a.right() {
            self.view.x += q.right() - a.right()
        }
    }
    fn point(&self, ui: &mut Ui) {
        let p = ui.pos();
        if let Some(g) = self.grip_at(p, false) {
            let turn = self
                .sel
                .first()
                .and_then(|id| self.st.page_of(*id))
                .map_or(0., |(i, o)| o.rot + self.st.pages[i].rot as f32);
            ui.cursor(match g {
                Grip::Side(x, y) => {
                    let a = (y as f32).atan2(x as f32).to_degrees() + turn;
                    match ((a / 45.).round() as i32).rem_euclid(4) {
                        0 => Cursor::SizeWE,
                        1 => Cursor::SizeNWSE,
                        2 => Cursor::SizeNS,
                        _ => Cursor::SizeNESW,
                    }
                }
                Grip::Turn => Cursor::Hand,
                Grip::End(_) => Cursor::Cross,
            });
            return;
        }
        let page = self.page_at(p);
        let at = page.map(|i| (i, self.to_page(i, p)));
        ui.cursor(match (self.act, at) {
            (Act::Pan, _) => Cursor::Hand,
            (_, None) => Cursor::Arrow,
            (Act::Select, Some((i, q))) => {
                if self.typing.is_some() && self.typing_hover(p) {
                    Cursor::Text
                } else if self.obj_at(i, q).is_some() {
                    Cursor::Move
                } else if self.field_at(i, q).is_some() || self.jump_at(i, q).is_some() {
                    Cursor::Hand
                } else if self.text_hit(i, q, 2.).is_some() {
                    Cursor::Text
                } else {
                    Cursor::Arrow
                }
            }
            (Act::Text | Act::Markup(_), _) => Cursor::Text,
            _ => Cursor::Cross,
        })
    }
    fn typing_hover(&self, p: Point) -> bool {
        self.typing_box().is_some_and(|(_, m, l, at, _)| {
            rect(at.x, at.y, l.width.max(4.), l.height).contains(apply(&invert(&m), p))
        })
    }
    fn context_menu(&mut self, ui: &mut Ui) -> Vec<Item> {
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let mut v = vec![];
        if let Some(o) = self.current().filter(|_| !self.sel.is_empty()) {
            if o.kind.typed() {
                v.push(item("typein", t("Edit text", "تعديل النص")).icon("textT"))
            }
            if o.kind == Kind::Link {
                v.push(
                    item("openlink", t("Open link", "فتح الرابط"))
                        .icon("open")
                        .on(!o.url.is_empty()),
                );
                v.push(item("editlink", t("Web address", "عنوان الموقع")).icon("link"))
            }
            if o.kind == Kind::Image {
                v.push(item("cutout", t("Remove background", "إزالة الخلفية")).icon("scan"))
            }
            if !o.tag.is_empty() {
                v.push(
                    item(
                        "selecttag",
                        t("Select all page numbers", "تحديد كل أرقام الصفحات"),
                    )
                    .icon("pageNum"),
                )
            }
            if !v.is_empty() {
                v.push(separator())
            }
            v.extend([
                item("cut", t("Cut", "قص")).icon("cut").key("Ctrl+X"),
                item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
                item("duplicate", t("Duplicate", "تكرار"))
                    .icon("dup")
                    .key("Ctrl+D"),
                separator(),
                item("front", t("Bring to front", "إحضار إلى الأمام")).icon("front"),
                item("back", t("Send to back", "إرسال إلى الخلف")).icon("back"),
                item("turn", t("Rotate 90 degrees", "تدوير 90 درجة"))
                    .icon("rotate")
                    .on(o.kind.rotates()),
                separator(),
                item("delete", t("Delete", "حذف")).icon("trash").key("Del"),
            ]);
            return v;
        }
        if self.text_sel.is_some() {
            return vec![
                item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
                separator(),
                item("highlight", t("Highlight", "تمييز")).icon("highlighter"),
                item("underline-text", t("Underline", "تسطير")).icon("underline"),
                item("strike-text", t("Strikethrough", "شطب")).icon("strike"),
                item("link", t("Link", "رابط")).icon("link"),
                separator(),
                item("redact", t("Redact", "حجب نهائي")).icon("blackout"),
            ];
        }
        let on_text = self
            .menu_at
            .is_some_and(|(p, at)| self.text_hit(p, at, 2.).is_some());
        if on_text {
            v.push(item("edittext", t("Edit text", "تعديل النص")).icon("textT"))
        }
        v.extend([
            item("texthere", t("Add text here", "إضافة نص هنا")).icon("text"),
            item("image", t("Add an image", "إضافة صورة")).icon("image"),
            item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
            separator(),
            item("pageright", t("Rotate page right", "تدوير الصفحة لليمين")).icon("rotateR"),
            item("crop", t("Crop page…", "قص الصفحة…")).icon("crop"),
            item("pagedup", t("Duplicate page", "تكرار الصفحة")).icon("dup"),
            item("pagedel", t("Delete page", "حذف الصفحة"))
                .icon("trash")
                .on(self.st.pages.len() > 1),
        ]);
        v
    }
    pub fn canvas(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        use warraq_ui::editor::Editor;
        self.view.px = ui.p.scale();
        self.arrange(area);
        let id = ui.id("pages");
        let inner = rect(
            if ui.ar { area.x + 12. } else { area.x },
            area.y,
            area.w - 12.,
            area.h,
        );
        let name = ui.tr("Document", "المستند").to_owned();
        let menu = ui.id("page-menu");
        let fields = ui.id("field-menu");
        let ev = ui.canvas(id, inner, &name, None);
        match ev {
            Event::None => {}
            Event::Wheel { dx, dy } => {
                if ui.mods().shift && dx == 0. {
                    self.view.x -= dy
                } else {
                    self.view.x -= dx;
                    self.view.y -= dy
                }
            }
            Event::Zoom(f) => {
                self.view.fit = Fit::Free;
                self.view.zoomed = Some(Instant::now());
                let z = self.view.zoom * f;
                self.zoom_to(z, Some(ui.pos()));
                ui.again()
            }
            Event::Down {
                button: Button::Left,
                clicks,
                touch,
            } => {
                self.press(ui, clicks, touch, cx);
                ui.again()
            }
            Event::Down {
                button: Button::Right,
                ..
            } => {
                self.finish_typing(cx);
                self.menu_at = self
                    .page_at(ui.pos())
                    .map(|i| (i, self.to_page(i, ui.pos())));
                if let Some((page, at)) = self.menu_at {
                    self.view.page = page;
                    match self.obj_at(page, at) {
                        Some(o) if !self.sel.contains(&o.id) => {
                            self.sel = vec![o.id];
                            self.text_sel = None
                        }
                        Some(_) => {}
                        None => self.sel.clear(),
                    }
                    ui.open_menu_at_pointer(menu)
                }
                ui.again()
            }
            Event::Down { .. } => {
                self.gesture = Some(Gesture::Pan {
                    from: (self.view.x, self.view.y),
                    at: ui.pos(),
                })
            }
            Event::Move if self.gesture.is_some() => self.drag(ui),
            Event::Move => {}
            Event::Up { .. } => {
                self.drag_last(ui);
                self.release(ui);
                ui.again()
            }
            Event::Cancel => {
                self.cancel();
                ui.again()
            }
            ev => {
                let used = if self.typing.is_some() && self.gesture.is_none() {
                    self.type_event(ui, &ev, cx)
                } else if let Event::Key(k) = ev {
                    self.keys(ui, k, cx)
                } else {
                    false
                };
                if used {
                    ui.again()
                } else {
                    ui.give_back(ev)
                }
            }
        }
        if self.gesture.is_none() && ui.over(inner) {
            self.point(ui)
        }
        self.edge_scroll(ui);
        if self.typing.is_some() && !ui.focused(id) && self.dialog.is_none() {
            // Toolbar choices apply to the text being typed, then typing goes on.
            if self.typing_returns(ui) {
                ui.focus(id)
            }
        }
        self.arrange(area);
        let settle = self
            .view
            .zoomed
            .is_none_or(|z| z.elapsed().as_millis() > 140);
        if !settle {
            ui.wake(150)
        }
        ui.p.fill(area, ui.t.desk);
        ui.clip(area, |ui| self.paint(ui, area, settle));
        let vbar = ui.id("pages-v");
        self.view.y = ui.scrollbar(vbar, area, self.view.size.1, self.view.y);
        if self.view.size.0 > area.w + 1. {
            let hbar = ui.id("pages-h");
            self.view.x = ui.scrollbar_h(hbar, area, self.view.size.0, self.view.x)
        }
        if ui.popup_open(menu) {
            let items = self.context_menu(ui);
            if let Some(i) = ui.menu(menu, &items, 200.) {
                self.command(&i.cmd, &i.arg, cx);
                ui.again()
            }
        }
        if ui.popup_open(fields) {
            let list = self.at_field.and_then(|(p, i)| {
                let (s, _) = self.st.pages.get(p)?.src.clone()?;
                Some((s, i))
            });
            if let Some((s, i)) = list {
                let f = &s.fields[i];
                let now = self.value(&s, f);
                let mut items: Vec<Item> = f
                    .options
                    .iter()
                    .map(|o| item("pick", o.1.clone()).arg(o.0.clone()).check(o.0 == now))
                    .collect();
                items.push(separator());
                if f.editable {
                    items.push(
                        item("type", ui.tr("Type a value", "اكتب قيمة").to_owned()).icon("textT"),
                    )
                }
                items.push(item("pick", ui.tr("Clear", "مسح").to_owned()).icon("eraser"));
                if let Some(c) = ui.menu(fields, &items, 160.) {
                    if c.cmd == "type" {
                        self.begin(
                            What::Field(s, i),
                            TextEdit::all(now),
                            self.st.clone(),
                            false,
                        )
                    } else {
                        self.set_field(&s, i, c.arg)
                    }
                    ui.again()
                }
            }
        }
    }
    fn typing_returns(&self, ui: &Ui) -> bool {
        !ui.box_focused("goto") && !ui.box_focused("find") && !ui.box_focused("with")
    }
    fn drag_last(&mut self, ui: &mut Ui) {
        let still = dist(ui.pos(), ui.press_pos()) < 0.5;
        if !still && !matches!(self.gesture, Some(Gesture::Erase { .. })) {
            self.drag(ui)
        }
    }
    fn edge_scroll(&mut self, ui: &mut Ui) {
        if !matches!(
            self.gesture,
            Some(
                Gesture::Select { .. }
                    | Gesture::Mark { .. }
                    | Gesture::Marquee { .. }
                    | Gesture::Move { moved: true, .. }
                    | Gesture::Create { .. }
            )
        ) {
            return;
        }
        let (a, p) = (self.view.area, ui.pos());
        let push =
            |v: f32, lo: f32, hi: f32| ((v - hi).max(0.) - (lo - v).max(0.)).clamp(-40., 40.) * 0.5;
        let d = (push(p.x, a.x, a.right()), push(p.y, a.y, a.bottom()));
        if d.0 != 0. || d.1 != 0. {
            let old = (self.view.x, self.view.y);
            self.view.x += d.0;
            self.view.y += d.1;
            self.arrange(a);
            if old != (self.view.x, self.view.y) {
                self.drag(ui);
                ui.wake(16)
            }
        }
    }
    fn paint(&mut self, ui: &mut Ui, area: Rect, settle: bool) {
        let k = self.k();
        let mut seen = vec![];
        for i in 0..self.st.pages.len() {
            let r = self.page_rect(i);
            if r.overlaps(&area) {
                seen.push((i, r))
            } else if r.y > area.bottom() {
                break;
            }
        }
        for (i, r) in &seen {
            ui.p.shadow(
                *r,
                1.,
                8.,
                Color::BLACK.alpha(if ui.t.dark { 0.4 } else { 0.14 }),
            );
            self.draw_page(ui, *i, *r, k, settle);
            self.overlay(ui, *i, *r)
        }
        // The next page is ready before it scrolls in.
        if let (Some((i, _)), true) = (seen.last(), settle) {
            if let Some(p) = self.st.pages.get(i + 1).cloned() {
                if let Some((s, n)) = &p.src {
                    let e = write::PageEdit::of(&self.st, &p);
                    self.raster.page(
                        s,
                        *n,
                        e,
                        k * ui.p.scale(),
                        rect(0., 0., p.w, p.h.min(500.)),
                        true,
                    );
                }
            }
        }
        self.chrome(ui);
        self.typing_paint(ui)
    }
    /// Selection, search hits, fields and drafts over a page.
    fn overlay(&mut self, ui: &mut Ui, i: usize, r: Rect) {
        let m = self.mat(i);
        let page = self.st.pages[i].clone();
        let accent = Theme::get(Tool::Qalam, false).accent;
        let k = self.k();
        let painter = ui.p;
        painter.clip(r, |c| {
            if let Some((s, n)) = &page.src {
                for (fi, f) in s.fields.iter().enumerate() {
                    if f.page != *n || f.readonly {
                        continue;
                    }
                    let q = map_rect(&m, f.rect);
                    if q.overlaps(&ui.clip_rect()) {
                        c.fill(q, rgb(0x2d5fa8).alpha(0.1));
                        if self.at_field == Some((i, fi)) {
                            c.round_stroke(q.inset(-2., -2.), 3., accent, 2.)
                        }
                    }
                }
            }
            for o in page.objs.iter().filter(|o| o.kind == Kind::Link) {
                c.round_dash(
                    map_rect(&m, o.rect()),
                    2.,
                    rgb(0x2d5fa8).alpha(0.7),
                    1.,
                    Dash::Dash,
                )
            }
            for o in page.objs.iter().filter(|o| o.kind == Kind::Whiteout) {
                // White on white would be impossible to find again.
                c.round_dash(
                    map_rect(&m, o.rect()),
                    0.,
                    rgb(0x6e7b81).alpha(0.5),
                    1.,
                    Dash::Dot,
                )
            }
            for (n, h) in self.find.hits.iter().enumerate().filter(|h| h.1.page == i) {
                let now = self.find.now == Some(n);
                for q in &h.rects {
                    let q = map_rect(&m, *q);
                    c.fill(
                        q,
                        if now {
                            rgb(0xff8a00).alpha(0.5)
                        } else {
                            rgb(0xffd400).alpha(0.4)
                        },
                    )
                }
            }
            if let (Some(r), Some(t)) = (self.sel_range(i), self.page_text(i)) {
                for q in t.rects(r) {
                    if !self.gone(&page, q.center()) {
                        c.fill(map_rect(&m, q), rgb(0x2f7de1).alpha(0.3))
                    }
                }
            }
            match &self.gesture {
                Some(Gesture::Marquee { page, from, to, .. }) if *page == i => {
                    let q = map_rect(&m, span(*from, *to));
                    c.fill(q, accent.alpha(0.1));
                    c.stroke(q, accent, 1.)
                }
                Some(Gesture::Mark {
                    page,
                    from,
                    to,
                    kind,
                }) if *page == i && self.text_sel.is_none() && *kind == Kind::Highlight => c.fill(
                    map_rect(&m, span(*from, *to)),
                    self.props.highlight.alpha(0.4),
                ),
                Some(Gesture::Draw { page, pts }) if *page == i => c.with(m, |c| {
                    if let Ok(g) = gfx().build_path(&draw::smooth(pts)) {
                        c.geometry(
                            &g,
                            None,
                            Some((self.props.ink, self.props.ink_width, Dash::Solid)),
                        )
                    }
                }),
                Some(Gesture::Create {
                    page,
                    kind,
                    from,
                    to,
                }) if *page == i => {
                    let o = Arc::new(self.draft(*kind, *from, *to, ui.mods()));
                    c.with(m, |c| draw::Ready::new(&o, &mut |_| None).paint(c, false));
                    if matches!(kind, Kind::Whiteout | Kind::Link) {
                        c.round_dash(map_rect(&m, o.rect()), 0., accent, 1., Dash::Dash)
                    }
                }
                Some(Gesture::Move { page, guides, .. }) if *page == i => {
                    let v = page_view(&self.st.pages[i]);
                    for (vertical, at) in guides {
                        let (a, b) = if *vertical {
                            (pt(*at, v.y), pt(*at, v.bottom()))
                        } else {
                            (pt(v.x, *at), pt(v.right(), *at))
                        };
                        c.line(apply(&m, a), apply(&m, b), rgb(0xe0218a), 1.)
                    }
                }
                _ => {}
            }
            let _ = k;
        });
        // Fields tell their name, notes their text.
        if let (Some((s, _)), true) = (
            &page.src,
            self.gesture.is_none() && self.typing.is_none() && ui.over(r),
        ) {
            let at = self.to_page(i, ui.pos());
            if let Some((_, n)) = self.field_at(i, at).filter(|_| self.act == Act::Select) {
                let f = &s.fields[n];
                let o = hover(ui.id(("field", n)));
                ui.tooltip(&o, map_rect(&m, f.rect), &f.name)
            }
        }
        if self.gesture.is_none() && self.dialog.is_none() && ui.over(r) {
            let at = self.to_page(i, ui.pos());
            let o = page.objs.iter().rev().find(|o| o.hit(at, 0.)).cloned();
            if let Some(o) = o.filter(|o| matches!(o.kind, Kind::Note | Kind::Link)) {
                let s = if o.kind == Kind::Note {
                    o.text.clone()
                } else {
                    format!(
                        "{}\n{}",
                        o.url,
                        ui.tr("Ctrl+click opens the link.", "Ctrl+نقرة تفتح الرابط.")
                    )
                };
                let resp = hover(ui.id(("tip", o.id)));
                ui.tooltip(&resp, map_rect(&m, o.rect()), &s)
            }
        }
    }
    fn chrome(&mut self, ui: &mut Ui) {
        let accent = Theme::get(Tool::Qalam, false).accent;
        for id in &self.sel {
            let Some((i, o)) = self.st.page_of(*id) else {
                continue;
            };
            if o.kind.line() && self.sel.len() == 1 {
                continue;
            }
            let m = then(o.matrix(), self.mat(i));
            let c = [pt(0., 0.), pt(o.w, 0.), pt(o.w, o.h), pt(0., o.h)].map(|p| apply(&m, p));
            for n in 0..4 {
                ui.p.line(c[n], c[(n + 1) % 4], accent, 1.5)
            }
        }
        if self
            .gesture
            .as_ref()
            .is_some_and(|g| !matches!(g, Gesture::Grip { .. }))
        {
            return;
        }
        let grips = self.grips();
        if let (Some(t), Some((i, o))) = (
            grips.iter().find(|g| g.0 == Grip::Turn),
            self.sel.first().and_then(|id| self.st.page_of(*id)),
        ) {
            let top = apply(&then(o.matrix(), self.mat(i)), pt(o.w / 2., 0.));
            ui.p.line(top, t.1, accent, 1.)
        }
        for (g, p) in grips {
            let r = rect(p.x - 4.5, p.y - 4.5, 9., 9.);
            match g {
                Grip::Side(..) => {
                    ui.p.round(r, 2., Color::WHITE);
                    ui.p.round_stroke(r, 2., accent, 1.5)
                }
                _ => {
                    ui.p.ellipse(rect(p.x - 6., p.y - 6., 12., 12.), accent);
                    ui.p.ellipse(rect(p.x - 4.5, p.y - 4.5, 9., 9.), Color::WHITE)
                }
            }
        }
    }
    fn typing_paint(&mut self, ui: &mut Ui) {
        let Some((i, m, l, at, _)) = self.typing_box() else {
            return;
        };
        let accent = Theme::get(Tool::Qalam, false).accent;
        let field = self.field_of();
        let Some(t) = &self.typing else { return };
        let (sel, caret, color) = (
            t.edit.selection(),
            t.edit.caret + t.edit.compose.len(),
            match (&field, &t.what) {
                (Some((_, f)), _) => f.color,
                (_, What::Obj(id)) => self
                    .st
                    .page_of(*id)
                    .map_or(Color::BLACK, |x| x.1.style.color),
                _ => Color::BLACK,
            },
        );
        let edge = 1. / self.k();
        let (w, h) = match (&field, &t.what) {
            (Some((_, f)), _) => (f.rect.w, f.rect.h),
            (_, What::Obj(id)) => self.st.page_of(*id).map_or((0., 0.), |x| (x.1.w, x.1.h)),
            _ => (0., 0.),
        };
        let r = self.page_rect(i);
        let sel = self.masked(sel.start, false)..self.masked(sel.end, false);
        let caret = self.masked(caret.min(t.edit.text.len()), false)
            + (caret - caret.min(t.edit.text.len()));
        let painter = ui.p;
        painter.clip(r, |c| {
            c.with(m, |c| {
                let b = rect(0., 0., w, h);
                if field.is_some() {
                    c.fill(b, Color::WHITE)
                }
                c.stroke(
                    rect(
                        b.x - edge * 2.,
                        b.y - edge * 2.,
                        b.w + edge * 4.,
                        b.h + edge * 4.,
                    ),
                    accent.alpha(0.7),
                    edge,
                );
                for q in l.range_rects(sel) {
                    c.fill(q.offset(at.x, at.y), rgb(0x2f7de1).alpha(0.3))
                }
                c.text(&l, at, color);
                let q = l.caret(caret);
                let width = (1.5 * edge).max(0.4);
                c.fill(rect(at.x + q.x - width / 2., at.y + q.y, width, q.h), color)
            })
        })
    }
}
/// A resting pointer, for tooltips on things that are not controls.
fn hover(id: Id) -> Response {
    Response {
        id,
        hovered: true,
        held: false,
        clicked: false,
        double: false,
        right: false,
        focused: false,
    }
}
/// Objects whose proportions carry their look.
fn keeps_shape(k: Kind) -> bool {
    matches!(k, Kind::Image | Kind::Sign | Kind::Qr) || k.mark()
}
fn page_view(p: &Page) -> Rect {
    p.view()
}
fn snap(page: &Page, objs: &[Arc<Obj>], d: &mut Point, near: f32, guides: &mut Vec<(bool, f32)>) {
    let Some(b) = objs.iter().map(|o| o.bounds()).reduce(|a, b| a.union(&b)) else {
        return;
    };
    let v = page.view();
    let others: Vec<Rect> = std::iter::once(v)
        .chain(
            page.objs
                .iter()
                .filter(|o| !objs.iter().any(|x| x.id == o.id))
                .take(300)
                .map(|o| o.bounds()),
        )
        .collect();
    let best = |mine: [f32; 3], theirs: &dyn Fn(&Rect) -> [f32; 3]| {
        let mut m: Option<(f32, f32)> = None;
        for o in &others {
            for t in theirs(o) {
                for a in mine {
                    let x = t - a;
                    if x.abs() <= near && m.is_none_or(|m| x.abs() < m.0.abs()) {
                        m = Some((x, t))
                    }
                }
            }
        }
        m
    };
    let q = b.offset(d.x, d.y);
    if let Some((x, at)) = best([q.x, q.center().x, q.right()], &|r| {
        [r.x, r.center().x, r.right()]
    }) {
        d.x += x;
        guides.push((true, at))
    }
    if let Some((y, at)) = best([q.y, q.center().y, q.bottom()], &|r| {
        [r.y, r.center().y, r.bottom()]
    }) {
        d.y += y;
        guides.push((false, at))
    }
}
/// The object after dragging one of its handles to `at` (base space).
fn regrip(s: &Obj, g: Grip, at: Point, mods: Mods) -> Obj {
    let mut o = s.clone();
    match g {
        Grip::Turn => {
            let c = s.rect().center();
            let mut a = (at.y - c.y).atan2(at.x - c.x).to_degrees() + 90.;
            let step = if mods.shift { 15. } else { 90. };
            let near = (a / step).round() * step;
            if mods.shift || (a - near).abs() < 3. {
                a = near
            }
            o.rot = a.rem_euclid(360.)
        }
        Grip::End(n) => {
            let m = s.matrix();
            if let Some((a, b)) = s.ends() {
                let mut e = [apply(&m, a), apply(&m, b)];
                let fixed = e[1 - n];
                let mut to = at;
                if mods.shift {
                    let step = std::f32::consts::FRAC_PI_4;
                    let t = ((at.y - fixed.y).atan2(at.x - fixed.x) / step).round() * step;
                    let l = dist(at, fixed);
                    to = pt(fixed.x + l * t.cos(), fixed.y + l * t.sin())
                }
                e[n] = to;
                o.rot = 0.;
                o.set_paths(&[e.to_vec()])
            }
        }
        Grip::Side(gx, gy) => {
            let m = s.matrix();
            let q = apply(&invert(&m), at);
            let least = if s.kind == Kind::Text {
                s.style.size * 0.8
            } else {
                4.
            };
            let (mut l, mut t, mut r, mut b) = (0., 0., s.w, s.h);
            match gx {
                -1 => l = q.x.min(r - least),
                1 => r = q.x.max(l + least),
                _ => {}
            }
            match gy {
                -1 => t = q.y.min(b - least),
                1 => b = q.y.max(t + least),
                _ => {}
            }
            let corner = gx != 0 && gy != 0;
            if corner
                && (keeps_shape(s.kind) != mods.shift || s.kind == Kind::Text)
                && s.w > 0.
                && s.h > 0.
            {
                let f = ((r - l) / s.w).max((b - t) / s.h).max(least / s.w.max(s.h));
                let (w, h) = (s.w * f, s.h * f);
                if gx < 0 {
                    l = r - w
                } else {
                    r = l + w
                }
                if gy < 0 {
                    t = b - h
                } else {
                    b = t + h
                }
                if s.kind == Kind::Text {
                    o.style.size = (s.style.size * f).clamp(2., 500.)
                }
            }
            (o.w, o.h) = (r - l, b - t);
            if s.kind == Kind::Text {
                if !corner {
                    o.auto = false
                }
                let full = layout_height(&o);
                if gy < 0 {
                    t = b - full
                } else {
                    b = t + full
                }
                o.h = full
            }
            // The opposite edge keeps its place on a turned object too.
            let c = apply(&m, pt((l + r) / 2., (t + b) / 2.));
            o.x = c.x - o.w / 2.;
            o.y = c.y - o.h / 2.
        }
    }
    o
}
fn layout_height(o: &Obj) -> f32 {
    let w = (!o.auto).then_some(o.w.max(4.));
    draw::layout(&o.text, &o.style, o.rtl(), w)
        .height
        .max(o.style.size * o.style.line)
}
/// An editable family that looks like a font in the file.
fn family_for(f: &scan::Font, rtl: bool) -> String {
    let name = f.name.rsplit('+').next().unwrap_or("");
    let stem: String = name
        .split(['-', ','])
        .next()
        .unwrap_or("")
        .trim_end_matches("MT")
        .trim_end_matches("PS")
        .to_owned();
    // "NotoNaskhArabic" is installed as "Noto Naskh Arabic".
    let mut spaced = String::new();
    let mut low = false;
    for c in stem.chars() {
        if c.is_uppercase() && low {
            spaced.push(' ')
        }
        low = c.is_lowercase();
        spaced.push(c)
    }
    let key = stem.to_lowercase();
    let g = gfx();
    if !key.starts_with("helvetica")
        && !key.starts_with("arial")
        && !key.starts_with("times")
        && !key.starts_with("courier")
    {
        for n in [&stem, &spaced] {
            if !n.is_empty() && g.has_font(n) {
                return n.clone();
            }
        }
    }
    match (rtl, f.mono, f.serif) {
        (true, _, true) => "Noto Naskh Arabic",
        (true, ..) => {
            if key.contains("naskh") || key.contains("traditional") || key.contains("times") {
                "Noto Naskh Arabic"
            } else {
                "Noto Sans Arabic"
            }
        }
        (_, true, _) => "Cousine",
        (_, _, true) => "Tinos",
        _ => "Arimo",
    }
    .into()
}
#[cfg(test)]
impl Qalam {
    /// Window position of a spot on a page, for tests.
    pub fn field_now(&self) -> Option<(usize, usize)> {
        match &self.typing.as_ref()?.what {
            What::Field(_, i) => self.field_of().map(|f| (f.0, *i)),
            _ => None,
        }
    }
    pub fn on_screen(&self, page: usize, p: Point) -> Point {
        apply(&self.mat(page), p)
    }
}
