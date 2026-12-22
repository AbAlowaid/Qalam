//! Lays out a text body: paragraphs, list markers, shrink to fit, caret and selection geometry.
use crate::model::*;
use std::ops::Range;
use warraq_ui::edit::{pos, Pos};
use warraq_ui::gfx::{rotate, then, translate, Matrix3x2, Painter};
use warraq_ui::text::{first_strong, Align, LineSpace, Para, Style, TextLayout};
use warraq_ui::theme::{pt, rect, Color, Point, Rect};

struct Block {
    text: TextLayout,
    x: f32,
    y: f32,
    marker: Option<(TextLayout, f32)>,
    rtl: bool,
}
pub struct BodyLayout {
    blocks: Vec<Block>,
    /// Text height without insets.
    pub height: f32,
    /// Widest line.
    pub width: f32,
    top: f32,
    inset: [f32; 4],
    vert: u16,
    size: (f32, f32),
}
pub fn para_rtl(f: &ParaFmt, text: &str, deck_rtl: bool) -> bool {
    f.rtl
        .unwrap_or_else(|| first_strong(text).unwrap_or(deck_rtl))
}
const ABJAD: [&str; 28] = [
    "أ", "ب", "ج", "د", "هـ", "و", "ز", "ح", "ط", "ي", "ك", "ل", "م", "ن", "س", "ع", "ف", "ص", "ق",
    "ر", "ش", "ت", "ث", "خ", "ذ", "ض", "ظ", "غ",
];
pub fn marker(b: Bullet, n: usize) -> String {
    match b {
        Bullet::None => String::new(),
        Bullet::Char(c) => c.to_string(),
        Bullet::Num => format!("{n}."),
        Bullet::NumAr => format!("{}.", warraq_ui::ui::digits(n, true)),
        Bullet::Abjad => format!("{}.", ABJAD[(n - 1) % 28]),
        Bullet::Alpha => {
            let c = (b'a' + ((n - 1) % 26) as u8) as char;
            format!("{}.", c.to_string().repeat((n - 1) / 26 + 1))
        }
        Bullet::Roman => {
            let mut n = n.min(3999);
            let mut s = String::new();
            for (v, t) in [
                (1000, "m"),
                (900, "cm"),
                (500, "d"),
                (400, "cd"),
                (100, "c"),
                (90, "xc"),
                (50, "l"),
                (40, "xl"),
                (10, "x"),
                (9, "ix"),
                (5, "v"),
                (4, "iv"),
                (1, "i"),
            ] {
                while n >= v {
                    s += t;
                    n -= v
                }
            }
            s + "."
        }
    }
}
/// Number of each paragraph in its list. Deeper items do not interrupt a list, other text does.
pub fn numbers(paras: &[Par]) -> Vec<usize> {
    let mut run: Vec<(Bullet, usize)> = vec![];
    paras
        .iter()
        .map(|p| {
            let l = p.fmt.level as usize;
            run.truncate(l + 1);
            run.resize(l + 1, (Bullet::None, 0));
            if p.fmt.bullet == Bullet::None || p.is_empty() {
                if p.fmt.bullet == Bullet::None {
                    run[l] = (Bullet::None, 0)
                }
                return run[l].1 + 1;
            }
            let c = &mut run[l];
            c.1 = if c.0 == p.fmt.bullet { c.1 + 1 } else { 1 };
            c.0 = p.fmt.bullet;
            c.1
        })
        .collect()
}
impl BodyLayout {
    /// `number` replaces automatic slide number fields. Leave it out while editing.
    pub fn new(
        b: &Body,
        pal: &Palette,
        w: f32,
        h: f32,
        deck_rtl: bool,
        number: Option<&str>,
    ) -> BodyLayout {
        let size = if b.vert == 0 { (w, h) } else { (h, w) };
        let i = b.inset;
        let iw = (size.0 - i[0] - i[2]).max(4.);
        let ih = size.1 - i[1] - i[3];
        let make = |k: f32| lay(b, pal, iw, deck_rtl, number, k);
        let (mut blocks, mut height) = make(1.);
        if b.fit == Fit::Shrink && height > ih + 0.5 && ih > 0. {
            let (mut lo, mut hi) = (0.25_f32, 1.);
            for _ in 0..6 {
                let m = (lo + hi) / 2.;
                if make(m).1 > ih {
                    hi = m
                } else {
                    lo = m
                }
            }
            (blocks, height) = make(lo);
        }
        let top = match b.anchor {
            Anchor::Top => i[1],
            Anchor::Middle => i[1] + (ih - height) / 2.,
            Anchor::Bottom => i[1] + ih - height,
        };
        let width = blocks.iter().map(|b| b.text.width + b.x).fold(0., f32::max);
        BodyLayout {
            blocks,
            height,
            width,
            top,
            inset: i,
            vert: b.vert,
            size: (w, h),
        }
    }
    /// Maps the layout's own space to the frame at `at`.
    fn place(&self, at: Point) -> Matrix3x2 {
        let (w, h) = self.size;
        match self.vert {
            90 => then(rotate(90., pt(0., 0.)), translate(at.x + w, at.y)),
            270 => then(rotate(-90., pt(0., 0.)), translate(at.x, at.y + h)),
            _ => translate(at.x, at.y),
        }
    }
    fn into(&self, p: Point) -> Point {
        let (w, h) = self.size;
        match self.vert {
            90 => pt(p.y, w - p.x),
            270 => pt(h - p.y, p.x),
            _ => p,
        }
    }
    fn out(&self, r: Rect) -> Rect {
        let (w, h) = self.size;
        match self.vert {
            90 => rect(w - r.bottom(), r.x, r.h, r.w),
            270 => rect(r.y, h - r.right(), r.h, r.w),
            _ => r,
        }
    }
    fn origin(&self, i: usize) -> Point {
        let b = &self.blocks[i];
        pt(self.inset[0] + b.x, self.top + b.y)
    }
    pub fn paint(&self, p: &Painter, at: Point, ink: Color) {
        p.with(self.place(at), |p| {
            for (i, b) in self.blocks.iter().enumerate() {
                let o = self.origin(i);
                p.text(&b.text, o, ink);
                if let Some((m, x)) = &b.marker {
                    // Markers share the baseline of the first line.
                    let line = |l: &TextLayout| l.lines().first().map_or(0., |l| l.y + l.baseline);
                    p.text(m, pt(self.inset[0] + x, o.y + line(&b.text) - line(m)), ink)
                }
            }
        })
    }
    /// Caret position for a point relative to the frame.
    pub fn hit(&self, p: Point) -> Pos {
        let p = self.into(p);
        let y = p.y - self.top;
        let i = self
            .blocks
            .iter()
            .position(|b| y < b.y + b.text.height)
            .unwrap_or(self.blocks.len() - 1);
        let o = self.origin(i);
        pos(i, self.blocks[i].text.hit(pt(p.x - o.x, p.y - o.y)))
    }
    /// Is the point on or beside a line of text?
    pub fn over_text(&self, p: Point) -> bool {
        let p = self.into(p);
        p.y > self.top - 4. && p.y < self.top + self.height + 4.
    }
    pub fn caret(&self, c: Pos) -> Rect {
        let i = c.para.min(self.blocks.len() - 1);
        let o = self.origin(i);
        self.out(self.blocks[i].text.caret(c.byte).offset(o.x, o.y))
    }
    pub fn selection(&self, a: Pos, b: Pos) -> Vec<Rect> {
        let (a, b) = (a.min(b), a.max(b));
        let mut v = vec![];
        for i in a.para..=b.para.min(self.blocks.len() - 1) {
            let t = &self.blocks[i].text;
            let s = if i == a.para { a.byte } else { 0 };
            let e = if i == b.para { b.byte } else { usize::MAX };
            let o = self.origin(i);
            let end = t.lines().last().map_or(0, |l| l.range.end);
            v.extend(
                t.range_rects(s..e.min(end))
                    .into_iter()
                    .map(|r| self.out(r.offset(o.x, o.y))),
            );
            if i < b.para {
                // Shows that the paragraph mark is selected.
                let c = t.caret(end);
                let x = if self.blocks[i].rtl { c.x - 5. } else { c.x };
                v.push(self.out(rect(x + o.x, c.y + o.y, 5., c.h)))
            }
        }
        v
    }
    pub fn rtl_at(&self, c: Pos) -> bool {
        self.blocks[c.para.min(self.blocks.len() - 1)].rtl
    }
    /// Text of the line holding the caret, as byte range in its paragraph.
    pub fn line(&self, c: Pos) -> Range<usize> {
        let t = &self.blocks[c.para.min(self.blocks.len() - 1)].text;
        let l = &t.lines()[t.line_of(c.byte)];
        l.range.start..l.range.end - l.newline as usize * BREAK.len_utf8().min(l.range.len())
    }
    /// One line up or down at horizontal position `x`. None at the first or last line.
    pub fn vertical(&self, c: Pos, x: f32, down: bool) -> Option<Pos> {
        let i = c.para.min(self.blocks.len() - 1);
        let t = &self.blocks[i].text;
        let n = t.line_of(c.byte);
        let (i, n) = if down {
            if n + 1 < t.lines().len() {
                (i, n + 1)
            } else if i + 1 < self.blocks.len() {
                (i + 1, 0)
            } else {
                return None;
            }
        } else if n > 0 {
            (i, n - 1)
        } else if i > 0 {
            (
                i - 1,
                self.blocks[i - 1].text.lines().len().saturating_sub(1),
            )
        } else {
            return None;
        };
        let b = &self.blocks[i];
        let l = b.text.lines().get(n)?;
        Some(pos(
            i,
            b.text.hit(pt(x - self.inset[0] - b.x, l.y + l.height / 2.)),
        ))
    }
    /// Horizontal caret position in layout space, for vertical moves.
    pub fn goal(&self, c: Pos) -> f32 {
        let i = c.para.min(self.blocks.len() - 1);
        self.origin(i).x + self.blocks[i].text.caret(c.byte).x
    }
}
fn lay(
    b: &Body,
    pal: &Palette,
    w: f32,
    deck_rtl: bool,
    number: Option<&str>,
    k: f32,
) -> (Vec<Block>, f32) {
    let mut y = 0.;
    let counts = numbers(&b.flow.paras);
    // Spacing shrinks a little faster than letters, as in PowerPoint.
    let tight = if k < 1. { 1. - (1. - k) * 0.35 } else { 1. };
    let blocks = b
        .flow
        .paras
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let f = &p.fmt;
            let rtl = para_rtl(f, &p.text, deck_rtl);
            let (text_x, mark_x) = f.indents();
            let x = text_x.clamp(0., (w - 8.).max(0.));
            let avail = (w - x).max(4.);
            let mut runs: Vec<(usize, Style)> = Vec::with_capacity(p.runs.len());
            let mut text = std::borrow::Cow::Borrowed(p.text.as_str());
            if let Some(n) = number.filter(|_| p.runs.iter().any(|r| r.1.object == FIELD_NUM)) {
                let mut s = String::new();
                let mut at = 0;
                for (len, st) in &p.runs {
                    let part = if st.object == FIELD_NUM {
                        n
                    } else {
                        &p.text[at..at + len]
                    };
                    s.push_str(part);
                    at += len;
                    runs.push((part.len(), pal.resolve(st)))
                }
                text = s.into()
            } else {
                runs.extend(p.runs.iter().map(|r| (r.0, pal.resolve(&r.1))))
            }
            for r in &mut runs {
                r.1.size = (r.1.size * k).max(1.);
                r.1.spacing *= k;
                if r.1.link.is_some() {
                    r.1.underline = true;
                    if p.runs.iter().any(|x| x.1.color == Some(slot(INK))) {
                        r.1.color = Some(pal.colors[HLINK as usize])
                    }
                }
            }
            let para = Para {
                width: avail,
                align: f.align,
                rtl,
                wrap: b.wrap,
                space: if f.exact > 0. {
                    LineSpace::Exact(f.exact * k)
                } else if f.line > 0. && f.line != 1. || tight < 1. {
                    LineSpace::Times(if f.line > 0. { f.line } else { 1. } * tight)
                } else {
                    LineSpace::Auto
                },
                ..Default::default()
            };
            let l = TextLayout::new(&text, &runs, &para);
            let marker = (f.bullet != Bullet::None && !p.is_empty()).then(|| {
                let mut s = runs[0].1.clone();
                (s.underline, s.strike, s.highlight, s.link) = (false, false, None, None);
                let m = TextLayout::plain(
                    &marker(f.bullet, counts[i]),
                    &s,
                    &Para {
                        rtl,
                        ..Default::default()
                    },
                );
                // With centred text the marker stays beside the first line.
                let shift = match f.align {
                    Align::Center => l.range_rects(0..l.lines()[0].range.end),
                    _ => vec![],
                };
                let x0 = if rtl {
                    let edge = shift
                        .iter()
                        .map(|r| r.right())
                        .reduce(f32::max)
                        .unwrap_or(avail);
                    edge + (x - mark_x) - m.width - m.left
                } else {
                    let edge = shift.iter().map(|r| r.x).reduce(f32::min).unwrap_or(0.);
                    x + edge - (x - mark_x) - m.left
                };
                (m, x0)
            });
            if i > 0 {
                y += f.before * k * tight
            }
            let at = y;
            y += l.height + f.after * k * tight;
            Block {
                x: if rtl { 0. } else { x },
                y: at,
                text: l,
                marker,
                rtl,
            }
        })
        .collect();
    (blocks, y)
}
