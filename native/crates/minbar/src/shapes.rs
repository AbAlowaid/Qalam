//! Preset outlines as SVG path data, sized to the object's frame.
use crate::model::{Freeform, Pen};
use std::f32::consts::PI;

pub struct Preset {
    pub geom: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
}
#[rustfmt::skip]
pub const SHAPES: [Preset; 24] = [
    Preset { geom: "rect", en: "Rectangle", ar: "مستطيل" },
    Preset { geom: "roundRect", en: "Rounded rectangle", ar: "مستطيل مدوّر" },
    Preset { geom: "ellipse", en: "Oval", ar: "شكل بيضاوي" },
    Preset { geom: "triangle", en: "Triangle", ar: "مثلث" },
    Preset { geom: "rtTriangle", en: "Right triangle", ar: "مثلث قائم" },
    Preset { geom: "diamond", en: "Diamond", ar: "معين" },
    Preset { geom: "pentagon", en: "Pentagon", ar: "خماسي" },
    Preset { geom: "hexagon", en: "Hexagon", ar: "سداسي" },
    Preset { geom: "star5", en: "Star", ar: "نجمة" },
    Preset { geom: "star4", en: "4-point star", ar: "نجمة رباعية" },
    Preset { geom: "star8", en: "8-point star", ar: "نجمة ثمانية" },
    Preset { geom: "rightArrow", en: "Right arrow", ar: "سهم لليمين" },
    Preset { geom: "leftArrow", en: "Left arrow", ar: "سهم لليسار" },
    Preset { geom: "upArrow", en: "Up arrow", ar: "سهم لأعلى" },
    Preset { geom: "downArrow", en: "Down arrow", ar: "سهم لأسفل" },
    Preset { geom: "chevron", en: "Chevron", ar: "شيفرون" },
    Preset { geom: "homePlate", en: "Pentagon arrow", ar: "سهم خماسي" },
    Preset { geom: "parallelogram", en: "Parallelogram", ar: "متوازي أضلاع" },
    Preset { geom: "trapezoid", en: "Trapezoid", ar: "شبه منحرف" },
    Preset { geom: "plus", en: "Cross", ar: "علامة زائد" },
    Preset { geom: "heart", en: "Heart", ar: "قلب" },
    Preset { geom: "wedgeRoundRectCallout", en: "Speech bubble", ar: "فقاعة كلام" },
    Preset { geom: "donut", en: "Ring", ar: "حلقة" },
    Preset { geom: "cloud", en: "Cloud", ar: "سحابة" },
];
/// Closest drawable outline for the DrawingML presets outside the menu.
fn alias(g: &str) -> &str {
    match g {
        "flowChartProcess"
        | "snip1Rect"
        | "snip2SameRect"
        | "snip2DiagRect"
        | "frame"
        | "cube"
        | "bevel"
        | "foldedCorner"
        | "flowChartInternalStorage"
        | "plaque" => "rect",
        "round2SameRect"
        | "round1Rect"
        | "round2DiagRect"
        | "snipRoundRect"
        | "can"
        | "flowChartAlternateProcess" => "roundRect",
        "flowChartTerminator" => "pill",
        "flowChartDecision" => "diamond",
        "flowChartInputOutput" => "parallelogram",
        "flowChartManualOperation" => "trapezoidDown",
        "flowChartMerge" => "triangleDown",
        "flowChartExtract" => "triangle",
        "flowChartPreparation" => "hexagon",
        "flowChartOffpageConnector" => "downPlate",
        "flowChartConnector" | "teardrop" | "pie" | "chord" | "smileyFace" | "moon" | "arc" => {
            "ellipse"
        }
        "rightTriangle" => "rtTriangle",
        "mathPlus" => "plus",
        "wedgeEllipseCallout" | "wedgeRectCallout" | "borderCallout1" => "wedgeRoundRectCallout",
        "cloudCallout" => "cloud",
        "blockArc" | "noSmoking" => "donut",
        "sun" => "star16",
        "irregularSeal1" | "irregularSeal2" => "star12",
        "notchedRightArrow" | "stripedRightArrow" | "bentArrow" | "curvedRightArrow" => {
            "rightArrow"
        }
        g => g,
    }
}
fn poly(p: &[(f32, f32)]) -> String {
    let mut s = String::new();
    for (i, (x, y)) in p.iter().enumerate() {
        s += &format!("{}{x:.2} {y:.2}", if i == 0 { 'M' } else { 'L' });
    }
    s + "Z"
}
fn ring(w: f32, h: f32, n: usize, at: impl Fn(usize) -> f32) -> String {
    let v: Vec<_> = (0..n)
        .map(|i| {
            let a = -PI / 2. + i as f32 * 2. * PI / n as f32;
            (
                w / 2. + a.cos() * at(i) * w / 2.,
                h / 2. + a.sin() * at(i) * h / 2.,
            )
        })
        .collect();
    poly(&v)
}
fn round(w: f32, h: f32, r: f32) -> String {
    let r = r.min(w / 2.).min(h / 2.);
    format!(
        "M{r} 0H{}A{r} {r} 0 0 1 {w} {r}V{}A{r} {r} 0 0 1 {} {h}H{r}A{r} {r} 0 0 1 0 {}V{r}A{r} {r} 0 0 1 {r} 0Z",
        w - r,
        h - r,
        w - r,
        h - r
    )
}
/// Path data, and whether the name was unknown and drawn as a rectangle.
pub fn path(geom: &str, w: f32, h: f32, adj: Option<f32>) -> (String, bool) {
    let (w, h) = (w.max(0.1), h.max(0.1));
    let m = w.min(h);
    let a = |d: f32, max: f32| adj.unwrap_or(d).clamp(0., max);
    let d = match alias(geom) {
        "rect" => format!("M0 0H{w}V{h}H0Z"),
        "roundRect" => round(w, h, m * a(0.16667, 0.5)),
        "pill" => round(w, h, m / 2.),
        "ellipse" => format!(
            "M0 {y}A{x} {y} 0 1 1 {w} {y}A{x} {y} 0 1 1 0 {y}Z",
            x = w / 2.,
            y = h / 2.
        ),
        "triangle" => poly(&[(w * a(0.5, 1.), 0.), (w, h), (0., h)]),
        "triangleDown" => poly(&[(0., 0.), (w, 0.), (w / 2., h)]),
        "rtTriangle" => poly(&[(0., 0.), (w, h), (0., h)]),
        "diamond" => poly(&[(w / 2., 0.), (w, h / 2.), (w / 2., h), (0., h / 2.)]),
        "pentagon" => ring(w, h, 5, |_| 1.),
        "heptagon" => ring(w, h, 7, |_| 1.),
        "decagon" => ring(w, h, 10, |_| 1.),
        "dodecagon" => ring(w, h, 12, |_| 1.),
        "octagon" => {
            let k = m * a(0.29289, 0.5);
            poly(&[
                (k, 0.),
                (w - k, 0.),
                (w, k),
                (w, h - k),
                (w - k, h),
                (k, h),
                (0., h - k),
                (0., k),
            ])
        }
        "hexagon" => {
            let k = (m * a(0.25, 0.5)).max(w * 0.02);
            let k = if adj.is_none() { w * 0.25 } else { k };
            poly(&[
                (k, 0.),
                (w - k, 0.),
                (w, h / 2.),
                (w - k, h),
                (k, h),
                (0., h / 2.),
            ])
        }
        g if g.starts_with("star") && g[4..].parse::<usize>().is_ok() => {
            let n: usize = g[4..].parse().unwrap_or(5).clamp(3, 32);
            let inner = match (adj, n) {
                (Some(v), n) if n != 5 => (v * 2.).clamp(0., 1.),
                (_, 4) => 0.3,
                (_, 5) => 0.382,
                (_, 6) => 0.577,
                (_, 8) => 0.72,
                _ => 0.75,
            };
            ring(w, h, n * 2, |i| if i % 2 == 0 { 1. } else { inner })
        }
        "rightArrow" | "leftArrow" | "upArrow" | "downArrow" => {
            let flat = matches!(geom, "upArrow" | "downArrow");
            let (l, t) = if flat { (h, w) } else { (w, h) };
            let k = (l.min(t) * 0.5).min(l * 0.6).max(l * 0.1);
            let k = if adj.is_none() { l * 0.4 } else { k };
            let s = t * (1. - a(0.4, 1.)) / 2.;
            let p = [
                (0., s),
                (l - k, s),
                (l - k, 0.),
                (l, t / 2.),
                (l - k, t),
                (l - k, t - s),
                (0., t - s),
            ];
            poly(&p.map(|(x, y)| match alias(geom) {
                "leftArrow" => (w - x, y),
                "upArrow" => (y, h - x),
                "downArrow" => (y, x),
                _ => (x, y),
            }))
        }
        "leftRightArrow" => {
            let k = (h * 0.5).min(w * 0.4);
            poly(&[
                (0., h / 2.),
                (k, 0.),
                (k, h * 0.25),
                (w - k, h * 0.25),
                (w - k, 0.),
                (w, h / 2.),
                (w - k, h),
                (w - k, h * 0.75),
                (k, h * 0.75),
                (k, h),
            ])
        }
        "upDownArrow" => {
            let k = (w * 0.5).min(h * 0.4);
            poly(&[
                (w / 2., 0.),
                (w, k),
                (w * 0.75, k),
                (w * 0.75, h - k),
                (w, h - k),
                (w / 2., h),
                (0., h - k),
                (w * 0.25, h - k),
                (w * 0.25, k),
                (0., k),
            ])
        }
        "chevron" => {
            let k = (m * a(0.5, 9.)).min(w);
            poly(&[
                (0., 0.),
                (w - k, 0.),
                (w, h / 2.),
                (w - k, h),
                (0., h),
                (k, h / 2.),
            ])
        }
        "homePlate" => {
            let k = (m * a(0.5, 9.)).min(w);
            poly(&[(0., 0.), (w - k, 0.), (w, h / 2.), (w - k, h), (0., h)])
        }
        "downPlate" => poly(&[(0., 0.), (w, 0.), (w, h * 0.8), (w / 2., h), (0., h * 0.8)]),
        "parallelogram" => {
            let k = (m * a(0.25, 9.)).min(w);
            poly(&[(k, 0.), (w, 0.), (w - k, h), (0., h)])
        }
        "trapezoid" => {
            let k = (m * a(0.25, 9.)).min(w / 2.);
            poly(&[(k, 0.), (w - k, 0.), (w, h), (0., h)])
        }
        "trapezoidDown" => poly(&[(0., 0.), (w, 0.), (w * 0.8, h), (w * 0.2, h)]),
        "plus" => {
            let k = m * a(0.25, 0.5);
            poly(&[
                (k, 0.),
                (w - k, 0.),
                (w - k, k),
                (w, k),
                (w, h - k),
                (w - k, h - k),
                (w - k, h),
                (k, h),
                (k, h - k),
                (0., h - k),
                (0., k),
                (k, k),
            ])
        }
        "corner" => poly(&[
            (0., 0.),
            (m / 2., 0.),
            (m / 2., h - m / 2.),
            (w, h - m / 2.),
            (w, h),
            (0., h),
        ]),
        "lightningBolt" => {
            let p = [
                (8472, 0),
                (12860, 6080),
                (11050, 6797),
                (16577, 12007),
                (14767, 12877),
                (21600, 21600),
                (10012, 14915),
                (12222, 13987),
                (5022, 9705),
                (7602, 8382),
                (0, 3890),
            ];
            poly(&p.map(|(x, y)| (x as f32 / 21600. * w, y as f32 / 21600. * h)))
        }
        "heart" => format!(
            "M{cx} {h}C{} {} {} {} {cx} {}C{} {} {} {} {cx} {h}Z",
            -w * 0.1,
            h * 0.55,
            w * 0.05,
            -h * 0.08,
            h * 0.28,
            w * 0.95,
            -h * 0.08,
            w * 1.1,
            h * 0.55,
            cx = w / 2.
        ),
        "wedgeRoundRectCallout" => {
            let (r, y) = (m * 0.12, h * 0.8);
            format!(
                "M{r} 0H{}A{r} {r} 0 0 1 {w} {r}V{}A{r} {r} 0 0 1 {} {y}H{}L{} {h}L{} {y}H{r}A{r} {r} 0 0 1 0 {}V{r}A{r} {r} 0 0 1 {r} 0Z",
                w - r,
                y - r,
                w - r,
                w * 0.42,
                w * 0.2,
                w * 0.28,
                y - r
            )
        }
        "donut" => {
            let k = m * a(0.2, 0.5);
            let (x, y) = (w / 2., h / 2.);
            let (rx, ry) = ((x - k).max(0.05), (y - k).max(0.05));
            format!(
                "M0 {y}A{x} {y} 0 1 1 {w} {y}A{x} {y} 0 1 1 0 {y}ZM{k} {y}A{rx} {ry} 0 1 0 {} {y}A{rx} {ry} 0 1 0 {k} {y}Z",
                w - k
            )
        }
        "cloud" => {
            let p = |x: f32, y: f32| format!("{:.2} {:.2}", w * x, h * y);
            format!(
                "M{}A{} 0 0 1 {}A{} 0 0 1 {}A{} 0 0 1 {}A{} 0 0 1 {}A{} 0 0 1 {}Z",
                p(0.2, 0.85),
                p(0.17, 0.25),
                p(0.17, 0.45),
                p(0.2, 0.28),
                p(0.42, 0.2),
                p(0.2, 0.22),
                p(0.72, 0.25),
                p(0.2, 0.28),
                p(0.85, 0.55),
                p(0.17, 0.27),
                p(0.8, 0.85)
            )
        }
        _ => return (format!("M0 0H{w}V{h}H0Z"), true),
    };
    (d, false)
}
pub fn freeform(f: &Freeform, w: f32, h: f32) -> String {
    let (kx, ky) = (
        if f.w > 0. { w / f.w } else { 1. },
        if f.h > 0. { h / f.h } else { 1. },
    );
    let mut s = String::new();
    for p in &f.segs {
        s += &match *p {
            Pen::Move(x, y) => format!("M{} {}", x * kx, y * ky),
            Pen::Line(x, y) => format!("L{} {}", x * kx, y * ky),
            Pen::Cubic(c) => format!(
                "C{} {} {} {} {} {}",
                c[0] * kx,
                c[1] * ky,
                c[2] * kx,
                c[3] * ky,
                c[4] * kx,
                c[5] * ky
            ),
            Pen::Close => "Z".into(),
        }
    }
    s
}
