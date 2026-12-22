//! One description of how each object looks, used by the screen and by the PDF writer.
use crate::model::*;
use std::sync::Arc;
use warraq_ui::{
    gfx::{gfx, Dash, Image, Painter},
    path::{parse, Seg},
    text::{LineSpace, Para, Style, TextLayout},
    theme::*,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1PathGeometry, D2D1_PRIMITIVE_BLEND_MIN, D2D1_PRIMITIVE_BLEND_SOURCE_OVER,
};

pub enum Op {
    Path {
        segs: Vec<Seg>,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    },
    Text {
        layout: TextLayout,
        at: Point,
        color: Color,
    },
    Image(Arc<Asset>, Rect),
}
pub fn line(p: &[Point]) -> Vec<Seg> {
    let mut v = vec![];
    for (i, q) in p.iter().enumerate() {
        v.push(if i == 0 { Seg::Move(*q) } else { Seg::Line(*q) })
    }
    v
}
pub fn poly(p: &[Point]) -> Vec<Seg> {
    let mut v = line(p);
    v.push(Seg::Close);
    v
}
pub fn rect_path(r: Rect) -> Vec<Seg> {
    poly(&[
        pt(r.x, r.y),
        pt(r.right(), r.y),
        pt(r.right(), r.bottom()),
        pt(r.x, r.bottom()),
    ])
}
pub fn oval(r: Rect) -> Vec<Seg> {
    let (c, a, b) = (r.center(), r.w / 2., r.h / 2.);
    let k = 0.552_284_8;
    let q = |x: f32, y: f32| pt(c.x + x * a, c.y + y * b);
    vec![
        Seg::Move(q(1., 0.)),
        Seg::Cubic(q(1., k), q(k, 1.), q(0., 1.)),
        Seg::Cubic(q(-k, 1.), q(-1., k), q(-1., 0.)),
        Seg::Cubic(q(-1., -k), q(-k, -1.), q(0., -1.)),
        Seg::Cubic(q(k, -1.), q(1., -k), q(1., 0.)),
        Seg::Close,
    ]
}
/// Freehand points as curves through midpoints.
pub fn smooth(p: &[Point]) -> Vec<Seg> {
    match p {
        [] => vec![],
        [a] => vec![Seg::Move(*a), Seg::Line(pt(a.x + 0.01, a.y))],
        [a, b] => vec![Seg::Move(*a), Seg::Line(*b)],
        _ => {
            let mix = |a: Point, b: Point, t: f32| pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            let mut v = vec![Seg::Move(p[0])];
            let mut from = p[0];
            for w in p[1..].windows(2) {
                let end = mix(w[0], w[1], 0.5);
                v.push(Seg::Cubic(
                    mix(from, w[0], 2. / 3.),
                    mix(end, w[0], 2. / 3.),
                    end,
                ));
                from = end
            }
            v.push(Seg::Line(p[p.len() - 1]));
            v
        }
    }
}
/// Families without Arabic letters and the Arabic family that goes with them.
fn arabic_partner(family: &str) -> Option<&'static str> {
    Some(match family {
        "Arimo" | "Lato" => "Noto Sans Arabic",
        "Tinos" | "PT Serif" => "Noto Naskh Arabic",
        "Cousine" => "Noto Sans Arabic",
        "Caveat" | "Dancing Script" | "Great Vibes" | "Allura" | "Sacramento" | "Mr Dafoe" => {
            "Aref Ruqaa"
        }
        _ => return None,
    })
}
pub fn runs(text: &str, s: &TextStyle) -> Vec<(usize, Style)> {
    let base = Style {
        family: s.family.clone(),
        size: s.size,
        weight: if s.bold { 700 } else { 400 },
        italic: s.italic,
        underline: s.underline,
        ..Style::default()
    };
    let Some(other) = arabic_partner(&s.family) else {
        return vec![(text.len(), base)];
    };
    let arabic = Style {
        family: other.into(),
        ..base.clone()
    };
    let mut out: Vec<(usize, Style)> = vec![];
    let mut last = false;
    for c in text.chars() {
        let ar = match c as u32 {
            0x600..=0x6ff | 0x750..=0x77f | 0x8a0..=0x8ff | 0xfb50..=0xfdff | 0xfe70..=0xfeff => {
                true
            }
            _ if c.is_alphanumeric() => false,
            _ => last,
        };
        if out.is_empty() || ar != last {
            out.push((0, if ar { arabic.clone() } else { base.clone() }))
        }
        last = ar;
        out.last_mut().unwrap().0 += c.len_utf8();
    }
    if out.is_empty() {
        out.push((0, base))
    }
    out
}
pub fn layout(text: &str, s: &TextStyle, rtl: bool, width: Option<f32>) -> TextLayout {
    TextLayout::new(
        text,
        &runs(text, s),
        &Para {
            width: width.unwrap_or(f32::INFINITY),
            wrap: width.is_some(),
            align: s.align,
            rtl,
            space: LineSpace::Exact(s.size * s.line),
            ..Default::default()
        },
    )
}
/// Text area inside an object, in local space.
pub fn inner(o: &Obj) -> Rect {
    let w = o.width;
    match o.kind {
        Kind::Ellipse => {
            let (x, y) = (o.w * 0.146 + w * 0.6, o.h * 0.146 + w * 0.6);
            rect(x, y, (o.w - x * 2.).max(8.), (o.h - y * 2.).max(8.))
        }
        Kind::Triangle => {
            let p = w * 0.6 + 2.;
            rect(
                o.w * 0.27 + p,
                o.h * 0.4 + p,
                (o.w * 0.46 - p * 2.).max(8.),
                (o.h * 0.52 - p * 2.).max(8.),
            )
        }
        Kind::Text => rect(0., 0., o.w, o.h),
        _ => {
            let p = w + 4.;
            rect(p, p, (o.w - p * 2.).max(8.), (o.h - p * 2.).max(8.))
        }
    }
}
/// The laid out text of an object and its place in local space.
pub fn text_of(o: &Obj, text: &str) -> (TextLayout, Point) {
    if o.kind == Kind::Text {
        // Auto boxes align their lines inside the widest one.
        let free = layout(text, &o.style, o.rtl(), None);
        if o.auto {
            if text.contains('\n') || o.w > free.width + 1. {
                let w = free.width.ceil().max(o.w);
                return (layout(text, &o.style, o.rtl(), Some(w + 0.5)), pt(0., 0.));
            }
            return (free, pt(0., 0.));
        }
        return (
            layout(text, &o.style, o.rtl(), Some(o.w.max(4.))),
            pt(0., 0.),
        );
    }
    let r = inner(o);
    let l = layout(text, &o.style, o.rtl(), Some(r.w));
    let y = r.y + (r.h - l.height) / 2.;
    (l, pt(r.x, y))
}
/// Fits a text box to its text.
pub fn fit(o: &mut Obj) {
    if o.kind != Kind::Text {
        return;
    }
    let old = o.rect();
    let l = if o.auto {
        layout(&o.text, &o.style, o.rtl(), None)
    } else {
        layout(&o.text, &o.style, o.rtl(), Some(o.w.max(4.)))
    };
    if o.auto {
        let w = l.width.ceil().max(2.);
        // Right-aligned and right-to-left text grows towards the start.
        let end = match o.style.align {
            warraq_ui::text::Align::Center => 0.5,
            warraq_ui::text::Align::Right => 1.,
            warraq_ui::text::Align::Left => 0.,
            warraq_ui::text::Align::End => !o.rtl() as u8 as f32,
            _ => o.rtl() as u8 as f32,
        };
        o.x += (old.w - w) * end;
        o.w = w
    }
    o.h = l.height.max(o.style.size * o.style.line)
}
pub fn arrow_head(a: Point, b: Point, w: f32) -> [Point; 3] {
    let t = (b.y - a.y).atan2(b.x - a.x);
    let len = (w * 4.5).max(9.);
    let p = |s: f32| pt(b.x - len * (t + s).cos(), b.y - len * (t + s).sin());
    [b, p(-0.46), p(0.46)]
}
fn triangle(o: &Obj) -> [Point; 3] {
    let (w, h) = (o.w.max(1.), o.h.max(1.));
    let half = o.width / 2.;
    let v = [pt(w / 2., 0.), pt(w, h), pt(0., h)];
    let (a, b) = (w, (w / 2.).hypot(h));
    let per = a + 2. * b;
    let c = pt(
        (a * v[0].x + b * v[1].x + b * v[2].x) / per,
        (a * v[0].y + b * v[1].y + b * v[2].y) / per,
    );
    let r = w * h / per;
    let k = ((r - half) / r).max(0.04);
    v.map(|p| pt(c.x + (p.x - c.x) * k, c.y + (p.y - c.y) * k))
}
pub fn qr(url: &str) -> Option<(usize, Vec<(usize, usize)>)> {
    let q = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium).ok()?;
    let n = q.size();
    let on = (0..n)
        .flat_map(|y| (0..n).map(move |x| (x, y)))
        .filter(|(x, y)| q.get_module(*x, *y))
        .map(|(x, y)| (x as usize + 2, y as usize + 2))
        .collect();
    Some((n as usize + 4, on))
}
/// Everything an object paints, in its local space.
pub fn ops(o: &Obj) -> Vec<Op> {
    let all = rect(0., 0., o.w, o.h);
    let stroke = (o.width > 0.).then_some((o.color, o.width));
    let path = |segs, fill, stroke| Op::Path { segs, fill, stroke };
    let abs = |s: &Vec<(f32, f32)>| -> Vec<Point> {
        s.iter().map(|p| pt(p.0 * o.w, p.1 * o.h)).collect()
    };
    let mut v = vec![];
    match o.kind {
        Kind::Text => {}
        Kind::Ink => {
            for s in &o.paths {
                v.push(path(smooth(&abs(s)), None, stroke))
            }
        }
        Kind::Rect => {
            let h = o.width / 2.;
            let r = rect(h, h, (o.w - o.width).max(0.5), (o.h - o.width).max(0.5));
            v.push(path(rect_path(r), o.fill, stroke))
        }
        Kind::Ellipse => {
            let h = o.width / 2.;
            let r = rect(h, h, (o.w - o.width).max(0.5), (o.h - o.width).max(0.5));
            v.push(path(oval(r), o.fill, stroke))
        }
        Kind::Triangle => v.push(path(poly(&triangle(o)), o.fill, stroke)),
        Kind::Line | Kind::Arrow => {
            if let Some((a, b)) = o.ends() {
                if o.kind == Kind::Arrow {
                    let head = arrow_head(a, b, o.width);
                    // Stop inside the head so a thick line does not blunt its tip.
                    let l = dist(a, b).max(0.01);
                    let k = ((l - o.width.max(1.) * 2.) / l).max(0.);
                    let e = pt(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k);
                    v.push(path(line(&[a, e]), None, stroke));
                    v.push(path(poly(&head), Some(o.color), None))
                } else {
                    v.push(path(line(&[a, b]), None, stroke))
                }
            }
        }
        Kind::Highlight => {
            for r in &o.rects {
                v.push(path(rect_path((*r).into()), Some(o.color), None))
            }
        }
        Kind::Underline | Kind::Strike => {
            for r in &o.rects {
                let r = Rect::from(*r);
                let t = (r.h * 0.07).max(1.);
                let y = if o.kind == Kind::Underline {
                    r.bottom() - t * 1.4
                } else {
                    r.y + r.h * 0.55
                };
                v.push(path(rect_path(rect(r.x, y, r.w, t)), Some(o.color), None))
            }
        }
        Kind::Check | Kind::Cross | Kind::Dash => {
            let w = (o.w.min(o.h) * 0.1).max(1.4);
            let p = |a: &[(f32, f32)]| line(&abs(&a.to_vec()));
            let s = Some((o.color, w));
            match o.kind {
                Kind::Check => v.push(path(p(&[(0.14, 0.55), (0.4, 0.82), (0.88, 0.18)]), None, s)),
                Kind::Dash => v.push(path(p(&[(0.1, 0.5), (0.9, 0.5)]), None, s)),
                _ => {
                    v.push(path(p(&[(0.16, 0.16), (0.84, 0.84)]), None, s));
                    v.push(path(p(&[(0.84, 0.16), (0.16, 0.84)]), None, s))
                }
            }
        }
        Kind::Dot => v.push(path(oval(all), Some(o.color), None)),
        Kind::Image => {
            if let Some(a) = &o.asset {
                v.push(Op::Image(a.clone(), all))
            }
        }
        Kind::Sign => {
            for s in &o.paths {
                v.push(path(smooth(&abs(s)), None, stroke))
            }
            if !o.d.is_empty() {
                let k = |p: Point| pt(p.x * o.w, p.y * o.h);
                let segs = parse(&o.d)
                    .into_iter()
                    .map(|s| match s {
                        Seg::Move(a) => Seg::Move(k(a)),
                        Seg::Line(a) => Seg::Line(k(a)),
                        Seg::Cubic(a, b, c) => Seg::Cubic(k(a), k(b), k(c)),
                        Seg::Close => Seg::Close,
                    })
                    .collect();
                v.push(path(segs, Some(o.color), stroke))
            }
        }
        Kind::Link => {}
        Kind::Note => {
            let r = rect(1., 1., o.w - 2., o.h - 2.);
            let f = r.w * 0.32;
            let edge = o.color.mix(Color::BLACK, 0.55);
            v.push(path(
                poly(&[
                    pt(r.x, r.y),
                    pt(r.right(), r.y),
                    pt(r.right(), r.bottom() - f),
                    pt(r.right() - f, r.bottom()),
                    pt(r.x, r.bottom()),
                ]),
                Some(o.color),
                Some((edge, 1.)),
            ));
            for i in 0..3 {
                let y = r.y + r.h * (0.27 + 0.2 * i as f32);
                let e = if i == 2 { 0.5 } else { 0.78 };
                v.push(path(
                    line(&[pt(r.x + r.w * 0.2, y), pt(r.x + r.w * e, y)]),
                    None,
                    Some((edge, 1.)),
                ))
            }
        }
        Kind::Whiteout => v.push(path(
            rect_path(all),
            Some(o.fill.unwrap_or(Color::WHITE)),
            None,
        )),
        Kind::Redact => v.push(path(rect_path(all), Some(Color::BLACK), None)),
        Kind::Qr => {
            v.push(path(rect_path(all), Some(Color::WHITE), None));
            if let Some((n, on)) = qr(&o.url) {
                let (x, y) = (o.w / n as f32, o.h / n as f32);
                let segs = on
                    .iter()
                    .flat_map(|c| rect_path(rect(c.0 as f32 * x, c.1 as f32 * y, x, y)))
                    .collect();
                v.push(path(segs, Some(o.color), None))
            }
        }
    }
    if o.kind.typed() && !o.text.trim().is_empty() {
        let (layout, at) = text_of(o, &o.text);
        v.push(Op::Text {
            layout,
            at,
            color: o.style.color,
        })
    }
    v
}
/// Opacity of the whole object. Highlights darken what is below instead of covering it.
pub fn opacity(o: &Obj) -> f32 {
    if o.kind == Kind::Highlight {
        0.55 * o.opacity
    } else {
        o.opacity
    }
}
/// An object ready to paint many times.
pub struct Ready {
    pub obj: Arc<Obj>,
    ops: Vec<(Op, Option<ID2D1PathGeometry>)>,
    images: Vec<Option<Image>>,
}
impl Ready {
    pub fn new(obj: &Arc<Obj>, image: &mut dyn FnMut(&Arc<Asset>) -> Option<Image>) -> Ready {
        let mut images = vec![];
        let ops = ops(obj)
            .into_iter()
            .map(|op| {
                let g = match &op {
                    Op::Path { segs, .. } => gfx().build_path(segs).ok(),
                    _ => None,
                };
                images.push(match &op {
                    Op::Image(a, _) => image(a),
                    _ => None,
                });
                (op, g)
            })
            .collect();
        Ready {
            obj: obj.clone(),
            ops,
            images,
        }
    }
    /// Paints in base space. `skip_text` leaves room for the text being typed.
    pub fn paint(&self, p: &Painter, skip_text: bool) {
        let o = &self.obj;
        let body = |p: &Painter, fade: Option<f32>| {
            for ((op, g), img) in self.ops.iter().zip(&self.images) {
                let c = |c: Color| match fade {
                    Some(f) => Color::WHITE.mix(c, f),
                    None => c,
                };
                match op {
                    Op::Path { fill, stroke, .. } => {
                        if let Some(g) = g {
                            p.geometry(g, fill.map(c), stroke.map(|s| (c(s.0), s.1, Dash::Solid)))
                        }
                    }
                    Op::Text { layout, at, color } if !skip_text => p.text(layout, *at, *color),
                    Op::Text { .. } => {}
                    Op::Image(_, r) => {
                        if let Some(i) = img {
                            p.image(i, *r)
                        }
                    }
                }
            }
        };
        p.with(o.matrix(), |p| {
            let a = opacity(o);
            if o.kind == Kind::Highlight {
                // On paper, the darker of ink and tint matches PDF's multiply.
                unsafe { p.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_MIN) };
                body(p, Some(a));
                unsafe { p.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER) };
            } else if a < 0.999 {
                p.group(a, None, |p| body(p, None))
            } else {
                body(p, None)
            }
        })
    }
}
/// Outline of a line of text as path data in a unit box, with its proportions.
pub fn outline(text: &str, family: &str) -> Option<(String, f32)> {
    let s = TextStyle {
        family: family.into(),
        size: 100.,
        ..Default::default()
    };
    let rtl = warraq_ui::text::first_strong(text).unwrap_or(false);
    let l = layout(text, &s, rtl, None);
    let segs = crate::font::outline(&l)?;
    let mut all = vec![];
    for s in &segs {
        match s {
            Seg::Move(a) | Seg::Line(a) => all.push(*a),
            Seg::Cubic(a, b, c) => all.extend([*a, *b, *c]),
            Seg::Close => {}
        }
    }
    let b = bounds(&all);
    if b.w < 1. || b.h < 1. {
        return None;
    }
    use std::fmt::Write;
    let f = |p: &Point| format!("{:.5} {:.5}", (p.x - b.x) / b.w, (p.y - b.y) / b.h);
    let mut d = String::new();
    for s in &segs {
        let _ = match s {
            Seg::Move(a) => write!(d, "M{} ", f(a)),
            Seg::Line(a) => write!(d, "L{} ", f(a)),
            Seg::Cubic(a, b, c) => write!(d, "C{} {} {} ", f(a), f(b), f(c)),
            Seg::Close => write!(d, "Z "),
        };
    }
    Some((d, b.w / b.h))
}
