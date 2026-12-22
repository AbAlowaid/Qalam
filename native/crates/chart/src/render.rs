//! Lays a chart out once into drawing steps and hit areas.
use crate::{numfmt, Chart, Grouping, Kind, Legend};
use std::{cell::OnceCell, sync::Arc};
use warraq_ui::{
    gfx::{self, Dash, Painter},
    path::Seg,
    text::{first_strong, Align, Para, Style, TextLayout},
    theme::{pt, rect, rgb, Color, Point, Rect, Theme},
};
use windows::Win32::Graphics::Direct2D::ID2D1PathGeometry;

/// Colours and text settings from the surrounding document.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub text: Color,
    pub muted: Color,
    pub grid: Color,
    /// Fills the frame. `None` leaves the page visible.
    pub background: Option<Color>,
    pub family: Arc<str>,
    /// Label size in DIPs. Titles scale with it.
    pub size: f32,
    /// Names for missing series and the empty message.
    pub arabic: bool,
    pub arabic_digits: bool,
}
impl Look {
    pub fn light() -> Look {
        Look {
            text: rgb(0x17262E),
            muted: rgb(0x5B6970),
            grid: rgb(0xE3DFD4),
            background: Some(Color::WHITE),
            family: gfx::UI_FONT.into(),
            size: 11.5,
            arabic: false,
            arabic_digits: false,
        }
    }
    pub fn dark() -> Look {
        Look {
            text: rgb(0xECE7DA),
            muted: rgb(0x9DB0B5),
            grid: rgb(0x2F4249),
            background: Some(rgb(0x142026)),
            ..Look::light()
        }
    }
    pub fn themed(t: &Theme, ar: bool) -> Look {
        Look {
            arabic: ar,
            ..if t.dark { Look::dark() } else { Look::light() }
        }
    }
}
/// The mark under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub series: usize,
    pub index: usize,
    /// Series, category and value ready for a tooltip.
    pub text: String,
    /// Where to anchor the tooltip.
    pub at: Rect,
}
enum Op {
    Fill(Rect, f32, Color),
    Line(Point, Point, Color, f32),
    Path(
        OnceCell<Option<ID2D1PathGeometry>>,
        Vec<Seg>,
        Option<Color>,
        Option<(Color, f32)>,
    ),
    Dot(Point, f32, Color, Option<Color>),
    Text(TextLayout, Point, Color),
    /// Rotated a quarter turn against the clock about its centre.
    Side(TextLayout, Point, Color),
}
enum Area {
    Box(Rect),
    Point(Point, f32),
    Slice {
        c: Point,
        r0: f32,
        r1: f32,
        a0: f32,
        a1: f32,
    },
}
pub struct Plan {
    pub size: (f32, f32),
    /// The area between the axes.
    pub plot: Rect,
    ops: Vec<Op>,
    marks: Vec<(usize, usize, Area, String)>,
}
/// Lays out and paints in one call.
pub fn render(p: &Painter, r: Rect, c: &Chart, look: &Look) {
    Plan::new(c, r.w, r.h, look).paint(p, pt(r.x, r.y))
}
struct Scale {
    lo: f64,
    hi: f64,
    ticks: Vec<f64>,
}
impl Scale {
    fn new(min: f64, max: f64, axis: &crate::Axis, want: f64) -> Scale {
        let (mut min, mut max) = (axis.min.unwrap_or(min), axis.max.unwrap_or(max));
        if !(max - min).is_finite() {
            (min, max) = (0., 1.)
        }
        if max - min < min.abs() * 1e-12 + 1e-300 {
            max = min + (min.abs() * 0.05).max(1.)
        }
        let step = axis
            .major
            .filter(|s| *s > 0. && (max - min) / s < 200.)
            .unwrap_or_else(|| {
                let raw = (max - min) / want.max(1.);
                let pow = 10f64.powf(raw.log10().floor());
                let e = raw / pow;
                let k = if e >= 7.5 {
                    10.
                } else if e >= 3.5 {
                    5.
                } else if e >= 1.5 {
                    2.
                } else {
                    1.
                };
                (k * pow).max(f64::MIN_POSITIVE)
            });
        let lo = axis.min.unwrap_or((min / step + 1e-9).floor() * step);
        let hi = axis.max.unwrap_or((max / step - 1e-9).ceil() * step);
        let first = (lo / step - 1e-9).ceil() * step;
        let ticks = (0..=200)
            .map(|i| {
                numfmt::round_half_up(
                    first + i as f64 * step,
                    (2. - step.log10().floor()).clamp(0., 15.) as i32,
                )
            })
            .take_while(|v| *v <= hi + step * 1e-6)
            .collect();
        Scale { lo, hi, ticks }
    }
    fn at(&self, v: f64) -> f32 {
        ((v - self.lo) / (self.hi - self.lo)).clamp(-0.02, 1.02) as f32
    }
}
struct Builder<'a> {
    c: &'a Chart,
    look: &'a Look,
    ops: Vec<Op>,
    marks: Vec<(usize, usize, Area, String)>,
}
impl Builder<'_> {
    fn layout(&self, s: &str, size: f32, weight: u16, max: f32) -> TextLayout {
        // Lay out once unconstrained: most labels fit and keep their natural width.
        let st = Style {
            weight,
            ..Style::new(&self.look.family, size)
        };
        let rtl = first_strong(s).unwrap_or(false);
        let l = TextLayout::plain(
            s,
            &st,
            &Para {
                rtl,
                ..Default::default()
            },
        );
        if l.width <= max {
            return l;
        }
        TextLayout::plain(
            s,
            &st,
            &Para {
                width: max.max(8.),
                rtl,
                align: Align::Center,
                ellipsis: true,
                ..Default::default()
            },
        )
    }
    /// `k` places the text against the point: 0 starts there, 0.5 centres, 1 ends there.
    fn put(&mut self, l: TextLayout, x: f32, y: f32, k: f32, c: Color) {
        let at = pt(x - l.width * k - l.left, y - l.height / 2.);
        self.ops.push(Op::Text(l, at, c))
    }
    fn text(&mut self, s: &str, x: f32, y: f32, k: f32, max: f32) {
        if !s.is_empty() {
            let l = self.layout(s, self.look.size, 400, max);
            self.put(l, x, y, k, self.look.muted)
        }
    }
    fn path(&mut self, segs: Vec<Seg>, fill: Option<Color>, stroke: Option<(Color, f32)>) {
        self.ops.push(Op::Path(OnceCell::new(), segs, fill, stroke))
    }
    fn value(&self, v: f64, format: &str) -> String {
        let code = if !numfmt::is_general(format) {
            format
        } else if v.abs() >= 1000. {
            "#,##0.##"
        } else {
            "General"
        };
        numfmt::number_text(
            v,
            code,
            &numfmt::Options {
                max_len: 9,
                arabic: self.look.arabic,
                arabic_digits: self.look.arabic_digits,
            },
        )
        .text
        .trim()
        .into()
    }
    fn share(&self, v: f64) -> String {
        self.value(v, if v < 0.1 && v > 0. { "0.0%" } else { "0%" })
    }
    fn tip(&self, s: usize, i: usize, v: f64, share: Option<f64>) -> String {
        let c = self.c;
        let name = c.series_name(s, self.look.arabic);
        let v = self.value(v, &c.series[s].format);
        let mut t = if c.kind.round() {
            format!("{}: {v}", c.category(i))
        } else {
            format!("{name} · {}: {v}", c.category(i))
        };
        if let Some(p) = share {
            t.push_str(&format!(" ({})", self.share(p)))
        }
        t
    }
    fn label(&self, s: usize, i: usize, v: f64, share: Option<f64>) -> String {
        let l = self.c.labels;
        let mut t = vec![];
        if l.series {
            t.push(self.c.series_name(s, self.look.arabic))
        }
        if l.category {
            t.push(self.c.category(i))
        }
        if l.value {
            t.push(self.value(v, &self.c.series[s].format))
        }
        if let (true, Some(p)) = (l.percent, share) {
            t.push(self.share(p))
        }
        t.join(" · ")
    }
    fn legend(&mut self, mut r: Rect) -> Rect {
        let c = self.c;
        let items: Vec<(String, Color, bool)> = if c.kind.round() {
            (0..c.len())
                .take(60)
                .map(|i| (c.category(i), c.point_color(i), false))
                .collect()
        } else {
            (0..c.series.len())
                .take(60)
                .map(|i| {
                    let k = c.series[i].kind.unwrap_or(c.kind);
                    (
                        c.series_name(i, self.look.arabic),
                        c.series_color(i),
                        k == Kind::Line,
                    )
                })
                .collect()
        };
        let row = self.look.size * 1.75;
        let sw = self.look.size * 0.85;
        let gap = self.look.size * 1.3;
        let side = matches!(c.legend, Legend::Left | Legend::Right);
        let max = if side { r.w * 0.32 } else { r.w * 0.6 } - sw - 6.;
        let ls: Vec<_> = items
            .iter()
            .map(|i| (self.layout(&i.0, self.look.size, 400, max), i.1, i.2))
            .collect();
        let w = |l: &TextLayout| sw + 6. + l.width;
        let place = |b: &mut Self, l: TextLayout, color: Color, line: bool, x: f32, y: f32| {
            let (total, cy) = (w(&l), y + row / 2.);
            let sx = if c.rtl { x + total - sw } else { x };
            if line {
                b.ops
                    .push(Op::Fill(rect(sx - 2., cy - 1.2, sw + 4., 2.4), 1.2, color))
            } else {
                b.ops
                    .push(Op::Fill(rect(sx, cy - sw / 2., sw, sw), 2., color))
            }
            let tx = if c.rtl { x } else { x + sw + 6. };
            let m = b.look.muted;
            b.put(l, tx, cy, 0., m)
        };
        if side {
            let lw = ls.iter().map(|l| w(&l.0)).fold(0., f32::max);
            let n = ((r.h / row) as usize).max(1);
            let x = if c.legend == Legend::Right {
                r.right() - lw
            } else {
                r.x
            };
            let count = ls.len().min(n);
            let mut y = r.y + (r.h - count as f32 * row) / 2.;
            for (l, color, line) in ls.into_iter().take(n) {
                let x = if c.rtl { x + lw - w(&l) } else { x };
                place(self, l, color, line, x, y);
                y += row
            }
            if c.legend == Legend::Left {
                r.x += lw + 12.
            }
            r.w -= lw + 12.;
            return r;
        }
        let mut rows: Vec<Vec<_>> = vec![vec![]];
        let mut used = 0.;
        for l in ls {
            let k = w(&l.0) + gap;
            if used + k - gap > r.w && !rows[rows.len() - 1].is_empty() {
                rows.push(vec![]);
                used = 0.
            }
            used += k;
            rows.last_mut().unwrap().push(l)
        }
        rows.truncate(((r.h * 0.4 / row) as usize).max(1));
        let h = rows.len() as f32 * row;
        let top = c.legend == Legend::Top;
        let mut y = if top { r.y } else { r.bottom() - h };
        for v in rows {
            let total: f32 = v.iter().map(|l| w(&l.0) + gap).sum::<f32>() - gap;
            let mut x = r.x + (r.w - total) / 2.;
            if c.rtl {
                x += total
            }
            for (l, color, line) in v {
                let k = w(&l);
                if c.rtl {
                    x -= k;
                    place(self, l, color, line, x, y);
                    x -= gap
                } else {
                    place(self, l, color, line, x, y);
                    x += k + gap
                }
            }
            y += row
        }
        if top {
            r.y += h + 8.
        }
        r.h -= h + 8.;
        r
    }
    fn pie(&mut self, r: Rect) {
        let c = self.c;
        let outer = (r.w.min(r.h) / 2. - 4.).max(8.);
        let mid = r.center();
        // Excel nests further series as rings; a pie shows the first one only.
        let rings = if c.kind == Kind::Pie {
            1
        } else {
            c.series.len().clamp(1, 8)
        };
        let hole = if c.kind == Kind::Pie {
            0.
        } else {
            outer * c.hole.clamp(10, 90) as f32 / 100.
        };
        let thick = (outer - hole) / rings as f32;
        let edge = self.look.background.unwrap_or(Color::WHITE);
        for s in 0..rings.min(c.series.len()) {
            let v: Vec<f64> = c.series[s]
                .values
                .iter()
                .map(|v| v.unwrap_or(0.).max(0.))
                .collect();
            let sum: f64 = v.iter().sum();
            if sum <= 0. || !sum.is_finite() {
                continue;
            }
            let (r0, r1) = (hole + thick * s as f32, hole + thick * (s + 1) as f32);
            let mut a = 0f32;
            for (i, v) in v.iter().enumerate() {
                let share = v / sum;
                if share <= 0. {
                    continue;
                }
                let (a0, a1) = (a, a + share as f32 * std::f32::consts::TAU);
                a = a1;
                let color = c.point_color(i);
                self.path(
                    slice(mid, r0, r1, a0, a1),
                    Some(color),
                    (share < 0.9999).then_some((edge, 1.5)),
                );
                self.marks.push((
                    s,
                    i,
                    Area::Slice {
                        c: mid,
                        r0,
                        r1,
                        a0,
                        a1,
                    },
                    self.tip(s, i, *v, Some(share)),
                ));
                let t = if c.labels.any() {
                    self.label(s, i, *v, Some(share))
                } else if share > 0.06 {
                    self.value(share, "0%")
                } else {
                    continue;
                };
                let k = if r0 > 0. { (r0 + r1) / 2. } else { r1 * 0.66 };
                let m = (a0 + a1) / 2.;
                let room = if r0 > 0. { thick - 4. } else { r1 * 0.7 };
                let l = self.layout(&t, self.look.size, 600, room.max(24.));
                if l.width > (a1 - a0) * k * 1.15 && share < 0.5 {
                    continue;
                }
                let ink = if color.luminance() > 0.45 {
                    rgb(0x17262E)
                } else {
                    Color::WHITE
                };
                self.put(l, mid.x + k * m.sin(), mid.y - k * m.cos(), 0.5, ink);
            }
        }
    }
    fn kind(&self, s: usize) -> Kind {
        match (self.c.kind, self.c.series[s].kind) {
            (
                Kind::Column | Kind::Line | Kind::Area,
                Some(k @ (Kind::Column | Kind::Line | Kind::Area)),
            ) => k,
            (k, _) => k,
        }
    }
    /// Bottom and top of a value after stacking.
    fn spans(&self) -> Vec<Vec<Option<(f64, f64)>>> {
        let c = self.c;
        let n = c.len();
        let stacked = c.grouping != Grouping::Clustered && c.kind != Kind::Scatter;
        let mut acc: std::collections::HashMap<(Kind, bool, usize), (f64, f64)> =
            Default::default();
        let mut total: std::collections::HashMap<(Kind, bool, usize), f64> = Default::default();
        if c.grouping == Grouping::Percent {
            for (s, x) in c.series.iter().enumerate() {
                for i in 0..n {
                    *total.entry((self.kind(s), x.secondary, i)).or_default() +=
                        x.values.get(i).copied().flatten().unwrap_or(0.).abs()
                }
            }
        }
        (0..c.series.len())
            .map(|s| {
                (0..n)
                    .map(|i| {
                        let x = &c.series[s];
                        let k = (self.kind(s), x.secondary, i);
                        let mut v = x
                            .values
                            .get(i)
                            .copied()
                            .flatten()
                            .filter(|v| v.is_finite())?;
                        if !stacked {
                            return Some((0., v));
                        }
                        if let Some(t) = total.get(&k) {
                            v = if *t > 0. { v / t } else { 0. }
                        }
                        let e = acc.entry(k).or_default();
                        let a = if v < 0. { &mut e.1 } else { &mut e.0 };
                        let from = *a;
                        *a += v;
                        Some((from, *a))
                    })
                    .collect()
            })
            .collect()
    }
    fn axes(&mut self, mut r: Rect) -> Rect {
        let c = self.c;
        let sz = self.look.size;
        let (bar, scatter) = (c.kind == Kind::Bar, c.kind == Kind::Scatter);
        let percent = c.grouping == Grouping::Percent && !scatter;
        let n = c.len().max(1);
        let spans = self.spans();
        let range = |second: bool| {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for (s, v) in spans.iter().enumerate() {
                if c.series[s].secondary != second {
                    continue;
                }
                let zero = !matches!(self.kind(s), Kind::Line | Kind::Scatter)
                    || c.grouping != Grouping::Clustered;
                for (a, b) in v.iter().flatten() {
                    lo = lo.min(*b);
                    hi = hi.max(*b);
                    if zero {
                        lo = lo.min(a.min(0.));
                        hi = hi.max(a.max(0.))
                    }
                }
            }
            if lo > hi {
                (0., 1.)
            } else {
                (lo, hi)
            }
        };
        let first = !c.series.iter().any(|s| !s.secondary) && !c.series.is_empty();
        let ((lo, hi), range2) = (range(first), range(true));
        let has2 = !bar
            && !scatter
            && c.series.iter().any(|s| s.secondary)
            && c.series.iter().any(|s| !s.secondary);
        let title =
            |b: &Self, s: &str, max: f32| (!s.is_empty()).then(|| b.layout(s, sz, 500, max));
        // Titles first: they reserve space outside the tick labels.
        let (bottom_t, side_t) = if bar {
            (&c.y.title, &c.x.title)
        } else {
            (&c.x.title, &c.y.title)
        };
        let side_title = title(self, side_t, r.h * 0.9);
        let bottom_title = title(self, bottom_t, r.w * 0.9);
        let end_title = title(self, &c.y2.title, r.h * 0.9).filter(|_| has2);
        let th = sz * 1.6;
        let start_left = !c.rtl;
        let muted = self.look.muted;
        let side = |b: &mut Self, l: TextLayout, r: &mut Rect, left: bool| {
            let x = if left {
                r.x + th / 2.
            } else {
                r.right() - th / 2.
            };
            let y = r.center().y;
            b.ops.push(Op::Side(l, pt(x, y), muted));
            if left {
                r.x += th + 2.
            }
            r.w -= th + 2.
        };
        let mut bottom = 0.;
        if let Some(l) = bottom_title {
            let (x, y) = (r.center().x, r.bottom() - th / 2.);
            self.put(l, x, y, 0.5, muted);
            bottom += th
        }
        if let Some(l) = side_title {
            side(self, l, &mut r, start_left)
        }
        if let Some(l) = end_title {
            side(self, l, &mut r, !start_left)
        }
        r.h -= bottom;
        let want = if bar {
            (r.w / 90.).clamp(2., 7.)
        } else {
            (r.h / 46.).clamp(2., 7.)
        } as f64;
        let ys = Scale::new(lo, hi, &c.y, want);
        let y2 = has2.then(|| Scale::new(range2.0, range2.1, &c.y2, want));
        let fmt = |axis: &crate::Axis, second: bool| {
            if !axis.format.is_empty() {
                axis.format.clone()
            } else if percent {
                "0%".into()
            } else {
                c.series
                    .iter()
                    .find(|s| s.secondary == second)
                    .or(c.series.first())
                    .map(|s| s.format.clone())
                    .unwrap_or_default()
            }
        };
        let tick = |b: &Self, v: f64, f: &str| {
            let s = b.value(v, f);
            b.layout(&s, sz, 400, 120.)
        };
        let (f1, f2) = (fmt(&c.y, false), fmt(&c.y2, true));
        let yl: Vec<_> = if c.y.hidden {
            vec![]
        } else {
            ys.ticks.iter().map(|t| tick(self, *t, &f1)).collect()
        };
        let y2l: Vec<_> = match &y2 {
            Some(s) if !c.y2.hidden => s.ticks.iter().map(|t| tick(self, *t, &f2)).collect(),
            _ => vec![],
        };
        let widest = |v: &[TextLayout]| v.iter().map(|l| l.width).fold(0., f32::max);
        let row = sz * 1.7;
        // Room for the labels beside the plot.
        let cat_w = if bar && !c.x.hidden {
            (0..n.min(200))
                .map(|i| self.layout(&c.category(i), sz, 400, r.w * 0.3).width)
                .fold(0., f32::max)
        } else {
            0.
        };
        let beside = if bar { cat_w } else { widest(&yl) } + 8.;
        let far = if y2l.is_empty() {
            4.
        } else {
            widest(&y2l) + 8.
        };
        let mut plot = r;
        plot.w -= beside + far;
        plot.x += if start_left { beside } else { far };
        let labels_below = if bar { !c.y.hidden } else { !c.x.hidden };
        plot.y += sz * 0.6;
        plot.h -= sz * 0.6 + if labels_below { row } else { 4. };
        plot.w = plot.w.max(10.);
        plot.h = plot.h.max(10.);
        let grid = self.look.grid;
        let hx = |k: f32| {
            if c.rtl {
                plot.right() - k * plot.w
            } else {
                plot.x + k * plot.w
            }
        };
        let vy = |s: &Scale, v: f64| plot.bottom() - s.at(v) * plot.h;
        let zero_at = ys.lo.max(0f64.min(ys.hi));
        for (i, t) in ys.ticks.iter().enumerate() {
            let strong = *t == 0.;
            let color = if strong { muted } else { grid };
            if bar {
                let x = hx(ys.at(*t));
                if c.y.grid || strong {
                    self.ops
                        .push(Op::Line(pt(x, plot.y), pt(x, plot.bottom()), color, 1.))
                }
                if let Some(l) = yl.get(i) {
                    self.put(l.clone(), x, plot.bottom() + row * 0.6, 0.5, muted)
                }
            } else {
                let y = vy(&ys, *t);
                if c.y.grid || strong {
                    self.ops
                        .push(Op::Line(pt(plot.x, y), pt(plot.right(), y), color, 1.))
                }
                if let Some(l) = yl.get(i) {
                    let (x, k) = if start_left {
                        (plot.x - 6., 1.)
                    } else {
                        (plot.right() + 6., 0.)
                    };
                    self.put(l.clone(), x, y, k, muted)
                }
            }
        }
        if let Some(s) = &y2 {
            for (l, t) in y2l.iter().zip(&s.ticks) {
                let (x, k) = if start_left {
                    (plot.right() + 6., 0.)
                } else {
                    (plot.x - 6., 1.)
                };
                self.put(l.clone(), x, vy(s, *t), k, muted)
            }
        }
        let bg = self.look.background.unwrap_or(Color::WHITE);
        if scatter {
            let xs: Vec<f64> = c
                .series
                .iter()
                .flat_map(|s| s.x.iter().flatten().copied())
                .filter(|v| v.is_finite())
                .collect();
            let (a, b) = if xs.is_empty() {
                (1., n as f64)
            } else {
                xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| {
                    (a.0.min(*v), a.1.max(*v))
                })
            };
            let sx = Scale::new(a, b, &c.x, (plot.w / 80.).clamp(2., 8.) as f64);
            for t in &sx.ticks {
                let x = hx(sx.at(*t));
                if c.x.grid || c.y.grid {
                    self.ops
                        .push(Op::Line(pt(x, plot.y), pt(x, plot.bottom()), grid, 1.))
                }
                if !c.x.hidden {
                    let l = tick(self, *t, &c.x.format);
                    self.put(l, x, plot.bottom() + row * 0.6, 0.5, muted)
                }
            }
            for (s, v) in c.series.iter().enumerate() {
                let color = c.series_color(s);
                for (i, y) in v
                    .values
                    .iter()
                    .enumerate()
                    .filter_map(|(i, y)| Some((i, (*y)?)))
                {
                    let x = match v.x.get(i) {
                        Some(x) => *x,
                        None if v.x.is_empty() => Some(i as f64 + 1.),
                        None => None,
                    };
                    let Some(x) = x.filter(|x| x.is_finite() && y.is_finite()) else {
                        continue;
                    };
                    let at = pt(hx(sx.at(x)), vy(&ys, y));
                    self.ops.push(Op::Dot(at, 4.6, color.alpha(0.88), Some(bg)));
                    let t = format!(
                        "{}: ({}, {})",
                        c.series_name(s, self.look.arabic),
                        self.value(x, &c.x.format),
                        self.value(y, &v.format)
                    );
                    self.marks.push((s, i, Area::Point(at, 9.), t));
                    if c.labels.any() {
                        let l = self.label(s, i, y, None);
                        self.text(&l, at.x, at.y - sz, 0.5, 120.)
                    }
                }
            }
            return plot;
        }
        let band = if bar { plot.h } else { plot.w } / n as f32;
        let mid = |i: usize| {
            let k = (i as f32 + 0.5) / n as f32;
            if bar {
                plot.y + plot.h * if c.top_down { k } else { 1. - k }
            } else {
                hx(k)
            }
        };
        if !c.x.hidden {
            if bar {
                let step = (row / band).ceil().max(1.) as usize;
                for i in (0..n).step_by(step) {
                    let l = self.layout(&c.category(i), sz, 400, cat_w.max(8.));
                    let (x, k) = if start_left {
                        (plot.x - 6., 1.)
                    } else {
                        (plot.right() + 6., 0.)
                    };
                    self.put(l, x, mid(i), k, muted)
                }
            } else {
                // Skip labels only as much as their real width needs.
                let sample = (0..n)
                    .step_by((n / 40).max(1))
                    .map(|i| self.layout(&c.category(i), sz, 400, 110.).width);
                let w = sample.fold(0., f32::max) + 8.;
                let step = if w <= band {
                    1
                } else {
                    ((w.min(84.)) / band).ceil().max(1.) as usize
                };
                for i in (0..n).step_by(step) {
                    let l = self.layout(&c.category(i), sz, 400, band * step as f32 - 6.);
                    self.put(l, mid(i), plot.bottom() + row * 0.6, 0.5, muted)
                }
            }
        }
        let scale = |s: usize| match &y2 {
            Some(y) if c.series[s].secondary => y,
            _ => &ys,
        };
        // Areas behind columns behind lines.
        let mut order: Vec<usize> = (0..c.series.len()).collect();
        order.sort_by_key(|s| match self.kind(*s) {
            Kind::Area => 0,
            Kind::Line => 2,
            _ => 1,
        });
        let cols: Vec<usize> = (0..c.series.len())
            .filter(|s| matches!(self.kind(*s), Kind::Column | Kind::Bar))
            .collect();
        let stacked = c.grouping != Grouping::Clustered;
        let slots = if stacked { 1 } else { cols.len().max(1) } as f32;
        let thick = band / (slots + c.gap.min(500) as f32 / 100.);
        for s in order {
            let color = c.series_color(s);
            let sc = scale(s);
            match self.kind(s) {
                k @ (Kind::Column | Kind::Bar) => {
                    let slot = if stacked {
                        0.
                    } else {
                        cols.iter().position(|x| *x == s).unwrap_or(0) as f32
                    };
                    let space = if stacked || thick < 5. {
                        0.
                    } else {
                        (thick * 0.08).min(2.)
                    };
                    for (i, sp) in spans[s].iter().enumerate() {
                        let Some((a, b)) = *sp else { continue };
                        let off = (slot - slots / 2.) * thick + space / 2.;
                        let (v0, v1) = (sc.at(if stacked { a } else { zero_at }), sc.at(b));
                        let raw = c.series[s].values[i].unwrap_or(0.);
                        let q = if k == Kind::Bar {
                            let (x0, x1) = (hx(v0), hx(v1));
                            rect(x0.min(x1), mid(i) + off, (x0 - x1).abs(), thick - space)
                        } else {
                            let (y0, y1) =
                                (plot.bottom() - v0 * plot.h, plot.bottom() - v1 * plot.h);
                            let x = if c.rtl {
                                mid(i) - off - thick + space
                            } else {
                                mid(i) + off
                            };
                            rect(x, y0.min(y1), thick - space, (y0 - y1).abs())
                        };
                        let fill = c
                            .points
                            .get(i)
                            .copied()
                            .flatten()
                            .filter(|_| c.series.len() == 1)
                            .unwrap_or(color);
                        if raw != 0. {
                            let radius = if stacked || thick < 6. {
                                0.
                            } else {
                                2.5f32.min(q.w / 3.).min(q.h / 3.)
                            };
                            // Square at the baseline, rounded at the value.
                            self.ops.push(Op::Fill(q, radius, fill));
                            if radius > 0. {
                                let near0 = if k == Kind::Bar {
                                    let w = radius.min(q.w);
                                    rect(
                                        if hx(v0) < hx(v1) { q.x } else { q.right() - w },
                                        q.y,
                                        w,
                                        q.h,
                                    )
                                } else {
                                    let h = radius.min(q.h);
                                    rect(q.x, if v1 >= v0 { q.bottom() - h } else { q.y }, q.w, h)
                                };
                                self.ops.push(Op::Fill(near0, 0., fill))
                            }
                            if stacked && a != 0. {
                                let (p, e) = if k == Kind::Bar {
                                    (pt(hx(v0), q.y), pt(hx(v0), q.bottom()))
                                } else {
                                    (
                                        pt(q.x, plot.bottom() - v0 * plot.h),
                                        pt(q.right(), plot.bottom() - v0 * plot.h),
                                    )
                                };
                                self.ops.push(Op::Line(p, e, bg, 1.))
                            }
                        }
                        // Short bars still need a comfortable target.
                        let area = if k == Kind::Bar && q.w < 4. {
                            rect(q.x - 2., q.y, 4., q.h)
                        } else if q.h < 4. {
                            rect(q.x, q.y - 2., q.w, q.h + 4.)
                        } else {
                            q
                        };
                        let share = percent.then_some((b - a).abs());
                        self.marks
                            .push((s, i, Area::Box(area), self.tip(s, i, raw, share)));
                        if c.labels.any() {
                            let t = self.label(s, i, raw, share);
                            let l = self.layout(
                                &t,
                                sz * 0.95,
                                500,
                                if k == Kind::Bar {
                                    160.
                                } else {
                                    (band * 1.1).max(30.)
                                },
                            );
                            if stacked {
                                if q.w > l.width + 2. && q.h > sz * 1.2 {
                                    let ink = if fill.luminance() > 0.45 {
                                        rgb(0x17262E)
                                    } else {
                                        Color::WHITE
                                    };
                                    self.put(l, q.center().x, q.center().y, 0.5, ink)
                                }
                            } else if k == Kind::Bar {
                                let right = hx(v1) >= hx(v0);
                                let (x, k) = if right {
                                    (q.right() + 5., 0.)
                                } else {
                                    (q.x - 5., 1.)
                                };
                                self.put(l, x, q.center().y, k, self.look.text)
                            } else {
                                let y = if raw < 0. {
                                    q.bottom() + sz * 0.75
                                } else {
                                    q.y - sz * 0.75
                                };
                                self.put(l, q.center().x, y, 0.5, self.look.text)
                            }
                        }
                    }
                }
                k => {
                    let pts: Vec<Option<(Point, f32)>> = spans[s]
                        .iter()
                        .enumerate()
                        .map(|(i, v)| {
                            let (a, b) = (*v)?;
                            let base = if stacked { a } else { zero_at };
                            Some((pt(mid(i), vy(sc, b)), vy(sc, base)))
                        })
                        .collect();
                    for run in pts.split(|p| p.is_none()).filter(|r| !r.is_empty()) {
                        let top: Vec<Point> = run.iter().flatten().map(|p| p.0).collect();
                        if k == Kind::Area {
                            let mut segs = curve(&top, c.smooth);
                            let base: Vec<Point> =
                                run.iter().flatten().rev().map(|p| pt(p.0.x, p.1)).collect();
                            let mut back = curve(&base, c.smooth && stacked);
                            if let Some(Seg::Move(p)) = back.first().copied() {
                                back[0] = Seg::Line(p)
                            }
                            segs.append(&mut back);
                            segs.push(Seg::Close);
                            self.path(
                                segs,
                                Some(color.alpha(if stacked { 0.72 } else { 0.22 })),
                                None,
                            )
                        }
                        if top.len() == 1 {
                            self.ops.push(Op::Dot(top[0], 3.4, color, None))
                        }
                        self.path(curve(&top, c.smooth), None, Some((color, 2.2)))
                    }
                    let dots = c.markers && k == Kind::Line && band >= 14.;
                    for (i, p) in pts.iter().enumerate() {
                        let Some((p, _)) = *p else { continue };
                        let raw = c.series[s].values[i].unwrap_or(0.);
                        if dots {
                            self.ops.push(Op::Dot(p, 3.4, bg, Some(color)))
                        }
                        self.marks
                            .push((s, i, Area::Point(p, 10.), self.tip(s, i, raw, None)));
                        if c.labels.any() {
                            let t = self.label(s, i, raw, None);
                            let l = self.layout(&t, sz * 0.95, 500, (band * 1.4).max(30.));
                            self.put(l, p.x, p.y - sz * 1.05, 0.5, self.look.text)
                        }
                    }
                }
            }
        }
        plot
    }
}
fn polar(c: Point, r: f32, a: f32) -> Point {
    pt(c.x + r * a.sin(), c.y - r * a.cos())
}
/// Clockwise from the top.
fn slice(c: Point, r0: f32, r1: f32, a0: f32, a1: f32) -> Vec<Seg> {
    let n = ((a1 - a0) / 1.2).ceil().max(1.) as usize;
    let d = (a1 - a0) / n as f32;
    let k = 4. / 3. * (d / 4.).tan();
    let mut o = vec![];
    let arc = |r: f32, from: f32, d: f32, k: f32, o: &mut Vec<Seg>| {
        for i in 0..n {
            let (a, b) = (from + d * i as f32, from + d * (i + 1) as f32);
            let (p, q) = (polar(c, r, a), polar(c, r, b));
            let t = |a: f32| pt(a.cos() * k * r, a.sin() * k * r);
            let (u, v) = (t(a), t(b));
            o.push(Seg::Cubic(
                pt(p.x + u.x, p.y + u.y),
                pt(q.x - v.x, q.y - v.y),
                q,
            ))
        }
    };
    o.push(Seg::Move(polar(c, r1, a0)));
    arc(r1, a0, d, k, &mut o);
    if r0 > 0. {
        o.push(Seg::Line(polar(c, r0, a1)));
        arc(r0, a1, -d, -k, &mut o)
    } else {
        o.push(Seg::Line(c))
    }
    o.push(Seg::Close);
    o
}
fn curve(p: &[Point], smooth: bool) -> Vec<Seg> {
    let mut o = vec![];
    for (i, q) in p.iter().enumerate() {
        if i == 0 {
            o.push(Seg::Move(*q))
        } else if smooth && p.len() > 2 {
            let (a, b) = (p[i.saturating_sub(2)], p[i - 1]);
            let d = p.get(i + 1).unwrap_or(q);
            o.push(Seg::Cubic(
                pt(b.x + (q.x - a.x) / 6., b.y + (q.y - a.y) / 6.),
                pt(q.x - (d.x - b.x) / 6., q.y - (d.y - b.y) / 6.),
                *q,
            ))
        } else {
            o.push(Seg::Line(*q))
        }
    }
    o
}
impl Plan {
    pub fn new(c: &Chart, w: f32, h: f32, look: &Look) -> Plan {
        let mut b = Builder {
            c,
            look,
            ops: vec![],
            marks: vec![],
        };
        let mut r = rect(0., 0., w, h);
        if let Some(bg) = look.background {
            b.ops.push(Op::Fill(r, 0., bg))
        }
        let pad = look.size * 1.1;
        r = r.inset(pad.min(w / 8.), pad.min(h / 8.));
        if !c.title.is_empty() {
            let l = b.layout(&c.title, look.size * 1.32, 600, r.w);
            let k = l.height;
            b.put(l, r.center().x, r.y + k / 2., 0.5, look.text);
            r = r.top(k + look.size * 0.7).1
        }
        let mut plot = r;
        if c.is_empty() || w < 40. || h < 40. {
            let s = if look.arabic {
                "لا توجد بيانات لعرضها"
            } else {
                "No data to show"
            };
            let l = b.layout(s, look.size * 1.1, 400, r.w);
            b.put(l, r.center().x, r.center().y, 0.5, look.muted)
        } else {
            if c.legend != Legend::None && w > 160. && h > 110. {
                r = b.legend(r)
            }
            plot = r;
            if c.kind.round() {
                b.pie(r)
            } else {
                plot = b.axes(r)
            }
        }
        Plan {
            size: (w, h),
            plot,
            ops: b.ops,
            marks: b.marks,
        }
    }
    pub fn paint(&self, p: &Painter, at: Point) {
        p.with(gfx::translate(at.x, at.y), |p| {
            for o in &self.ops {
                match o {
                    Op::Fill(r, 0., c) => p.fill(*r, *c),
                    Op::Fill(r, k, c) => p.round(*r, *k, *c),
                    Op::Line(a, b, c, w) => p.line(*a, *b, *c, *w),
                    Op::Path(g, s, f, st) => {
                        if let Some(g) = g.get_or_init(|| gfx::gfx().build_path(s).ok()) {
                            p.geometry(g, *f, st.map(|s| (s.0, s.1, Dash::Solid)))
                        }
                    }
                    Op::Dot(c, r, f, ring) => {
                        let q = |r: f32| rect(c.x - r, c.y - r, 2. * r, 2. * r);
                        if let Some(k) = ring {
                            p.ellipse(q(r + 1.), *k)
                        }
                        p.ellipse(q(if ring.is_some() { r - 0.8 } else { *r }), *f)
                    }
                    Op::Text(l, at, c) => p.text(l, *at, *c),
                    Op::Side(l, at, c) => p.with(gfx::rotate(-90., *at), |p| {
                        p.text(
                            l,
                            pt(at.x - l.width / 2. - l.left, at.y - l.height / 2.),
                            *c,
                        )
                    }),
                }
            }
        })
    }
    /// The mark at a point relative to the chart's corner.
    pub fn hit(&self, q: Point) -> Option<Hit> {
        let mut best: Option<(f32, Hit)> = None;
        for (s, i, a, text) in self.marks.iter().rev() {
            let (d, at) = match a {
                Area::Box(r) if r.contains(q) => (0., *r),
                Area::Point(p, r) => {
                    let d = (p.x - q.x).hypot(p.y - q.y);
                    if d > *r {
                        continue;
                    }
                    (d, rect(p.x - 4., p.y - 4., 8., 8.))
                }
                Area::Slice { c, r0, r1, a0, a1 } => {
                    let (dx, dy) = (q.x - c.x, q.y - c.y);
                    let r = dx.hypot(dy);
                    let t = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
                    if r < *r0 || r > *r1 || t < *a0 || t > *a1 {
                        continue;
                    }
                    let m = polar(*c, (r0 + r1) / 2., (a0 + a1) / 2.);
                    (0., rect(m.x - 4., m.y - 4., 8., 8.))
                }
                _ => continue,
            };
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((
                    d,
                    Hit {
                        series: *s,
                        index: *i,
                        text: text.clone(),
                        at,
                    },
                ))
            }
        }
        best.map(|b| b.1)
    }
    /// Number of marks with data, for tests and accessibility text.
    pub fn marks(&self) -> usize {
        self.marks.len()
    }
}
