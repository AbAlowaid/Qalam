//! SVG path data to absolute move, line, cubic and close segments.
use crate::theme::{pt, Point};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Close,
}
struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}
impl Lexer<'_> {
    fn skip(&mut self) {
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_whitespace() || *c == b',')
        {
            self.i += 1
        }
    }
    fn num(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let (mut dot, mut exp) = (false, false);
        while let Some(&c) = self.s.get(self.i) {
            match c {
                b'0'..=b'9' => {}
                b'+' | b'-' if self.i == start || matches!(self.s[self.i - 1], b'e' | b'E') => {}
                b'.' if !dot && !exp => dot = true,
                b'e' | b'E' if !exp && self.i > start => exp = true,
                _ => break,
            }
            self.i += 1
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()?
            .parse()
            .ok()
    }
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        Some(c == b'1')
    }
}
/// Parsing stops at the first malformed token and keeps what came before it.
pub fn parse(d: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut l = Lexer {
        s: d.as_bytes(),
        i: 0,
    };
    run(&mut l, &mut out);
    out
}
fn run(l: &mut Lexer, out: &mut Vec<Seg>) -> Option<()> {
    let (mut cur, mut start) = (pt(0., 0.), pt(0., 0.));
    let mut last_c = None;
    let mut last_q = None;
    let mut cmd = 0u8;
    loop {
        l.skip();
        let c = *l.s.get(l.i)?;
        if c.is_ascii_alphabetic() {
            cmd = c;
            l.i += 1;
        } else if cmd == b'M' {
            cmd = b'L'
        } else if cmd == b'm' {
            cmd = b'l'
        } else if cmd == 0 || cmd | 32 == b'z' {
            return None;
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur } else { pt(0., 0.) };
        macro_rules! p {
            () => {{
                let x = l.num()?;
                let y = l.num()?;
                pt(base.x + x, base.y + y)
            }};
        }
        let (mut nc, mut nq) = (None, None);
        match cmd | 32 {
            b'm' => {
                cur = p!();
                start = cur;
                out.push(Seg::Move(cur));
            }
            b'l' => {
                cur = p!();
                out.push(Seg::Line(cur));
            }
            b'h' => {
                cur.x = base.x + l.num()?;
                out.push(Seg::Line(cur));
            }
            b'v' => {
                cur.y = base.y + l.num()?;
                out.push(Seg::Line(cur));
            }
            k @ (b'c' | b's') => {
                let a = if k == b'c' {
                    p!()
                } else {
                    last_c.map_or(cur, |c: Point| pt(2. * cur.x - c.x, 2. * cur.y - c.y))
                };
                let b = p!();
                let e = p!();
                out.push(Seg::Cubic(a, b, e));
                nc = Some(b);
                cur = e;
            }
            k @ (b'q' | b't') => {
                let q = if k == b'q' {
                    p!()
                } else {
                    last_q.map_or(cur, |c: Point| pt(2. * cur.x - c.x, 2. * cur.y - c.y))
                };
                let e = p!();
                let m = |a: Point| pt(a.x + (q.x - a.x) * 2. / 3., a.y + (q.y - a.y) * 2. / 3.);
                out.push(Seg::Cubic(m(cur), m(e), e));
                nq = Some(q);
                cur = e;
            }
            b'a' => {
                let (rx, ry, rot) = (l.num()?, l.num()?, l.num()?);
                let (large, sweep) = (l.flag()?, l.flag()?);
                let e = p!();
                arc(out, cur, rx, ry, rot, large, sweep, e);
                cur = e;
            }
            b'z' => {
                out.push(Seg::Close);
                cur = start;
            }
            _ => return None,
        }
        last_c = nc;
        last_q = nq;
    }
}
/// Elliptical arc by the SVG endpoint parameterisation, split into cubics.
#[allow(clippy::too_many_arguments)]
pub fn arc(
    out: &mut Vec<Seg>,
    a: Point,
    rx: f32,
    ry: f32,
    rot: f32,
    large: bool,
    sweep: bool,
    b: Point,
) {
    let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
    if rx == 0. || ry == 0. || a == b {
        out.push(Seg::Line(b));
        return;
    }
    let (s, c) = (rot as f64).to_radians().sin_cos();
    let (ax, ay, bx, by) = (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
    let (dx, dy) = ((ax - bx) / 2., (ay - by) / 2.);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    let k = (x / rx).powi(2) + (y / ry).powi(2);
    if k > 1. {
        rx *= k.sqrt();
        ry *= k.sqrt();
    }
    let n = (rx * ry).powi(2) - (rx * y).powi(2) - (ry * x).powi(2);
    let q = (n.max(0.) / ((rx * y).powi(2) + (ry * x).powi(2))).sqrt()
        * if large == sweep { -1. } else { 1. };
    let (cx, cy) = (q * rx * y / ry, -q * ry * x / rx);
    let (ox, oy) = (
        c * cx - s * cy + (ax + bx) / 2.,
        s * cx + c * cy + (ay + by) / 2.,
    );
    let t0 = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut dt = ((-y - cy) / ry).atan2((-x - cx) / rx) - t0;
    use std::f64::consts::TAU;
    if sweep && dt < 0. {
        dt += TAU
    } else if !sweep && dt > 0. {
        dt -= TAU
    }
    let steps = (dt.abs() / (TAU / 4.) - 1e-6).ceil().max(1.) as usize;
    let d = dt / steps as f64;
    let h = 4. / 3. * (d / 4.).tan();
    let map = |x: f64, y: f64| {
        pt(
            (c * x * rx - s * y * ry + ox) as f32,
            (s * x * rx + c * y * ry + oy) as f32,
        )
    };
    for i in 0..steps {
        let t = t0 + d * i as f64;
        let (s1, c1) = t.sin_cos();
        let (s2, c2) = (t + d).sin_cos();
        let end = if i + 1 == steps { b } else { map(c2, s2) };
        out.push(Seg::Cubic(
            map(c1 - h * s1, s1 + h * c1),
            map(c2 + h * s2, s2 - h * c2),
            end,
        ));
    }
}
#[test]
fn parses_compact_and_arc_paths() {
    let v = parse("M8 4.5 L3.5 9 H12.5 A4 4 0 0 1 12.5 17z m1-1.5.5 2");
    assert_eq!(v[0], Seg::Move(pt(8., 4.5)));
    assert!(matches!(v[3], Seg::Cubic(..)));
    assert!(v.contains(&Seg::Close));
    assert_eq!(v.last(), Some(&Seg::Line(pt(9.5, 5.))));
    assert_eq!(parse("M1 1 L2 x").len(), 1);
}
