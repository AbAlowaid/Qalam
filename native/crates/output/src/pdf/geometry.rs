//! Direct2D geometry to PDF path operators.
use super::writer::num;
use std::{cell::RefCell, rc::Rc};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_core::implement;
use windows_numerics::{Matrix3x2, Vector2};

pub const IDENTITY: Matrix3x2 = Matrix3x2 {
    M11: 1.,
    M12: 0.,
    M21: 0.,
    M22: 1.,
    M31: 0.,
    M32: 0.,
};
pub fn map(m: &Matrix3x2, x: f32, y: f32) -> (f32, f32) {
    (x * m.M11 + y * m.M21 + m.M31, x * m.M12 + y * m.M22 + m.M32)
}
pub fn matrix(m: &Matrix3x2) -> String {
    super::writer::nums(&[m.M11, m.M12, m.M21, m.M22, m.M31, m.M32], 6)
}
/// Uniform scale factor when the matrix keeps shapes similar, so strokes stay round.
pub fn similarity(m: &Matrix3x2) -> Option<f32> {
    let (a, b) = (m.M11.hypot(m.M12), m.M21.hypot(m.M22));
    let dot = m.M11 * m.M21 + m.M12 * m.M22;
    (a > 0. && (a - b).abs() <= a * 1e-3 && dot.abs() <= a * b * 1e-3).then_some(a)
}
/// Bounding box of a transformed rectangle.
pub fn bounds(m: &Matrix3x2, r: &D2D_RECT_F) -> D2D_RECT_F {
    let p = corners(m, r);
    let f = |g: fn(&(f32, f32)) -> f32, k: fn(f32, f32) -> f32| p.iter().map(g).reduce(k).unwrap();
    D2D_RECT_F {
        left: f(|p| p.0, f32::min),
        top: f(|p| p.1, f32::min),
        right: f(|p| p.0, f32::max),
        bottom: f(|p| p.1, f32::max),
    }
}
fn corners(m: &Matrix3x2, r: &D2D_RECT_F) -> [(f32, f32); 4] {
    [
        map(m, r.left, r.top),
        map(m, r.right, r.top),
        map(m, r.right, r.bottom),
        map(m, r.left, r.bottom),
    ]
}
pub fn rect_path(m: &Matrix3x2, r: &D2D_RECT_F) -> String {
    let mut s = String::new();
    if m.M12 == 0. && m.M21 == 0. {
        let b = bounds(m, r);
        for v in [b.left, b.top, b.right - b.left, b.bottom - b.top] {
            num(&mut s, v)
        }
        s.push_str("re\n");
        return s;
    }
    for (i, (x, y)) in corners(m, r).into_iter().enumerate() {
        num(&mut s, x);
        num(&mut s, y);
        s.push_str(if i == 0 { "m\n" } else { "l\n" })
    }
    s.push_str("h\n");
    s
}
#[derive(Default)]
struct Path {
    s: String,
    even_odd: bool,
    skip: bool,
}
/// Collects a simplified geometry. `fill` leaves out hollow figures and closes the rest.
#[implement(ID2D1SimplifiedGeometrySink)]
struct Sink {
    path: Rc<RefCell<Path>>,
    m: Matrix3x2,
    fill: bool,
}
pub struct PathSink {
    path: Rc<RefCell<Path>>,
    m: Matrix3x2,
    fill: bool,
}
impl PathSink {
    pub fn new(m: Matrix3x2, fill: bool) -> PathSink {
        PathSink {
            path: Rc::default(),
            m,
            fill,
        }
    }
    pub fn interface(&self) -> ID2D1SimplifiedGeometrySink {
        Sink {
            path: self.path.clone(),
            m: self.m,
            fill: self.fill,
        }
        .into()
    }
    /// Path operators and whether the even-odd rule applies.
    pub fn take(self) -> (String, bool) {
        let p = std::mem::take(&mut *self.path.borrow_mut());
        (p.s, p.even_odd)
    }
}
impl Sink {
    fn point(&self, s: &mut String, p: &Vector2) {
        let (x, y) = map(&self.m, p.X, p.Y);
        num(s, x);
        num(s, y);
    }
}
#[allow(non_snake_case)]
impl ID2D1SimplifiedGeometrySink_Impl for Sink_Impl {
    fn SetFillMode(&self, mode: D2D1_FILL_MODE) {
        self.path.borrow_mut().even_odd = mode == D2D1_FILL_MODE_ALTERNATE
    }
    fn SetSegmentFlags(&self, _: D2D1_PATH_SEGMENT) {}
    fn BeginFigure(&self, p: &Vector2, begin: D2D1_FIGURE_BEGIN) {
        let mut o = self.path.borrow_mut();
        o.skip = self.fill && begin == D2D1_FIGURE_BEGIN_HOLLOW;
        if !o.skip {
            self.point(&mut o.s, p);
            o.s.push_str("m\n")
        }
    }
    fn AddLines(&self, p: *const Vector2, n: u32) {
        let mut o = self.path.borrow_mut();
        if o.skip || p.is_null() {
            return;
        }
        for p in unsafe { std::slice::from_raw_parts(p, n as usize) } {
            self.point(&mut o.s, p);
            o.s.push_str("l\n")
        }
    }
    fn AddBeziers(&self, b: *const D2D1_BEZIER_SEGMENT, n: u32) {
        let mut o = self.path.borrow_mut();
        if o.skip || b.is_null() {
            return;
        }
        for b in unsafe { std::slice::from_raw_parts(b, n as usize) } {
            for p in [&b.point1, &b.point2, &b.point3] {
                self.point(&mut o.s, p)
            }
            o.s.push_str("c\n")
        }
    }
    fn EndFigure(&self, end: D2D1_FIGURE_END) {
        let mut o = self.path.borrow_mut();
        if !o.skip && (self.fill || end == D2D1_FIGURE_END_CLOSED) {
            o.s.push_str("h\n")
        }
    }
    fn Close(&self) -> Result<()> {
        Ok(())
    }
}
pub fn path(g: &ID2D1Geometry, m: &Matrix3x2, fill: bool) -> Result<(String, bool)> {
    let sink = PathSink::new(*m, fill);
    unsafe {
        g.Simplify(
            D2D1_GEOMETRY_SIMPLIFICATION_OPTION_CUBICS_AND_LINES,
            None,
            0.02,
            &sink.interface(),
        )?
    }
    Ok(sink.take())
}
