//! Paints slides. The same code draws the stage, thumbnails, the show, print pages and PNG files.
use crate::body::BodyLayout;
use crate::model::*;
use crate::{layouts, shapes};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use warraq_chart as chart;
use warraq_ui::gfx::{
    gfx, rotate, scale, then, translate, Dash, Gradient, Image, Matrix3x2, Painter,
};
use warraq_ui::text::{Align, Para, Style, TextLayout};
use warraq_ui::theme::{pt, rect, Color, Point, Rect};

/// Pictures larger than this are decoded on a worker so a frame never waits for them.
const ASYNC_BYTES: usize = 120_000;
const MAX_SIDE: u32 = 3000;
struct Entry {
    obj: Arc<Obj>,
    master: usize,
    number: String,
    bodies: Vec<Option<Rc<BodyLayout>>>,
    plan: Option<Rc<chart::Plan>>,
    used: u32,
}
enum Pic {
    Waiting,
    Ready(Option<Image>),
}
/// Layouts and decoded pictures shared by all views of a deck.
#[derive(Default)]
pub struct Cache {
    entries: HashMap<usize, Entry>,
    pics: HashMap<usize, (Arc<Media>, Pic, u32)>,
    /// Pictures a worker should decode next.
    pub wanted: Vec<Arc<Media>>,
    /// Decode everything at once, for printing and export.
    pub wait: bool,
    frame: u32,
    /// Masters and direction the cached layouts belong to.
    base: (Vec<Arc<Master>>, bool),
}
/// A decoded picture on its way back from a worker.
pub struct Decoded {
    pub key: usize,
    pub image: Option<(u32, u32, Vec<u8>)>,
}
pub fn decode_job(m: Arc<Media>) -> Decoded {
    let key = Arc::as_ptr(&m) as usize;
    let image = Image::decode(&m.bytes, MAX_SIDE).map(|i| {
        let (w, h) = i.size();
        (w as u32, h as u32, i.pixels().to_vec())
    });
    Decoded { key, image }
}
fn key<T>(a: &Arc<T>) -> usize {
    Arc::as_ptr(a) as *const u8 as usize
}
impl Cache {
    /// Forgets what the last frames did not use.
    pub fn tick(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        if self.frame.is_multiple_of(128) {
            let now = self.frame;
            self.entries.retain(|_, e| now.wrapping_sub(e.used) < 256);
            self.pics
                .retain(|_, e| now.wrapping_sub(e.2) < 1024 || matches!(e.1, Pic::Waiting))
        }
    }
    /// Drops layouts made with other colours, fonts or direction.
    pub fn sync(&mut self, d: &Deck) {
        let same = self.base.1 == d.rtl
            && self.base.0.len() == d.masters.len()
            && self
                .base
                .0
                .iter()
                .zip(&d.masters)
                .all(|(a, b)| Arc::ptr_eq(a, b));
        if !same {
            self.entries.clear();
            self.base = (d.masters.clone(), d.rtl)
        }
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.pics.retain(|_, e| matches!(e.1, Pic::Waiting))
    }
    pub fn decoded(&mut self, d: Decoded) {
        if let Some(e) = self.pics.get_mut(&d.key) {
            e.1 = Pic::Ready(d.image.map(|(w, h, px)| Image::from_bgra(w, h, px)))
        }
    }
    /// None while a worker decodes it. The inner None means the format cannot be shown.
    pub fn image(&mut self, m: &Arc<Media>) -> Option<Option<Image>> {
        let (now, wait) = (self.frame, self.wait);
        let e = self.pics.entry(key(m)).or_insert_with(|| {
            let p = if wait || m.bytes.len() < ASYNC_BYTES {
                Pic::Ready(Image::decode(&m.bytes, MAX_SIDE))
            } else {
                self.wanted.push(m.clone());
                Pic::Waiting
            };
            (m.clone(), p, now)
        });
        if wait && matches!(e.1, Pic::Waiting) {
            e.1 = Pic::Ready(Image::decode(&m.bytes, MAX_SIDE))
        }
        e.2 = now;
        match &e.1 {
            Pic::Waiting => None,
            Pic::Ready(i) => Some(i.clone()),
        }
    }
    fn entry(&mut self, o: &Arc<Obj>, master: usize, number: &str) -> &mut Entry {
        let used = self.frame;
        let e = self.entries.entry(key(o)).or_insert_with(|| Entry {
            obj: o.clone(),
            master,
            number: number.into(),
            bodies: vec![],
            plan: None,
            used,
        });
        debug_assert!(Arc::ptr_eq(&e.obj, o));
        if e.master != master || e.number != number {
            e.bodies.clear();
            e.plan = None;
            e.master = master;
            e.number = number.into()
        }
        e.used = used;
        e
    }
    /// Text layout of a shape, or of one table cell.
    pub fn body(
        &mut self,
        o: &Arc<Obj>,
        cell: Option<(usize, usize)>,
        ctx: &Ctx,
        number: &str,
    ) -> Option<Rc<BodyLayout>> {
        let e = self.entry(o, ctx.pal as *const Palette as usize, number);
        let (i, b, r) = match (&o.kind, cell) {
            (Kind::Shape(s), _) => {
                let r = text_rect(o);
                (0, &s.body, r)
            }
            (Kind::Table(t), Some((i, j))) => {
                let c = t.rows.get(i)?.cells.get(j)?;
                (i * t.cols.len() + j, &c.body, t.cell_rect(i, j))
            }
            _ => return None,
        };
        if e.bodies.len() <= i {
            e.bodies.resize(i + 1, None)
        }
        if e.bodies[i].is_none() {
            let styled;
            let b = match &o.kind {
                Kind::Table(t) => {
                    styled = table_body(t, cell.unwrap_or_default().0, b);
                    &styled
                }
                _ => b,
            };
            let n = (!number.is_empty()).then_some(number);
            e.bodies[i] = Some(Rc::new(BodyLayout::new(b, ctx.pal, r.w, r.h, ctx.rtl, n)))
        }
        e.bodies[i].clone()
    }
}
/// Header cells take the table look's ink and weight unless the text has its own.
fn table_body(t: &Table, row: usize, b: &Body) -> Body {
    let mut b = b.clone();
    let l = &t.look;
    let head = t.header && row == 0;
    let ink = if head { l.header_ink.or(l.ink) } else { l.ink };
    for p in &mut b.flow.paras {
        for r in &mut p.runs {
            if let (Some(c), Some(true)) = (ink, r.1.color.map(|c| c == slot(INK))) {
                r.1.color = Some(c)
            }
            if head && l.header_bold && r.1.weight == 400 {
                r.1.weight = 700
            }
        }
    }
    b
}
/// Frame of a shape's text relative to the object's corner. Round shapes keep text inside.
pub fn text_rect(o: &Obj) -> Rect {
    let (w, h) = (o.r.w, o.r.h);
    let Kind::Shape(s) = &o.kind else {
        return rect(0., 0., w, h);
    };
    if s.path.is_some() {
        return rect(0., 0., w, h);
    }
    let f = |x: f32, y: f32| rect(w * x, h * y, w * (1. - 2. * x), h * (1. - 2. * y));
    match &*s.geom {
        "ellipse" | "donut" | "cloud" | "flowChartConnector" => f(0.146, 0.146),
        "diamond" | "flowChartDecision" => f(0.25, 0.25),
        "triangle" => rect(w * 0.25, h * 0.5, w * 0.5, h * 0.5),
        "rtTriangle" => rect(w * 0.083, h * 0.583, w * 0.5, h * 0.333),
        "hexagon" | "pentagon" | "octagon" => f(0.12, 0.12),
        "heart" => rect(w * 0.17, h * 0.2, w * 0.66, h * 0.45),
        g if g.starts_with("star") => f(0.25, 0.28),
        "wedgeRoundRectCallout" => rect(0., 0., w, h * 0.8),
        "rightArrow" => rect(0., h * 0.3, w * 0.8, h * 0.4),
        "leftArrow" => rect(w * 0.2, h * 0.3, w * 0.8, h * 0.4),
        _ => rect(0., 0., w, h),
    }
}
/// What stays the same for every object of a slide.
pub struct Ctx<'a> {
    pub deck: &'a Deck,
    pub pal: &'a Palette,
    pub rtl: bool,
    /// Show hints for empty placeholders.
    pub edit: bool,
    pub ar: bool,
    /// Object whose text is being edited: no hint, and number fields show their text.
    pub typing: Option<u32>,
    pub number: String,
}
impl<'a> Ctx<'a> {
    pub fn new(deck: &'a Deck, slide: &'a Slide, index: usize, edit: bool, ar: bool) -> Ctx<'a> {
        Ctx {
            deck,
            pal: deck.pal(slide),
            rtl: deck.rtl,
            edit,
            ar,
            typing: None,
            number: warraq_ui::ui::digits(index + 1, deck.rtl),
        }
    }
}
fn fill_of(f: &Fill, pal: &Palette) -> Option<Gradient> {
    match f {
        Fill::Gradient(g) => Some(Gradient {
            stops: g.stops.iter().map(|s| (s.0, pal.color(s.1))).collect(),
            angle: g.angle,
        }),
        _ => None,
    }
}
pub fn paint_fill(p: &Painter, r: Rect, f: &Fill, pal: &Palette, c: &mut Cache) {
    match f {
        Fill::None => {}
        Fill::Solid(x) => p.fill(r, pal.color(*x)),
        Fill::Gradient(_) => {
            if let Some(g) = fill_of(f, pal) {
                p.fill_gradient(r, &g, None)
            }
        }
        Fill::Picture(m) => {
            if let Some(Some(i)) = c.image(m) {
                let (w, h) = i.size();
                let k = cover_crop(w, h, r.w, r.h);
                let src = rect(
                    k[0] * w,
                    k[1] * h,
                    (1. - k[0] - k[2]) * w,
                    (1. - k[1] - k[3]) * h,
                );
                p.image_part(&i, r, Some(src), 1.)
            }
        }
    }
}
/// Paints a whole slide with its corner at 0, 0 in points.
pub fn slide(p: &Painter, cx: &Ctx, s: &Slide, index: usize, c: &mut Cache) {
    let d = cx.deck;
    let page = rect(0., 0., d.w, d.h);
    p.fill(page, cx.pal.colors[0]);
    paint_fill(p, page, d.background(s), cx.pal, c);
    let (l, m) = (d.layout(s), d.master(s));
    if l.show_master && !s.plain {
        if let Some(r) = d.deco_rect(m.deco) {
            p.fill(r, cx.pal.color(slot(ACCENT)))
        }
        for o in m.objs.iter().filter(|o| o.ph.is_none()) {
            object(p, cx, o, c)
        }
    }
    for o in l.objs.iter().filter(|o| o.ph.is_none() && !s.plain) {
        object(p, cx, o, c)
    }
    for o in &s.objs {
        object(p, cx, o, c)
    }
    footer(p, cx, index);
}
/// Frames of the footer text and the slide number.
pub fn footer_rects(d: &Deck) -> (Rect, Rect) {
    let m = (d.w * 0.0667).round();
    let bar = rect(m, d.h - 38., d.w - 2. * m, 24.);
    let (text, rest) = bar.start((bar.w - 130.).min(520.), d.rtl);
    (text, rest.end(120., d.rtl).0)
}
fn footer(p: &Painter, cx: &Ctx, index: usize) {
    let f = &cx.deck.footer;
    if index == 0 && !f.first {
        return;
    }
    let (a, b) = footer_rects(cx.deck);
    let ink = cx.pal.color(slot(MUTED));
    let put = |r: Rect, s: &str, align| {
        let r = r.inset(INSETS[0], 0.);
        let l = TextLayout::plain(
            s,
            &Style {
                family: cx.pal.body.clone(),
                ..Style::new("", 12.)
            },
            &Para {
                width: r.w,
                align,
                rtl: cx.rtl,
                ellipsis: true,
                ..Default::default()
            },
        );
        p.text(&l, pt(r.x, r.y + (r.h - l.height) / 2.), ink)
    };
    if !f.text.is_empty() {
        put(a, &f.text, Align::Start)
    }
    if f.numbers {
        put(b, &cx.number, Align::End)
    }
}
fn flip(o: &Obj) -> Matrix3x2 {
    let c = o.r.center();
    let s = |f: bool| if f { -1. } else { 1. };
    then(
        then(translate(-c.x, -c.y), scale(s(o.flip_h), s(o.flip_v))),
        translate(c.x, c.y),
    )
}
/// Soft shadow under any outline.
fn cast(p: &Painter, d: &str) {
    p.with(translate(0., 3.), |p| {
        for i in 0..5 {
            let c = Color::BLACK.alpha(0.055);
            p.path(d, Some(c), Some((c, i as f32 * 2., Dash::Solid)))
        }
    })
}
pub fn object(p: &Painter, cx: &Ctx, o: &Arc<Obj>, c: &mut Cache) {
    if o.hidden {
        return;
    }
    if o.rot != 0. {
        p.with(rotate(o.rot, o.r.center()), |p| upright(p, cx, o, c))
    } else {
        upright(p, cx, o, c)
    }
}
fn upright(p: &Painter, cx: &Ctx, o: &Arc<Obj>, c: &mut Cache) {
    let (r, pal) = (o.r, cx.pal);
    let at = translate(r.x, r.y);
    match &o.kind {
        Kind::Shape(s) => {
            let empty = o.is_empty_ph();
            if empty && !cx.edit {
                return;
            }
            let line = s
                .line
                .filter(|l| l.width > 0.)
                .map(|l| (pal.color(l.color), l.width, l.dash));
            if s.fill != Fill::None || line.is_some() {
                let d = match &s.path {
                    Some(f) => shapes::freeform(f, r.w, r.h),
                    None => shapes::path(&s.geom, r.w, r.h, s.adj).0,
                };
                let g = gfx().path(&d);
                let m = then(at, flip(o));
                p.with(m, |p| {
                    if o.shadow && s.fill != Fill::None {
                        cast(p, &d)
                    }
                    let b = rect(0., 0., r.w, r.h);
                    match &s.fill {
                        Fill::Solid(x) => p.geometry(&g, Some(pal.color(*x)), None),
                        Fill::Gradient(_) => {
                            if let Some(x) = fill_of(&s.fill, pal) {
                                p.fill_gradient(b, &x, Some(&g))
                            }
                        }
                        Fill::Picture(_) => {
                            p.group(1., Some(&g), |p| paint_fill(p, b, &s.fill, pal, c))
                        }
                        Fill::None => {}
                    }
                    if line.is_some() {
                        p.geometry(&g, None, line)
                    }
                });
            }
            if empty {
                if cx.typing != Some(o.id) {
                    hint(p, cx, o, s)
                }
                return;
            }
            if s.body.flow.is_empty() {
                return;
            }
            let n = if cx.typing == Some(o.id) {
                ""
            } else {
                &cx.number
            };
            if let Some(b) = c.body(o, None, cx, n) {
                let t = text_rect(o);
                let ink = pal.color(slot(INK));
                let go = |p: &Painter| b.paint(p, pt(r.x + t.x, r.y + t.y), ink);
                if o.flip_v {
                    p.with(rotate(180., r.center()), go)
                } else {
                    go(p)
                }
            }
        }
        Kind::Picture(x) => p.with(flip(o), |p| picture(p, cx, o, x, c)),
        Kind::Wire(w) => p.with(then(at, flip(o)), |p| wire(p, r.w, r.h, w, pal)),
        Kind::Table(t) => table(p, cx, o, t, c),
        Kind::Chart(ch) => {
            // Small charts are laid out larger and scaled, so labels stay in proportion.
            let k = (r.w / 280.).min(r.h / 200.).clamp(0.05, 1.);
            let look = chart_look(cx);
            let e = c.entry(o, pal as *const Palette as usize, "");
            let plan = e
                .plan
                .get_or_insert_with(|| {
                    Rc::new(chart::Plan::new(&themed(ch, pal), r.w / k, r.h / k, &look))
                })
                .clone();
            p.with(then(scale(k, k), at), |p| plan.paint(p, pt(0., 0.)))
        }
        Kind::Group(v) => p.with(flip(o), |p| {
            for x in v {
                object(p, cx, x, c)
            }
        }),
        Kind::Other { label, preview } => {
            if let Some(Some(i)) = preview.as_ref().and_then(|m| c.image(m)) {
                return p.image(&i, r);
            }
            if !cx.edit {
                return;
            }
            let ink = pal.color(slot(MUTED));
            p.round_dash(r, 4., ink.alpha(0.6), 1.2, Dash::Dash);
            centred(p, r, label, 14., ink, cx.ar)
        }
    }
}
/// Unset series colours follow the theme accents, as PowerPoint draws them.
pub fn themed(c: &chart::Chart, pal: &Palette) -> chart::Chart {
    let mut c = c.clone();
    let accent = |i: usize| pal.colors[ACCENT as usize + i % 6];
    let n = c.len();
    if c.kind.round() {
        c.points.resize(n.max(c.points.len()), None);
        for (i, x) in c.points.iter_mut().enumerate() {
            x.get_or_insert(accent(i));
        }
    }
    for (i, s) in c.series.iter_mut().enumerate() {
        s.color.get_or_insert(accent(i));
    }
    c
}
pub fn chart_look(cx: &Ctx) -> chart::Look {
    let c = |x| cx.pal.color(x);
    let (bg, ink) = (c(slot(BG)), c(slot(INK)));
    chart::Look {
        text: ink,
        muted: c(slot(MUTED)),
        grid: bg.mix(ink, 0.15),
        background: None,
        family: cx.pal.body.clone(),
        size: 13.,
        arabic: cx.rtl,
        arabic_digits: false,
    }
}
fn centred(p: &Painter, r: Rect, s: &str, size: f32, c: Color, rtl: bool) {
    let l = TextLayout::plain(
        s,
        &Style::ui(size, 400),
        &Para {
            width: r.w.max(1.),
            align: Align::Center,
            rtl,
            wrap: true,
            ..Default::default()
        },
    );
    p.text(&l, pt(r.x, r.y + (r.h - l.height) / 2.), c)
}
fn hint(p: &Painter, cx: &Ctx, o: &Obj, s: &Shape) {
    let ink = cx.pal.color(slot(MUTED)).alpha(0.75);
    p.round_dash(o.r, 3., ink.alpha(0.45), 1., Dash::Dash);
    let role = o.ph.as_ref().map_or(PhRole::Body, |p| p.role);
    let text = layouts::hint(role, cx.deck.rtl);
    if role == PhRole::Picture {
        let k = (o.r.w.min(o.r.h) * 0.16).clamp(12., 44.);
        let c = o.r.center();
        p.icon(
            "image",
            rect(c.x - k, c.y - k * 1.3, 2. * k, 2. * k),
            k,
            ink,
        );
        let r = rect(o.r.x, c.y + k * 0.4, o.r.w, 30.);
        return centred(p, r, text, 18., ink, cx.deck.rtl);
    }
    let mut b = s.body.clone();
    let st = b.flow.paras[0].runs[0].1.clone();
    let mut f = b.flow.paras[0].fmt;
    f.bullet = Bullet::None;
    f.margin = None;
    f.rtl = f.rtl.or(Some(cx.deck.rtl));
    b.flow = Body::new(
        text,
        Style {
            color: Some(ink),
            ..st
        },
        f,
    )
    .flow;
    BodyLayout::new(&b, cx.pal, o.r.w, o.r.h, cx.rtl, None).paint(p, pt(o.r.x, o.r.y), ink)
}
fn picture(p: &Painter, cx: &Ctx, o: &Obj, x: &Picture, c: &mut Cache) {
    let r = o.r;
    let geom = match x.mask {
        Mask::Rect => None,
        Mask::Ellipse => Some(shapes::path("ellipse", r.w, r.h, None).0),
        Mask::Round => Some(shapes::path("roundRect", r.w, r.h, Some(0.1)).0),
    };
    let at = translate(r.x, r.y);
    let outline = geom
        .clone()
        .unwrap_or_else(|| shapes::path("rect", r.w, r.h, None).0);
    if o.shadow {
        p.with(at, |p| cast(p, &outline))
    }
    let img = x.media.as_ref().map(|m| c.image(m));
    p.with(at, |p| match img {
        Some(Some(Some(i))) => {
            let (w, h) = i.size();
            let k = x.crop;
            // Negative crop leaves room around the picture.
            let (sw, sh) = ((1. - k[0] - k[2]).max(0.001), (1. - k[1] - k[3]).max(0.001));
            let lo = |v: f32| v.clamp(0., 1.);
            let (x0, x1) = (lo(k[0]), lo(1. - k[2]));
            let (y0, y1) = (lo(k[1]), lo(1. - k[3]));
            let dest = rect(
                (x0 - k[0]) / sw * r.w,
                (y0 - k[1]) / sh * r.h,
                (x1 - x0) / sw * r.w,
                (y1 - y0) / sh * r.h,
            );
            let src = rect(x0 * w, y0 * h, (x1 - x0) * w, (y1 - y0) * h);
            if dest.w <= 0. || dest.h <= 0. {
                return;
            }
            match &geom {
                Some(g) => p.group(1., Some(&gfx().path(g)), |p| {
                    p.image_part(&i, dest, Some(src), o.opacity)
                }),
                None => p.image_part(&i, dest, Some(src), o.opacity),
            }
        }
        missing => {
            let ink = cx.pal.color(slot(MUTED));
            p.fill(rect(0., 0., r.w, r.h), ink.alpha(0.12));
            if cx.edit && !matches!(missing, Some(None)) {
                let s = if cx.ar {
                    "لا يمكن عرض هذه الصورة"
                } else {
                    "This picture cannot be shown"
                };
                centred(p, rect(0., 0., r.w, r.h), s, 13., ink, cx.ar)
            }
        }
    });
    if let Some(l) = x.line {
        p.with(at, |p| {
            p.path(
                &outline,
                None,
                Some((cx.pal.color(l.color), l.width, l.dash)),
            )
        })
    }
}
/// Points of a line in its unflipped frame. Curves are flattened.
pub fn wire_points(w: f32, h: f32, route: Route) -> Vec<Point> {
    match route {
        Route::Straight => vec![pt(0., 0.), pt(w, h)],
        Route::Elbow => vec![pt(0., 0.), pt(w / 2., 0.), pt(w / 2., h), pt(w, h)],
        Route::Curve => (0..=24)
            .map(|i| {
                let t = i as f32 / 24.;
                let u = 1. - t;
                let (b, c) = (3. * u * u * t, 3. * u * t * t);
                pt(b * w / 2. + c * w / 2. + t * t * t * w, (c + t * t * t) * h)
            })
            .collect(),
    }
}
fn wire(p: &Painter, w: f32, h: f32, x: &Wire, pal: &Palette) {
    let v = wire_points(w, h, x.route);
    let c = pal.color(x.line.color);
    let n = v.len();
    let size = x.line.width * 3. + 3.;
    let dir = |a: Point, b: Point| {
        let l = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt().max(1e-3);
        pt((a.x - b.x) / l, (a.y - b.y) / l)
    };
    let mut line = v.clone();
    let ends = [
        (x.start, v[0], if n > 8 { v[3] } else { v[1] }, 0),
        (
            x.end,
            v[n - 1],
            if n > 8 { v[n - 4] } else { v[n - 2] },
            n - 1,
        ),
    ];
    for (tip, at, from, i) in ends {
        let d = dir(at, from);
        match tip {
            Tip::None => {}
            Tip::Arrow => {
                let b = pt(at.x - d.x * size, at.y - d.y * size);
                let k = size * 0.5;
                p.path(
                    &format!(
                        "M{} {}L{} {}L{} {}Z",
                        at.x,
                        at.y,
                        b.x - d.y * k,
                        b.y + d.x * k,
                        b.x + d.y * k,
                        b.y - d.x * k
                    ),
                    Some(c),
                    None,
                );
                // The line stops inside the arrow head so its square end stays hidden.
                line[i] = pt(at.x - d.x * size * 0.7, at.y - d.y * size * 0.7);
            }
            Tip::Dot => {
                let k = x.line.width * 1.4 + 1.;
                p.ellipse(rect(at.x - k, at.y - k, 2. * k, 2. * k), c)
            }
        }
    }
    let d = if x.route == Route::Curve && x.start != Tip::Arrow && x.end != Tip::Arrow {
        format!("M0 0C{0} 0 {0} {h} {w} {h}", w / 2.)
    } else {
        let mut s = String::new();
        for (i, q) in line.iter().enumerate() {
            s += &format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, q.x, q.y)
        }
        s
    };
    p.path(&d, None, Some((c, x.line.width, x.line.dash)))
}
fn table(p: &Painter, cx: &Ctx, o: &Arc<Obj>, t: &Table, c: &mut Cache) {
    let (r, pal) = (o.r, cx.pal);
    let cells: Vec<(usize, usize, Rect)> = (0..t.rows.len())
        .flat_map(|i| (0..t.cols.len()).map(move |j| (i, j)))
        .filter(|&(i, j)| !t.rows[i].cells[j].merged)
        .map(|(i, j)| (i, j, t.cell_rect(i, j).offset(r.x, r.y)))
        .collect();
    for &(i, j, q) in &cells {
        paint_fill(p, q, &t.cell_fill(i, j), pal, c)
    }
    let ink = pal.color(slot(INK));
    for &(i, j, q) in &cells {
        let cell = &t.rows[i].cells[j];
        for (e, edge) in cell.edges.iter().enumerate() {
            let Some(l) = edge.unwrap_or(t.look.line).filter(|l| l.width > 0.) else {
                continue;
            };
            let e = if t.rtl { [2, 1, 0, 3][e] } else { e };
            let (a, b) = match e {
                0 => (pt(q.x, q.y), pt(q.x, q.bottom())),
                1 => (pt(q.x, q.y), pt(q.right(), q.y)),
                2 => (pt(q.right(), q.y), pt(q.right(), q.bottom())),
                _ => (pt(q.x, q.bottom()), pt(q.right(), q.bottom())),
            };
            p.line_dash(a, b, pal.color(l.color), l.width, l.dash)
        }
        if cell.body.flow.is_empty() {
            continue;
        }
        if let Some(b) = c.body(o, Some((i, j)), cx, &cx.number) {
            b.paint(p, pt(q.x, q.y), ink)
        }
    }
}
/// Row heights and growing boxes follow their text after an edit.
pub fn settle(o: &mut Obj, pal: &Palette, rtl: bool) {
    let r = o.r;
    match &mut o.kind {
        Kind::Shape(s) if s.body.fit == Fit::Grow => {
            let mut b = s.body.clone();
            b.fit = Fit::None;
            let n = BodyLayout::new(&b, pal, r.w, r.h, rtl, None);
            let i = b.inset;
            if b.vert == 0 {
                let h = n.height + i[1] + i[3];
                // Shapes only grow; plain text boxes follow the text both ways.
                if s.text_box || h > r.h {
                    let d = h - r.h;
                    o.r.h = h;
                    match b.anchor {
                        Anchor::Top => {}
                        Anchor::Middle => o.r.y -= d / 2.,
                        Anchor::Bottom => o.r.y -= d,
                    }
                }
                if !b.wrap {
                    let w = n.width + i[0] + i[2];
                    o.r.w = w
                }
            }
        }
        Kind::Table(t) => {
            for i in 0..t.rows.len() {
                let mut need = 0f32;
                for j in 0..t.cols.len() {
                    let c = &t.rows[i].cells[j];
                    if c.merged || c.rows > 1 {
                        continue;
                    }
                    let q = t.cell_rect(i, j);
                    let b = table_body(t, i, &c.body);
                    let l = BodyLayout::new(&b, pal, q.w, q.h, rtl, None);
                    need = need.max(l.height + b.inset[1] + b.inset[3])
                }
                t.rows[i].h = t.rows[i].h.max(need)
            }
            o.r.h = t.height()
        }
        Kind::Group(v) => v
            .iter_mut()
            .for_each(|c| settle(Arc::make_mut(c), pal, rtl)),
        _ => {}
    }
}
/// PNG or thumbnail pixels of one slide.
pub fn pixels(
    deck: &Deck,
    index: usize,
    width: f32,
    edit: bool,
    ar: bool,
    c: &mut Cache,
) -> Option<(u32, u32, Vec<u8>)> {
    let s = deck.slides.get(index)?;
    let k = width / deck.w;
    let cx = Ctx::new(deck, s, index, edit, ar);
    gfx()
        .render(width, (deck.h * k).max(1.), 1., |p| {
            p.with(scale(k, k), |p| slide(p, &cx, s, index, c))
        })
        .ok()
}
