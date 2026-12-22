//! Document state: pages, the objects placed on them and the geometry shared by screen and file.
//!
//! Coordinates are points in a page's base space: the page as the source file displays it,
//! origin at the top left, y down. `Page::rot` and `Page::crop` are applied on top of that.
use crate::read::Source;
use lopdf::ObjectId;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use warraq_ui::{
    gfx::{rotate, scale, then, translate, Matrix3x2},
    text::Align,
    theme::*,
};

pub const A4: (f32, f32) = (595.28, 841.89);

pub fn uid() -> u64 {
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}
/// The whole document. Cloning copies a few pointers, so undo keeps snapshots.
#[derive(Clone)]
pub struct State {
    pub pages: Arc<Vec<Arc<Page>>>,
    /// Changed form values by source file and field object.
    pub forms: Arc<BTreeMap<(u64, ObjectId), String>>,
    pub rev: u64,
}
#[derive(Clone)]
pub struct Page {
    pub id: u64,
    /// Source file and page index in it. `None` is a blank page.
    pub src: Option<(Arc<Source>, usize)>,
    pub w: f32,
    pub h: f32,
    /// Extra clockwise rotation.
    pub rot: i32,
    pub crop: Option<Rect>,
    /// Back to front.
    pub objs: Vec<Arc<Obj>>,
    /// Annotations of the source page that are no longer shown as they were.
    pub strip: Vec<ObjectId>,
}
impl Page {
    pub fn blank(w: f32, h: f32) -> Page {
        Page {
            id: uid(),
            src: None,
            w,
            h,
            rot: 0,
            crop: None,
            objs: vec![],
            strip: vec![],
        }
    }
    pub fn view(&self) -> Rect {
        self.crop.unwrap_or(rect(0., 0., self.w, self.h))
    }
    /// Size on screen at 100%, in points.
    pub fn size(&self) -> (f32, f32) {
        let v = self.view();
        if self.rot % 180 == 0 {
            (v.w, v.h)
        } else {
            (v.h, v.w)
        }
    }
    /// Base space to a page drawn at `at` with `k` units per point.
    pub fn matrix(&self, at: Point, k: f32) -> Matrix3x2 {
        let v = self.view();
        let (w, h) = self.size();
        let m = then(
            translate(-v.x - v.w / 2., -v.y - v.h / 2.),
            rotate(self.rot as f32, pt(0., 0.)),
        );
        let m = then(m, translate(w / 2., h / 2.));
        then(then(m, scale(k, k)), translate(at.x, at.y))
    }
    pub fn obj(&self, id: u64) -> Option<&Arc<Obj>> {
        self.objs.iter().find(|o| o.id == id)
    }
}
pub fn apply(m: &Matrix3x2, p: Point) -> Point {
    pt(
        p.x * m.M11 + p.y * m.M21 + m.M31,
        p.x * m.M12 + p.y * m.M22 + m.M32,
    )
}
pub fn invert(m: &Matrix3x2) -> Matrix3x2 {
    let d = m.M11 * m.M22 - m.M12 * m.M21;
    let d = if d.abs() < 1e-12 { 1e-12 } else { d };
    Matrix3x2 {
        M11: m.M22 / d,
        M12: -m.M12 / d,
        M21: -m.M21 / d,
        M22: m.M11 / d,
        M31: (m.M21 * m.M32 - m.M22 * m.M31) / d,
        M32: (m.M12 * m.M31 - m.M11 * m.M32) / d,
    }
}
/// Bounding box of a transformed rectangle.
pub fn map_rect(m: &Matrix3x2, r: Rect) -> Rect {
    bounds(&[
        apply(m, pt(r.x, r.y)),
        apply(m, pt(r.right(), r.y)),
        apply(m, pt(r.right(), r.bottom())),
        apply(m, pt(r.x, r.bottom())),
    ])
}
pub fn bounds(p: &[Point]) -> Rect {
    let (mut a, mut b) = (pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN));
    for q in p {
        a = pt(a.x.min(q.x), a.y.min(q.y));
        b = pt(b.x.max(q.x), b.y.max(q.y));
    }
    if p.is_empty() {
        return Rect::default();
    }
    rect(a.x, a.y, b.x - a.x, b.y - a.y)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Text,
    Ink,
    Rect,
    Ellipse,
    Triangle,
    Line,
    Arrow,
    Highlight,
    Underline,
    Strike,
    Check,
    Cross,
    Dot,
    Dash,
    Image,
    /// Vector signature. `paths` holds drawn strokes, `d` outlines of typed text.
    Sign,
    Link,
    Note,
    Whiteout,
    Redact,
    Qr,
}
impl Kind {
    pub fn markup(self) -> bool {
        matches!(self, Kind::Highlight | Kind::Underline | Kind::Strike)
    }
    pub fn shape(self) -> bool {
        matches!(self, Kind::Rect | Kind::Ellipse | Kind::Triangle)
    }
    pub fn line(self) -> bool {
        matches!(self, Kind::Line | Kind::Arrow)
    }
    pub fn mark(self) -> bool {
        matches!(self, Kind::Check | Kind::Cross | Kind::Dot | Kind::Dash)
    }
    /// Typing goes into these.
    pub fn typed(self) -> bool {
        self == Kind::Text || self.shape()
    }
    pub fn stroked(self) -> bool {
        self.shape() || self.line() || matches!(self, Kind::Ink | Kind::Sign)
    }
    pub fn rotates(self) -> bool {
        !self.markup() && !self.line() && !matches!(self, Kind::Note | Kind::Link | Kind::Redact)
    }
    pub fn resizes(self) -> bool {
        !self.markup() && self != Kind::Note
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub family: Arc<str>,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Color,
    pub align: Align,
    /// `None` follows the first strong letter.
    pub rtl: Option<bool>,
    pub line: f32,
}
impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            family: "Arimo".into(),
            size: 14.,
            bold: false,
            italic: false,
            underline: false,
            color: Color::BLACK,
            align: Align::Start,
            rtl: None,
            line: 1.25,
        }
    }
}
/// Picture data as it goes into the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub bytes: Vec<u8>,
    pub jpeg: bool,
    pub w: u32,
    pub h: u32,
}
/// Page text that this object replaces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Replaces {
    pub regions: Vec<Rect2>,
    /// Drawn behind when the original cannot be removed.
    pub cover: Color,
    /// The original stays in the file under the cover.
    pub covered: bool,
    pub original: String,
}
/// Serializable rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect2(pub f32, pub f32, pub f32, pub f32);
impl From<Rect> for Rect2 {
    fn from(r: Rect) -> Self {
        Rect2(r.x, r.y, r.w, r.h)
    }
}
impl From<Rect2> for Rect {
    fn from(r: Rect2) -> Self {
        rect(r.0, r.1, r.2, r.3)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Obj {
    #[serde(skip)]
    pub id: u64,
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub rot: f32,
    pub color: Color,
    #[serde(default)]
    pub fill: Option<Color>,
    #[serde(default)]
    pub width: f32,
    pub opacity: f32,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
    /// The text box grows with its text instead of wrapping.
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub url: String,
    /// Strokes or line ends, relative to the box (0..1).
    #[serde(default)]
    pub paths: Vec<Vec<(f32, f32)>>,
    /// SVG outline of typed signatures in a unit box.
    #[serde(default)]
    pub d: String,
    /// Marked areas relative to the box position, in points.
    #[serde(default)]
    pub rects: Vec<Rect2>,
    /// Groups page numbers.
    #[serde(default)]
    pub tag: String,
    #[serde(skip)]
    pub asset: Option<Arc<Asset>>,
    #[serde(skip)]
    pub replaces: Option<Arc<Replaces>>,
    /// Annotation in the source file that this object came from.
    #[serde(skip)]
    pub origin: Option<ObjectId>,
    /// Unchanged since opening, so the page raster already shows it.
    #[serde(skip)]
    pub native: bool,
}
impl Obj {
    pub fn new(kind: Kind, r: Rect) -> Obj {
        Obj {
            id: uid(),
            kind,
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            rot: 0.,
            color: Color::BLACK,
            fill: None,
            width: 2.,
            opacity: 1.,
            text: String::new(),
            style: TextStyle::default(),
            auto: false,
            url: String::new(),
            paths: vec![],
            d: String::new(),
            rects: vec![],
            tag: String::new(),
            asset: None,
            replaces: None,
            origin: None,
            native: false,
        }
    }
    pub fn rect(&self) -> Rect {
        rect(self.x, self.y, self.w, self.h)
    }
    pub fn set_rect(&mut self, r: Rect) {
        (self.x, self.y, self.w, self.h) = (r.x, r.y, r.w, r.h)
    }
    /// Local space (origin at the box corner) to base space.
    pub fn matrix(&self) -> Matrix3x2 {
        then(
            rotate(self.rot, pt(self.w / 2., self.h / 2.)),
            translate(self.x, self.y),
        )
    }
    pub fn bounds(&self) -> Rect {
        map_rect(&self.matrix(), rect(0., 0., self.w, self.h))
    }
    pub fn rtl(&self) -> bool {
        self.style
            .rtl
            .or_else(|| warraq_ui::text::first_strong(&self.text))
            .unwrap_or(false)
    }
    /// Line ends in local space.
    pub fn ends(&self) -> Option<(Point, Point)> {
        let p = self.paths.first()?;
        let f = |q: &(f32, f32)| pt(q.0 * self.w, q.1 * self.h);
        Some((f(p.first()?), f(p.last()?)))
    }
    /// Sets the box and relative path from absolute strokes.
    pub fn set_paths(&mut self, strokes: &[Vec<Point>]) {
        let all: Vec<Point> = strokes.iter().flatten().copied().collect();
        let b = bounds(&all);
        self.set_rect(b);
        let k = |v: f32, o: f32, n: f32| if n > 0. { (v - o) / n } else { 0. };
        self.paths = strokes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|p| (k(p.x, b.x, b.w), k(p.y, b.y, b.h)))
                    .collect()
            })
            .collect();
    }
    /// Is a base-space point on the object? `slack` widens thin things.
    pub fn hit(&self, p: Point, slack: f32) -> bool {
        let q = apply(&invert(&self.matrix()), p);
        let full = rect(0., 0., self.w, self.h).inset2(-slack);
        if !full.contains(q) {
            return false;
        }
        match self.kind {
            Kind::Line | Kind::Arrow | Kind::Ink => {
                let near = self.width / 2. + slack;
                self.paths.iter().any(|s| {
                    let f = |a: &(f32, f32)| pt(a.0 * self.w, a.1 * self.h);
                    s.len() == 1 && dist(f(&s[0]), q) <= near
                        || s.windows(2)
                            .any(|w| seg_dist(q, f(&w[0]), f(&w[1])) <= near)
                })
            }
            k if k.markup() => self
                .rects
                .iter()
                .any(|r| Rect::from(*r).inset2(-slack / 2.).contains(q)),
            // An unfilled outline without text lets clicks through its middle.
            Kind::Rect | Kind::Ellipse if self.fill.is_none() && self.text.is_empty() => {
                let e = self.width + slack;
                !rect(0., 0., self.w, self.h).inset(e, e).contains(q)
                    || self.w < e * 3.
                    || self.h < e * 3.
            }
            _ => true,
        }
    }
}
trait Inset {
    fn inset2(&self, d: f32) -> Rect;
}
impl Inset for Rect {
    fn inset2(&self, d: f32) -> Rect {
        rect(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }
}
pub fn dist(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}
pub fn seg_dist(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t = if l > 0. {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / l).clamp(0., 1.)
    } else {
        0.
    };
    dist(p, pt(a.x + t * dx, a.y + t * dy))
}
/// Removes points that do not change a stroke's shape.
pub fn simplify(p: &[Point], tol: f32) -> Vec<Point> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    let mut todo = vec![(0, p.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let far = (a + 1..b)
            .map(|i| (i, seg_dist(p[i], p[a], p[b])))
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, d)) = far {
            if d > tol {
                keep[i] = true;
                todo.push((a, i));
                todo.push((i, b));
            }
        }
    }
    p.iter()
        .zip(keep)
        .filter_map(|(q, k)| k.then_some(*q))
        .collect()
}
impl State {
    pub fn page_of(&self, obj: u64) -> Option<(usize, &Arc<Obj>)> {
        self.pages
            .iter()
            .enumerate()
            .find_map(|(i, p)| p.obj(obj).map(|o| (i, o)))
    }
    pub fn page_mut(&mut self, i: usize) -> Option<&mut Page> {
        Arc::make_mut(&mut self.pages).get_mut(i).map(Arc::make_mut)
    }
    /// Edits an object. An opened annotation stops being drawn by the page raster.
    pub fn edit(&mut self, id: u64, f: impl FnOnce(&mut Obj)) {
        let Some((i, _)) = self.page_of(id) else {
            return;
        };
        let Some(p) = self.page_mut(i) else { return };
        let Some(o) = p.objs.iter_mut().find(|o| o.id == id) else {
            return;
        };
        let o = Arc::make_mut(o);
        f(o);
        detach(o, &mut p.strip);
    }
    pub fn remove(&mut self, id: u64) {
        let Some((i, _)) = self.page_of(id) else {
            return;
        };
        let Some(p) = self.page_mut(i) else { return };
        if let Some(k) = p.objs.iter().position(|o| o.id == id) {
            let o = p.objs.remove(k);
            if let Some(a) = o.origin {
                if !p.strip.contains(&a) {
                    p.strip.push(a)
                }
            }
        }
    }
    /// Redraws every object of a page ourselves, so their order is ours.
    pub fn detach_page(&mut self, i: usize) {
        if let Some(p) = self.page_mut(i) {
            for o in &mut p.objs {
                if o.native {
                    detach(Arc::make_mut(o), &mut p.strip)
                }
            }
        }
    }
}
fn detach(o: &mut Obj, strip: &mut Vec<ObjectId>) {
    if std::mem::take(&mut o.native) {
        if let Some(a) = o.origin {
            if !strip.contains(&a) {
                strip.push(a)
            }
        }
    }
}
#[test]
fn page_geometry_round_trips() {
    let mut p = Page::blank(600., 800.);
    p.rot = 90;
    p.crop = Some(rect(100., 50., 300., 500.));
    assert_eq!(p.size(), (500., 300.));
    let m = p.matrix(pt(10., 20.), 2.);
    let c = apply(&m, pt(100., 50.));
    // Turning clockwise puts the top-left corner at the top right.
    assert!(
        (c.x - 1010.).abs() < 0.01 && (c.y - 20.).abs() < 0.01,
        "{c:?}"
    );
    let b = apply(&invert(&m), c);
    assert!(dist(b, pt(100., 50.)) < 0.01);
    let line = simplify(&[pt(0., 0.), pt(5., 0.01), pt(10., 0.)], 0.1);
    assert_eq!(line.len(), 2);
}
