//! Where cells are on screen and how they are painted. The grid and the printer share this.
use crate::engine::book::{Book, Table};
use crate::engine::cf::Rules;
use crate::engine::sheet::*;
use crate::engine::style::*;
use crate::engine::value::*;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use warraq_chart::numfmt::Options;
use warraq_ui::gfx::*;
use warraq_ui::text::{self, first_strong, Align, Para, TextLayout};
use warraq_ui::theme::Point;
use warraq_ui::theme::*;

pub const HEAD_H: f32 = 26.;

/// The position of a sheet inside its area. Distances along a row are measured from the start edge,
/// which is the right one on right-to-left sheets.
#[derive(Clone, Copy)]
pub struct Geo {
    pub area: Rect,
    /// Size of the row and column headings.
    pub hw: f32,
    pub hh: f32,
    pub z: f32,
    pub rtl: bool,
    pub freeze: Cell,
    /// Unscaled size of the frozen part.
    pub fx: f64,
    pub fy: f64,
    /// Unscaled scroll position after the frozen part.
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Corner,
    Col(u32),
    Row(u32),
    Cell(Cell),
}
/// One of the up to four parts around the frozen lines.
pub struct Pane {
    pub clip: Rect,
    pub cells: Range,
    pub part: (bool, bool),
}
impl Geo {
    pub fn new(s: &Sheet, area: Rect, scroll: (f64, f64), z: f32) -> Geo {
        let hh = if s.headings { HEAD_H } else { 0. };
        let last = s
            .heights
            .at(scroll.1 + s.heights.offset(s.freeze.r) + (area.h / z) as f64)
            + 1;
        let hw = if s.headings {
            (last.to_string().len() as f32 * 7.5 + 16.).max(46.)
        } else {
            0.
        };
        Geo {
            area,
            hw,
            hh,
            z,
            rtl: s.rtl,
            freeze: s.freeze,
            fx: s.widths.offset(s.freeze.c),
            fy: s.heights.offset(s.freeze.r),
            x: scroll.0,
            y: scroll.1,
        }
    }
    fn col(&self, s: &Sheet, c: u32, frozen: bool) -> f32 {
        let o = s.widths.offset(c) - if frozen { 0. } else { self.x };
        self.hw + (o * self.z as f64) as f32
    }
    fn row(&self, s: &Sheet, r: u32, frozen: bool) -> f32 {
        let o = s.heights.offset(r) - if frozen { 0. } else { self.y };
        self.area.y + self.hh + (o * self.z as f64) as f32
    }
    /// Turns a span measured from the start edge into a rectangle.
    pub fn flip(&self, a: f32, w: f32, y: f32, h: f32) -> Rect {
        let x = if self.rtl {
            self.area.right() - a - w
        } else {
            self.area.x + a
        };
        rect(x, y, w, h)
    }
    /// A range as one part of the view sees it. Parts are named by whether their rows and columns are frozen.
    pub fn rect_in(&self, s: &Sheet, g: Range, part: (bool, bool)) -> Rect {
        let (a, y) = (self.col(s, g.c1, part.1), self.row(s, g.r1, part.0));
        let w = self.col(s, g.c2, part.1) + s.widths.get(g.c2) * self.z - a;
        let h = self.row(s, g.r2, part.0) + s.heights.get(g.r2) * self.z - y;
        self.flip(a, w, y, h)
    }
    /// The rectangle of a range, placed by its first cell.
    pub fn rect(&self, s: &Sheet, g: Range) -> Rect {
        self.rect_in(s, g, (g.r1 < self.freeze.r, g.c1 < self.freeze.c))
    }
    /// The cell area without headings.
    pub fn cells(&self) -> Rect {
        self.flip(
            self.hw,
            (self.area.w - self.hw).max(0.),
            self.area.y + self.hh,
            (self.area.h - self.hh).max(0.),
        )
    }
    pub fn frozen(&self) -> (f32, f32) {
        (
            (self.fx * self.z as f64) as f32,
            (self.fy * self.z as f64) as f32,
        )
    }
    /// The four parts around the frozen lines: clip and visible cells.
    pub fn panes(&self, s: &Sheet) -> Vec<Pane> {
        let (fw, fh) = self.frozen();
        let all = self.cells();
        let (w, h) = (all.w, all.h);
        let mut out = vec![];
        let cols = [
            (self.freeze.c > 0).then(|| (0., fw.min(w), 0, self.freeze.c - 1)),
            (w > fw).then(|| {
                let a = s.widths.at(self.x + self.fx).max(self.freeze.c);
                (
                    fw,
                    w - fw,
                    a,
                    s.widths
                        .at(self.x + self.fx + ((w - fw) / self.z) as f64)
                        .max(a),
                )
            }),
        ];
        let rows = [
            (self.freeze.r > 0).then(|| (0., fh.min(h), 0, self.freeze.r - 1)),
            (h > fh).then(|| {
                let a = s.heights.at(self.y + self.fy).max(self.freeze.r);
                (
                    fh,
                    h - fh,
                    a,
                    s.heights
                        .at(self.y + self.fy + ((h - fh) / self.z) as f64)
                        .max(a),
                )
            }),
        ];
        for (k, (y, h, r1, r2)) in rows
            .into_iter()
            .enumerate()
            .filter_map(|(k, r)| Some((k, r?)))
        {
            for (j, (x, w, c1, c2)) in cols
                .into_iter()
                .enumerate()
                .filter_map(|(j, c)| Some((j, c?)))
            {
                out.push(Pane {
                    clip: self.flip(self.hw + x, w, all.y + y, h),
                    cells: range(r1, c1, r2, c2),
                    part: (k == 0, j == 0),
                });
            }
        }
        out
    }
    /// Distance from the start edge.
    pub fn along(&self, x: f32) -> f32 {
        if self.rtl {
            self.area.right() - x
        } else {
            x - self.area.x
        }
    }
    pub fn col_at(&self, s: &Sheet, x: f32) -> u32 {
        let a = ((self.along(x) - self.hw) / self.z) as f64;
        s.widths.at(if a < self.fx { a } else { a + self.x })
    }
    pub fn row_at(&self, s: &Sheet, y: f32) -> u32 {
        let a = ((y - self.area.y - self.hh) / self.z) as f64;
        s.heights.at(if a < self.fy { a } else { a + self.y })
    }
    pub fn hit(&self, s: &Sheet, p: Point) -> Place {
        match (self.along(p.x) < self.hw, p.y < self.area.y + self.hh) {
            (true, true) => Place::Corner,
            (true, _) => Place::Row(self.row_at(s, p.y)),
            (_, true) => Place::Col(self.col_at(s, p.x)),
            _ => Place::Cell(cell(self.row_at(s, p.y), self.col_at(s, p.x))),
        }
    }
    /// The heading border under the pointer, as (is a row, its number).
    pub fn edge(&self, s: &Sheet, p: Point, reach: f32) -> Option<(bool, u32)> {
        let near = |rows: bool| {
            let (z, i) = if rows {
                (&s.heights, self.row_at(s, p.y))
            } else {
                (&s.widths, self.col_at(s, p.x))
            };
            let g = if rows {
                range(i, 0, i, 0)
            } else {
                range(0, i, 0, i)
            };
            let r = self.rect(s, g);
            let (from, to) = if rows {
                (p.y - r.y, r.bottom() - p.y)
            } else if self.rtl {
                (r.right() - p.x, p.x - r.x)
            } else {
                (p.x - r.x, r.right() - p.x)
            };
            if to.abs() <= reach.min(r.w.min(r.h).max(12.) / 3.) {
                Some((rows, i))
            } else if from.abs() <= reach && i > 0 {
                // The border before a line belongs to the one before it, hidden lines included.
                Some((
                    rows,
                    if z.get(i - 1) == 0. {
                        i - 1
                    } else {
                        z.prev_visible(i)?
                    },
                ))
            } else {
                None
            }
        };
        match self.hit(s, p) {
            Place::Row(_) => near(true),
            Place::Col(_) => near(false),
            _ => None,
        }
    }
}

/// Finished text layouts, kept while they stay in use.
#[derive(Default)]
pub struct Texts {
    map: RefCell<HashMap<u64, (TextLayout, u32)>>,
    frame: std::cell::Cell<u32>,
}
impl Texts {
    pub fn tick(&self) {
        let now = self.frame.get().wrapping_add(1);
        self.frame.set(now);
        if now.is_multiple_of(32) {
            self.map
                .borrow_mut()
                .retain(|_, v| now.wrapping_sub(v.1) < 64);
        }
    }
    pub fn clear(&self) {
        self.map.borrow_mut().clear();
    }
    pub fn get(&self, s: &str, st: &text::Style, para: &Para) -> TextLayout {
        let mut h = std::hash::DefaultHasher::new();
        s.hash(&mut h);
        st.family.hash(&mut h);
        (
            st.size.to_bits(),
            st.weight,
            st.italic,
            st.underline,
            st.strike,
            para.width.to_bits(),
            para.rtl,
            para.wrap,
            para.align as u8,
        )
            .hash(&mut h);
        let now = self.frame.get();
        let e = &mut *self.map.borrow_mut();
        let e = e
            .entry(h.finish())
            .or_insert_with(|| (TextLayout::plain(s, st, para), now));
        e.1 = now;
        e.0.clone()
    }
}

pub fn family(b: &Book, s: &Style) -> Arc<str> {
    s.font
        .clone()
        .or_else(|| b.font.clone())
        .unwrap_or_else(|| UI_FONT.into())
}
/// Font size in pixels at 100%.
pub fn font_px(b: &Book, s: &Style) -> f32 {
    pt_size(b, s) * 96. / 72.
}
pub fn pt_size(b: &Book, s: &Style) -> f32 {
    (if s.size == 0 { b.size } else { s.size }) as f32 / 2.
}
pub fn text_style(b: &Book, s: &Style, z: f32) -> text::Style {
    text::Style {
        weight: if s.bold { 700 } else { 400 },
        italic: s.italic,
        underline: s.underline > 0,
        strike: s.strike,
        ..text::Style::new(&family(b, s), font_px(b, s) * z)
    }
}
pub fn to_color(c: u32) -> Color {
    rgb(c & 0xFFFFFF)
}
/// How a table looks at one row.
pub fn table_look(b: &Book, t: &Table, r: u32) -> Overlay {
    let n: u32 = t
        .style
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .unwrap_or(2);
    let plain = t.style.contains("Light") && !(8..15).contains(&n);
    let base = match n.max(1).wrapping_sub(1) % 7 {
        0 => 0x595959,
        k => b.theme[3 + k as usize],
    };
    let mut o = Overlay::default();
    if t.style.is_empty() {
        return o;
    }
    if t.headers && r == t.range.r1 {
        o.bold = Some(true);
        if !plain {
            (o.fill, o.color) = (Some(base), Some(0xFFFFFF));
        }
    } else if t.totals && r == t.range.r2 {
        o.bold = Some(true);
    } else if t.stripes && (r - t.range.r1 - t.headers as u32).is_multiple_of(2) {
        o.fill = Some(base | BAND);
    }
    o
}
/// Marks a fill that is laid over the sheet at a low strength.
const BAND: u32 = 1 << 31;

pub struct Paint<'a> {
    pub p: &'a Painter,
    pub b: &'a Book,
    pub i: usize,
    pub rules: &'a Rules,
    pub t: &'a Theme,
    pub z: f32,
    pub arabic: bool,
    pub texts: &'a Texts,
    /// Draw lines between unfilled cells.
    pub grid: bool,
    /// Show formulas instead of their results.
    pub formulas: bool,
    /// The cell being edited is left empty.
    pub skip: Option<Cell>,
    pub paper: Color,
}
struct Spot {
    r: u32,
    c: u32,
    at: Rect,
    style: Arc<Style>,
    look: Option<crate::engine::cf::Look>,
    fill: Option<Color>,
    value: Value,
    merged: bool,
}
impl Paint<'_> {
    fn sheet(&self) -> &Sheet {
        &self.b.sheets[self.i]
    }
    /// Paints the cells of `g`. `place` gives the rectangle of a range.
    pub fn cells(&self, g: Range, clip: Rect, place: &dyn Fn(Range) -> Rect) {
        let (s, p) = (self.sheet(), self.p);
        let cols: Vec<(u32, Rect)> = (g.c1..=g.c2)
            .filter(|c| s.widths.get(*c) > 0.)
            .map(|c| (c, place(range(g.r1, c, g.r1, c))))
            .collect();
        let rows: Vec<(u32, Rect)> = (g.r1..=g.r2)
            .filter(|r| s.heights.get(*r) > 0.)
            .map(|r| (r, place(range(r, g.c1, r, g.c1))))
            .collect();
        p.push_clip(clip);
        if self.grid {
            let line = if self.t.dark {
                self.t.line
            } else {
                self.t.line_strong.mix(self.paper, 0.5)
            };
            let px = p.px();
            for (_, r) in &rows {
                p.fill(rect(clip.x, p.snap(r.bottom()) - px, clip.w, px), line);
            }
            for (_, c) in &cols {
                let x = if s.rtl {
                    p.snap(c.x)
                } else {
                    p.snap(c.right()) - px
                };
                p.fill(rect(x, clip.y, px, clip.h), line);
            }
        }
        let mut known: HashMap<u32, Arc<Style>> = HashMap::new();
        let mut get = |id: u32| {
            known
                .entry(id)
                .or_insert_with(|| self.b.styles.get(id))
                .clone()
        };
        let merges: Vec<Range> = s.merges.iter().filter(|m| m.meets(&g)).copied().collect();
        let tables: Vec<&Table> = self
            .b
            .tables
            .iter()
            .filter(|t| t.sheet == s.id && t.range.meets(&g))
            .collect();
        let mut spots: Vec<Spot> = Vec::with_capacity(rows.len() * cols.len() / 2);
        let mut push = |r: u32, c: u32, at: Rect, merged: bool| {
            let value = s.value(r, c);
            let id = s.style(r, c);
            let mut style = get(id);
            let table = tables
                .iter()
                .find(|t| t.range.has(r, c))
                .map(|t| table_look(self.b, t, r));
            let look = if self.rules.is_empty() {
                None
            } else {
                self.rules.at(self.b, r, c, &value)
            };
            if id == 0 && table.is_none() && look.is_none() && !merged && value.is_empty() {
                return;
            }
            let mut fill = None;
            if table.is_some() || look.is_some() {
                let mut st = (*style).clone();
                if let Some(mut o) = table {
                    // The table lies under the cell's own look.
                    if let Some(f) = o.fill.take().filter(|_| st.fill.is_none()) {
                        if f & BAND != 0 {
                            fill = Some(self.paper.mix(to_color(f), 0.17));
                        } else {
                            st.fill = Some(f);
                        }
                    }
                    st.color = st.color.or(o.color);
                    st.bold |= o.bold == Some(true);
                }
                if let Some(k) = &look {
                    k.style.apply(&mut st);
                }
                style = Arc::new(st);
            }
            fill = style.fill.map(to_color).or(fill);
            spots.push(Spot {
                r,
                c,
                at,
                style,
                look,
                fill,
                value,
                merged,
            });
        };
        for (r, y) in &rows {
            for (c, x) in &cols {
                if !merges.iter().any(|m| m.has(*r, *c)) {
                    push(*r, *c, rect(x.x, y.y, x.w, y.h), false);
                }
            }
        }
        for m in &merges {
            push(m.r1, m.c1, place(*m), true);
        }
        let px = p.px();
        for k in &spots {
            if k.merged || k.fill.is_some() {
                let (x, y) = (p.snap(k.at.x), p.snap(k.at.y));
                let full = rect(x, y, p.snap(k.at.right()) - x, p.snap(k.at.bottom()) - y);
                // Fills cover the lines around them, except a merged cell without one.
                let r = if k.fill.is_some() {
                    rect(
                        full.x - if s.rtl { 0. } else { px },
                        full.y - px,
                        full.w + px,
                        full.h + px,
                    )
                } else {
                    rect(
                        full.x + if s.rtl { px } else { 0. },
                        full.y,
                        full.w - px,
                        full.h - px,
                    )
                };
                p.fill(r, k.fill.unwrap_or(self.paper));
            }
            if let Some((a, z, color, neg)) = k.look.as_ref().and_then(|l| l.bar) {
                let r = k.at.inset(2. * self.z, 2. * self.z);
                let (a, z) = if s.rtl { (1. - z, 1. - a) } else { (a, z) };
                let c = if neg { rgb(0xD6452B) } else { to_color(color) };
                p.round(
                    rect(r.x + r.w * a, r.y, r.w * (z - a), r.h),
                    2.,
                    c.alpha(if self.t.dark { 0.6 } else { 0.55 }),
                );
            }
        }
        // Text may run over empty cells beside it, so columns just outside the view are painted too.
        for k in &spots {
            self.text(k, clip);
        }
        self.spills_in(&rows, &cols, place, clip);
        for k in &spots {
            self.borders(k);
        }
        for m in &merges {
            // The borders of a merged block come from the cells along its edges.
            let whole = place(*m);
            for (r, c, side) in [(m.r1, m.c2, RIGHT), (m.r2, m.c1, BOTTOM)] {
                if let Some(b) = self.b.style_at(s, r, c).borders[side] {
                    self.edge(whole, side, b);
                }
            }
        }
        p.pop_clip();
    }
    /// Long text that starts outside the visible columns.
    fn spills_in(
        &self,
        rows: &[(u32, Rect)],
        cols: &[(u32, Rect)],
        place: &dyn Fn(Range) -> Rect,
        clip: Rect,
    ) {
        let s = self.sheet();
        let (Some(first), Some(last)) = (cols.first(), cols.last()) else {
            return;
        };
        for (r, _) in rows {
            for (edge, step) in [(first.0, -1i64), (last.0, 1)] {
                if !s.is_empty_at(*r, edge) || s.merge_at(*r, edge).is_some() {
                    continue;
                }
                let mut c = edge as i64 + step;
                for _ in 0..30 {
                    if c < 0 || c >= MAX_COLS as i64 {
                        break;
                    }
                    let v = s.value(*r, c as u32);
                    if !v.is_empty() {
                        if matches!(v, Value::Text(_)) && s.merge_at(*r, c as u32).is_none() {
                            let style = self.b.style_at(s, *r, c as u32);
                            let k = Spot {
                                r: *r,
                                c: c as u32,
                                at: place(range(*r, c as u32, *r, c as u32)),
                                look: None,
                                fill: style.fill.map(to_color),
                                style,
                                value: v,
                                merged: false,
                            };
                            self.text(&k, clip);
                        }
                        break;
                    }
                    c += step;
                }
            }
        }
    }
    fn text(&self, k: &Spot, clip: Rect) {
        let (s, p, z) = (self.sheet(), self.p, self.z);
        let icon = k.look.as_ref().and_then(|l| l.icon.as_ref());
        let icon_w = if icon.is_some() { 17. * z } else { 0. };
        if let Some((set, at, n)) = icon {
            let r = if s.rtl {
                rect(k.at.right() - 17. * z, k.at.y, 14. * z, k.at.h)
            } else {
                rect(k.at.x + 3. * z, k.at.y, 14. * z, k.at.h)
            };
            cf_icon(p, set, *at, *n, r, z);
        }
        if k.value.is_empty()
            || self.skip == Some(cell(k.r, k.c))
            || k.look.as_ref().is_some_and(|l| l.hide_value)
        {
            return;
        }
        let st = &*k.style;
        if let Value::Bool(on) = k.value {
            if !self.formulas && s.check_at(k.r, k.c).is_some_and(super::grid::is_tick_box) {
                let w = (15. * z).min(k.at.h - 4.).min(k.at.w - 4.).max(1.);
                let x = match st.halign {
                    HAlign::Left => k.at.x + 5. * z,
                    HAlign::Right => k.at.right() - 5. * z - w,
                    _ => k.at.x + (k.at.w - w) / 2.,
                };
                let r = rect(x, k.at.y + (k.at.h - w) / 2., w, w);
                if on {
                    p.round(r, 3. * z, self.t.accent);
                    p.icon("check", r, w * 0.85, self.t.accent_ink);
                } else {
                    p.round_stroke(r, 3. * z, self.t.ink3, 1.2 * z);
                }
                return;
            }
        }
        let pad = 5. * z.min(1.2) + st.indent as f32 * 9. * z;
        let avail = k.at.w - pad * 2. - icon_w;
        let px = font_px(self.b, st);
        let code: Cow<str> = st.code().into();
        let mut opts = Options {
            max_len: ((avail / z / (px * 0.56)) as usize).clamp(3, 24),
            arabic: self.arabic,
            arabic_digits: false,
        };
        if !matches!(k.value, Value::Num(_)) {
            opts.max_len = 24;
        }
        let shown = match s.formula(k.r, k.c).filter(|_| self.formulas) {
            Some(f) => warraq_chart::numfmt::Shown {
                text: format!("={}", f.text),
                ..Default::default()
            },
            None => crate::engine::book::show(&k.value, &code, &opts),
        };
        let mut text = shown.text;
        if text.is_empty() {
            return;
        }
        let num = matches!(k.value, Value::Num(_)) && !self.formulas;
        let link = s.links.get(&cell(k.r, k.c)).is_some();
        let color = match (st.color.or(shown.color).map(to_color), k.fill) {
            (Some(c), None) => self.readable(c),
            (Some(c), _) => c,
            (None, _) if link => self.t.accent,
            (None, Some(f)) if f.luminance() > 0.35 => rgb(0x17262E),
            (None, Some(_)) => Color::WHITE,
            (None, None) if shown.error => self.t.bad,
            (None, None) => self.t.ink,
        };
        let rtl = st
            .rtl
            .unwrap_or_else(|| first_strong(&text).unwrap_or(s.rtl && !num));
        let align = match st.halign {
            HAlign::Left => Align::Left,
            HAlign::Center => Align::Center,
            HAlign::Right => Align::Right,
            HAlign::Justify if rtl => Align::Right,
            HAlign::Justify => Align::Left,
            HAlign::Auto => match &k.value {
                Value::Bool(_) | Value::Err(_) => Align::Center,
                Value::Num(_) if !self.formulas => Align::Right,
                _ if rtl => Align::Right,
                _ => Align::Left,
            },
        };
        let mut ts = text_style(self.b, st, z);
        ts.underline |= link;
        let wrap = (st.wrap || text.contains('\n')) && !num && st.rotation == 0;
        let para = |w: f32| Para {
            width: w,
            align: if wrap { align } else { Align::Start },
            rtl,
            wrap: wrap && st.wrap,
            ..Default::default()
        };
        let mut l = self.texts.get(
            &text,
            &ts,
            &para(if wrap { avail.max(8.) } else { f32::INFINITY }),
        );
        if num && st.rotation == 0 {
            if let Some(at) = shown.fill.filter(|_| l.width < avail) {
                // Accounting formats push the symbol and the number apart.
                let (a, b) = text.split_at(at);
                let (la, lb) = (
                    self.texts.get(a, &ts, &para(f32::INFINITY)),
                    self.texts.get(b.trim_start(), &ts, &para(f32::INFINITY)),
                );
                let y = self.top(k, &la);
                p.push_clip(k.at);
                p.text(&la, pt(k.at.x + pad - la.left, y), color);
                p.text(&lb, pt(k.at.right() - pad - lb.width - lb.left, y), color);
                p.pop_clip();
                return;
            }
            if l.width > avail + 0.5 {
                if st.shrink {
                    ts.size *= (avail / l.width).max(0.1);
                } else {
                    let one = self.texts.get("#", &ts, &para(f32::INFINITY)).width;
                    text = "#".repeat(((avail / one) as usize).max(1));
                }
                l = self.texts.get(&text, &ts, &para(f32::INFINITY));
            }
        } else if st.shrink && l.width > avail && !wrap {
            ts.size *= (avail / l.width).max(0.1);
            l = self.texts.get(&text, &ts, &para(f32::INFINITY));
        }
        if st.rotation != 0 {
            let c = k.at.center();
            p.push_clip(k.at);
            p.with(rotate(-st.rotation as f32, c), |p| {
                p.text(
                    &l,
                    pt(c.x - l.width / 2. - l.left, c.y - l.height / 2.),
                    color,
                )
            });
            p.pop_clip();
            return;
        }
        let mut room = k.at;
        if !num && !k.merged && !wrap && l.width > avail && matches!(k.value, Value::Text(_)) {
            let need = l.width + pad * 2. - k.at.w;
            let grow = |right: bool| {
                let step: i64 = if right != s.rtl { 1 } else { -1 };
                let (mut got, mut c) = (0., k.c as i64 + step);
                for _ in 0..80 {
                    if got >= need
                        || c < 0
                        || c >= MAX_COLS as i64
                        || !s.is_empty_at(k.r, c as u32)
                        || s.merge_at(k.r, c as u32).is_some()
                    {
                        break;
                    }
                    got += s.widths.get(c as u32) * z;
                    c += step;
                }
                got
            };
            let (l, r) = match align {
                Align::Right | Align::End => (grow(false), 0.),
                Align::Center => (grow(false), grow(true)),
                _ => (0., grow(true)),
            };
            room = rect(room.x - l, room.y, room.w + l + r, room.h);
        }
        let seen = room.intersect(&clip);
        if seen.w <= 0. || seen.h <= 0. {
            return;
        }
        let x = match align {
            Align::Right | Align::End => {
                k.at.right() - pad - l.width - if s.rtl { icon_w } else { 0. }
            }
            Align::Center => k.at.x + (k.at.w - l.width) / 2.,
            _ => k.at.x + pad + if s.rtl { 0. } else { icon_w },
        };
        let y = self.top(k, &l);
        let inside = room.contains(pt(x, y))
            && x + l.width <= room.right()
            && y + l.height <= room.bottom() + 1.
            && clip.contains(pt(room.x + 1., room.y + 1.))
            && room.bottom() <= clip.bottom()
            && room.right() <= clip.right();
        if !inside {
            p.push_clip(seen);
        }
        p.text(&l, pt(x - l.left, y), color);
        if st.underline == 2 {
            let y = p.snap(y + l.height * 0.9) + 1.;
            p.fill(rect(x, y, l.width, p.px().max(ts.size / 16.)), color);
        }
        if !inside {
            p.pop_clip();
        }
    }
    fn top(&self, k: &Spot, l: &TextLayout) -> f32 {
        let z = self.z;
        match k.style.valign {
            VAlign::Top => k.at.y + 2. * z,
            VAlign::Middle => k.at.y + (k.at.h - l.height) / 2.,
            // Text taller than its row keeps its first line in view.
            VAlign::Bottom => {
                (k.at.bottom() - l.height - 2. * z).max(k.at.y + (k.at.h - l.height).min(0.) / 2.)
            }
        }
    }
    /// Lifts dark text on a dark sheet, and dims light text on a light one.
    fn readable(&self, c: Color) -> Color {
        let ratio = |a: f32, b: f32| (a.max(b) + 0.05) / (a.min(b) + 0.05);
        let back = self.paper.luminance();
        if !self.t.dark || ratio(c.luminance(), back) >= 4. {
            return c;
        }
        (1..=10)
            .map(|k| c.mix(self.t.ink, k as f32 / 10.))
            .find(|c| ratio(c.luminance(), back) >= 4.)
            .unwrap_or(self.t.ink)
    }
    fn borders(&self, k: &Spot) {
        for (side, b) in k.style.borders.iter().enumerate() {
            if let Some(b) = b {
                if !(k.merged && (side == RIGHT || side == BOTTOM)) {
                    self.edge(k.at, side, *b);
                }
            }
        }
    }
    fn edge(&self, r: Rect, side: usize, b: Border) {
        let p = self.p;
        let c = b.color.map_or(self.t.ink, |c| {
            if self.t.dark && c == 0 {
                self.t.ink
            } else {
                to_color(c)
            }
        });
        let w = (b.line.width() * self.z.clamp(0.75, 2.)).max(p.px());
        let px = p.px();
        let rtl = self.sheet().rtl;
        // Files count sides along the row, so a mirrored sheet swaps them.
        let side = match side {
            LEFT if rtl => RIGHT,
            RIGHT if rtl => LEFT,
            s => s,
        };
        // Lines lie on the grid line that closes each cell, at its end and bottom.
        let (x0, x1) = (
            p.snap(r.x) - if rtl { 0. } else { px },
            p.snap(r.right()) - if rtl { 0. } else { px },
        );
        let (y0, y1) = (p.snap(r.y) - px, p.snap(r.bottom()) - px);
        let bar = |x: f32, y: f32, len: f32, across: bool, w: f32| {
            let half = p.snap(((w - px) / 2.).max(0.));
            if across {
                rect(x, y - half, len + px, w)
            } else {
                rect(x - half, y, w, len + px)
            }
        };
        let (x, y, len, across) = match side {
            LEFT => (x0, y0, y1 - y0, false),
            RIGHT => (x1, y0, y1 - y0, false),
            TOP => (x0, y0, x1 - x0, true),
            _ => (x0, y1, x1 - x0, true),
        };
        let dash = match b.line {
            Line::Double => {
                let gap = (1.5 * self.z).max(px * 1.5);
                for d in [-gap, gap] {
                    p.fill(
                        if across {
                            rect(x, y + d, len + px, px.max(self.z * 0.8))
                        } else {
                            rect(x + d, y, px.max(self.z * 0.8), len + px)
                        },
                        c,
                    );
                }
                return;
            }
            Line::Hair | Line::Dotted => Dash::Dot,
            Line::Dashed | Line::MediumDashed => Dash::Dash,
            Line::DashDot
            | Line::DashDotDot
            | Line::MediumDashDot
            | Line::MediumDashDotDot
            | Line::SlantDashDot => Dash::DashDot,
            _ => {
                p.fill(bar(x, y, len, across, w), c);
                return;
            }
        };
        let m = px / 2.;
        if across {
            p.line_dash(pt(x, y + m), pt(x + len, y + m), c, w, dash);
        } else {
            p.line_dash(pt(x + m, y), pt(x + m, y + len), c, w, dash);
        }
    }
}
/// Draws one icon of a conditional formatting set. `at` counts from the lowest value.
pub fn cf_icon(p: &Painter, set: &str, at: usize, n: usize, r: Rect, z: f32) {
    let d = 12. * z;
    let c = r.center();
    let b = rect(c.x - d / 2., c.y - d / 2., d, d);
    let level = if n > 1 {
        at as f32 / (n - 1) as f32
    } else {
        1.
    };
    let hue = if set.contains("Gray") {
        rgb(0x8A8F93)
    } else if level < 0.25 {
        rgb(0xD6452B)
    } else if level < 0.75 {
        rgb(0xE0A100)
    } else {
        rgb(0x2E9E5B)
    };
    if set.contains("Arrows") || set.contains("Triangles") {
        // From pointing down for the lowest to up for the highest.
        let turn = 180. * (1. - level);
        p.with(rotate(turn, c), |p| {
            let (x, y) = (c.x, c.y);
            let h = d / 2.;
            let path = if set.contains("Triangles") {
                format!(
                    "M{} {} L{} {} L{} {} Z",
                    x,
                    y - h * 0.7,
                    x + h * 0.9,
                    y + h * 0.6,
                    x - h * 0.9,
                    y + h * 0.6
                )
            } else {
                format!(
                    "M{} {} L{} {} L{} {} L{} {} L{} {} L{} {} L{} {} Z",
                    x,
                    y - h,
                    x + h * 0.85,
                    y,
                    x + h * 0.3,
                    y,
                    x + h * 0.3,
                    y + h,
                    x - h * 0.3,
                    y + h,
                    x - h * 0.3,
                    y,
                    x - h * 0.85,
                    y
                )
            };
            p.path(&path, Some(hue), None);
        });
    } else if set.contains("Rating") || set.contains("Quarters") {
        let bars = n.max(4) as f32;
        for k in 0..n.max(4) {
            let w = d / bars;
            let h = d * (k + 1) as f32 / bars;
            let on = k <= at;
            p.fill(
                rect(b.x + k as f32 * w, b.bottom() - h, w * 0.72, h),
                if on { rgb(0x4472C4) } else { rgb(0xB9C0C4) },
            );
        }
    } else if set.contains("Flags") {
        p.fill(rect(b.x + d * 0.15, b.y, d * 0.12, d), rgb(0x6B7478));
        p.path(
            &format!(
                "M{} {} L{} {} L{} {} Z",
                b.x + d * 0.27,
                b.y,
                b.right(),
                b.y + d * 0.3,
                b.x + d * 0.27,
                b.y + d * 0.6
            ),
            Some(hue),
            None,
        );
    } else if set.contains("Symbols") {
        p.ellipse(b, hue);
        p.icon(
            if level < 0.25 {
                "close"
            } else if level < 0.75 {
                "minus"
            } else {
                "check"
            },
            b,
            d * 0.8,
            Color::WHITE,
        );
    } else {
        p.ellipse(b, hue);
    }
}
