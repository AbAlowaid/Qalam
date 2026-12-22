//! Page text in reading order with positions: lines, Arabic visual order to logical order,
//! selection, blocks for editing and search.
use crate::scan::{Font, Scan};
use std::{ops::Range, sync::Arc};
use warraq_ui::theme::*;
use windows::{
    core::PCWSTR,
    Win32::Globalization::{NormalizationKC, NormalizeString},
};

#[derive(Clone, Debug)]
pub struct Char {
    /// Bytes in [`PageText::text`].
    pub range: Range<usize>,
    pub rect: Rect,
    pub rtl: bool,
}
#[derive(Clone, Debug)]
pub struct Line {
    pub chars: Range<usize>,
    pub bytes: Range<usize>,
    pub rect: Rect,
    pub baseline: f32,
    pub rtl: bool,
    pub size: f32,
    pub font: usize,
    pub color: Color,
    pub lost: bool,
    /// Text that does not run left to right on the page, such as rotated labels.
    pub turned: bool,
}
#[derive(Default)]
pub struct PageText {
    pub text: String,
    pub chars: Vec<Char>,
    pub lines: Vec<Line>,
    pub fonts: Vec<Arc<Font>>,
    pub scan: Scan,
}
/// Arabic presentation forms and Latin ligatures to plain letters.
fn plain(s: &str) -> String {
    let odd = |c: char| matches!(c as u32, 0xfb00..=0xfb4f | 0xfb50..=0xfdff | 0xfe70..=0xfeff);
    if !s.chars().any(odd) {
        return s.replace('\u{a0}', " ");
    }
    let mut out = String::new();
    for c in s.chars() {
        if !odd(c) || c == '\u{feff}' {
            if c != '\u{feff}' {
                out.push(c)
            }
            continue;
        }
        let mut u = [0u16; 2];
        let mut buf = [0u16; 64];
        let src = c.encode_utf16(&mut u);
        let n = unsafe {
            let _ = PCWSTR::null();
            NormalizeString(NormalizationKC, src, Some(&mut buf))
        };
        if n > 0 {
            // Isolated marks normalize to a space plus the mark.
            let t = String::from_utf16_lossy(&buf[..n as usize]);
            out.push_str(t.trim_start())
        } else {
            out.push(c)
        }
    }
    out
}
pub fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x610..=0x61a | 0x64b..=0x65f | 0x670 | 0x6d6..=0x6dc | 0x6df..=0x6e8 | 0x6ea..=0x6ed | 0x8d3..=0x8ff)
}
fn strong(s: &str) -> Option<bool> {
    warraq_ui::text::first_strong(s)
}
struct G {
    i: usize,
    text: String,
    rect: Rect,
    dir: Option<bool>,
    space: bool,
}
impl PageText {
    pub fn new(mut scan: Scan) -> PageText {
        // Some files give a letter's text to the mark above it and none to the letter itself.
        for i in 0..scan.glyphs.len() {
            let g = &scan.glyphs[i];
            if !g.text.is_empty() || g.lost || g.rect.w <= 0. {
                continue;
            }
            let r = g.rect;
            for j in [i.wrapping_sub(1), i + 1] {
                if let Some(m) = scan.glyphs.get_mut(j).filter(|m| {
                    m.rect.w < 0.1
                        && m.text.chars().any(char::is_alphabetic)
                        && (m.at.y - r.bottom()).abs() < m.size * 1.5
                }) {
                    m.rect = r;
                    break;
                }
            }
        }
        let scan = scan;
        let mut p = PageText {
            fonts: scan.fonts.clone(),
            ..Default::default()
        };
        // Rows of glyphs with a common baseline. Turned text keeps its stream order.
        let mut flat: Vec<usize> = vec![];
        let mut turned: Vec<Vec<usize>> = vec![];
        for (i, g) in scan.glyphs.iter().enumerate() {
            if g.size < 0.5 || (g.text.is_empty() && !g.lost) {
                continue;
            }
            if g.adv.y.abs() > g.adv.x.abs() * 0.3 + 0.01 {
                let join = turned.last().and_then(|t| t.last()).is_some_and(|&j| {
                    let o = &scan.glyphs[j];
                    j + 1 == i
                        && (o.at.x + o.adv.x - g.at.x).hypot(o.at.y + o.adv.y - g.at.y) < g.size
                });
                if join {
                    turned.last_mut().unwrap().push(i)
                } else {
                    turned.push(vec![i])
                }
            } else {
                flat.push(i)
            }
        }
        flat.sort_by(|a, b| scan.glyphs[*a].at.y.total_cmp(&scan.glyphs[*b].at.y));
        let mut rows: Vec<Vec<usize>> = vec![];
        for i in flat {
            let g = &scan.glyphs[i];
            match rows.last_mut() {
                Some(r)
                    if {
                        let o = &scan.glyphs[*r.last().unwrap()];
                        let first = &scan.glyphs[r[0]];
                        g.at.y - o.at.y < 0.22 * g.size.min(o.size)
                            && g.at.y - first.at.y < 0.5 * g.size.max(first.size)
                    } =>
                {
                    r.push(i)
                }
                _ => rows.push(vec![i]),
            }
        }
        // Split rows into pieces at wide gaps, such as columns and table cells.
        let mut pieces: Vec<(Vec<usize>, bool)> = vec![];
        for mut r in rows {
            r.sort_by(|a, b| {
                let (a, b) = (&scan.glyphs[*a].rect, &scan.glyphs[*b].rect);
                (a.x + a.w / 2.).total_cmp(&(b.x + b.w / 2.))
            });
            let mut cur: Vec<usize> = vec![];
            let mut end = f32::MIN;
            for i in r {
                let g = &scan.glyphs[i];
                if g.text.trim().is_empty() && !g.lost {
                    if !cur.is_empty() {
                        cur.push(i)
                    }
                    continue;
                }
                let spaced = cur
                    .last()
                    .is_some_and(|j| scan.glyphs[*j].text.trim().is_empty());
                let limit = g.size * if spaced { 2.5 } else { 1.1 };
                if !cur.is_empty() && g.rect.x - end > limit {
                    pieces.push((std::mem::take(&mut cur), false))
                }
                end = if cur.is_empty() {
                    g.rect.right()
                } else {
                    end.max(g.rect.right())
                };
                cur.push(i)
            }
            pieces.push((cur, false))
        }
        pieces.extend(turned.into_iter().map(|t| (t, true)));
        for (v, _) in &mut pieces {
            while v
                .last()
                .is_some_and(|i| scan.glyphs[*i].text.trim().is_empty() && !scan.glyphs[*i].lost)
            {
                v.pop();
            }
        }
        pieces.retain(|p| !p.0.is_empty());
        // Files write lines in reading order far more often than geometry alone could tell.
        pieces.sort_by_key(|p| p.0.iter().min().copied());
        for (v, turned) in pieces {
            p.line(&scan, v, turned)
        }
        p.scan = scan;
        p
    }
    fn line(&mut self, scan: &Scan, v: Vec<usize>, turned: bool) {
        let mut marks = vec![];
        let mut row: Vec<G> = vec![];
        for i in v {
            let g = &scan.glyphs[i];
            let text = if g.lost {
                "\u{fffd}".into()
            } else {
                plain(&g.text)
            };
            let g = G {
                i,
                dir: strong(&text),
                space: text.trim().is_empty(),
                rect: g.rect,
                text,
            };
            if !turned && !g.text.is_empty() && g.text.chars().all(is_mark) {
                marks.push(g)
            } else {
                row.push(g)
            }
        }
        // Vowel marks follow the letter they sit on.
        let mut tail: Vec<Vec<G>> = row.iter().map(|_| vec![]).collect();
        for m in marks {
            let c = m.rect.center().x;
            let near = row
                .iter()
                .enumerate()
                .filter(|x| !x.1.space)
                .min_by(|a, b| {
                    let d = |r: &Rect| {
                        (r.x - c).max(c - r.right()).max(0.) + (r.center().x - c).abs() * 0.01
                    };
                    d(&a.1.rect).total_cmp(&d(&b.1.rect))
                })
                .map(|x| x.0);
            match near {
                Some(k) => tail[k].push(m),
                None => {
                    row.push(m);
                    tail.push(vec![])
                }
            }
        }
        let (r, l) = row.iter().fold((0, 0), |a, g| match g.dir {
            Some(true) => (a.0 + 1, a.1),
            Some(false) => (a.0, a.1 + 1),
            None => a,
        });
        let rtl = !turned && r > 0 && r * 2 >= l;
        let order = if turned {
            (0..row.len()).collect()
        } else {
            logical(&row, rtl)
        };
        let first = &scan.glyphs[row[order[0]].i];
        let (chars, bytes) = (self.chars.len(), self.text.len());
        let mut area: Option<Rect> = None;
        let mut lost = false;
        let mut sizes: Vec<f32> = vec![];
        let mut prev: Option<usize> = None;
        for &k in &order {
            let g = &row[k];
            // Producers often leave out spaces and move the pen instead.
            if let Some(q) = prev.filter(|q| !turned && !row[*q].space && !g.space) {
                let o = &row[q].rect;
                let gap = (g.rect.x - o.right()).max(o.x - g.rect.right());
                let thin = o.w.min(g.rect.w) < 0.1;
                let least = if thin { 0.6 } else { 0.16 };
                if gap > scan.glyphs[g.i].size * least && q.abs_diff(k) == 1
                    || gap > scan.glyphs[g.i].size
                {
                    self.text.push(' ')
                }
            }
            prev = Some(k);
            let dir = g.dir.unwrap_or(rtl);
            for m in std::iter::once(g).chain(&tail[k]) {
                let s = self.text.len();
                self.text.push_str(&m.text);
                self.chars.push(Char {
                    range: s..self.text.len(),
                    rect: m.rect,
                    rtl: dir,
                });
                lost |= scan.glyphs[m.i].lost;
            }
            area = Some(area.map_or(g.rect, |a| a.union(&g.rect)));
            sizes.push(scan.glyphs[g.i].size)
        }
        sizes.sort_by(f32::total_cmp);
        self.lines.push(Line {
            chars: chars..self.chars.len(),
            bytes: bytes..self.text.len(),
            rect: area.unwrap_or_default(),
            baseline: first.at.y,
            rtl,
            size: sizes[sizes.len() / 2],
            font: first.font,
            color: first.color,
            lost,
            turned,
        });
        self.text.push('\n');
    }
    /// Nearest text position to a point, when a line is close enough.
    pub fn hit(&self, p: Point, reach: f32) -> Option<usize> {
        let l = self.line_at(p, reach)?;
        let mut best = (f32::MAX, self.lines[l].bytes.start);
        for c in &self.chars[self.lines[l].chars.clone()] {
            let r = c.rect;
            for (x, at) in [(r.x, c.rtl), (r.right(), !c.rtl)] {
                let dy = (r.y - p.y).max(p.y - r.bottom()).max(0.);
                let d = (x - p.x).abs() + dy * 4.;
                if d < best.0 {
                    best = (d, if at { c.range.end } else { c.range.start })
                }
            }
        }
        Some(best.1)
    }
    pub fn line_at(&self, p: Point, reach: f32) -> Option<usize> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let r = l.rect;
                let dx = (r.x - p.x).max(p.x - r.right()).max(0.);
                let dy = (r.y - p.y).max(p.y - r.bottom()).max(0.);
                (i, dy * 2. + dx)
            })
            .filter(|x| x.1 <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    }
    /// Boxes over a byte range, joined along each line.
    pub fn rects(&self, r: Range<usize>) -> Vec<Rect> {
        let mut out: Vec<Rect> = vec![];
        for l in &self.lines {
            if l.bytes.end <= r.start || l.bytes.start >= r.end {
                continue;
            }
            let mut v: Vec<Rect> = self.chars[l.chars.clone()]
                .iter()
                .filter(|c| c.range.start < r.end && c.range.end > r.start)
                .map(|c| {
                    if l.turned {
                        c.rect
                    } else {
                        rect(c.rect.x, l.rect.y, c.rect.w, l.rect.h)
                    }
                })
                .collect();
            if l.turned {
                if let Some(b) = v.drain(..).reduce(|a, b| a.union(&b)) {
                    out.push(b)
                }
                continue;
            }
            v.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut cur: Option<Rect> = None;
            for q in v {
                match &mut cur {
                    Some(c) if q.x - c.right() < l.size * 0.9 => *c = c.union(&q),
                    _ => {
                        out.extend(cur.take());
                        cur = Some(q)
                    }
                }
            }
            out.extend(cur)
        }
        out
    }
    /// Lines that form the paragraph around a line.
    pub fn block(&self, at: usize) -> Range<usize> {
        let same = |a: &Line, b: &Line| {
            let step = b.baseline - a.baseline;
            let s = a.size.max(b.size);
            let near = |x: f32, y: f32| (x - y).abs() < s * 1.2;
            !a.turned
                && !b.turned
                && (a.size - b.size).abs() < s * 0.12
                && a.rtl == b.rtl
                && a.color == b.color
                && self.fonts[a.font].bold == self.fonts[b.font].bold
                && step > s * 0.7
                && step < s * 2.1
                && (near(a.rect.x, b.rect.x)
                    || near(a.rect.right(), b.rect.right())
                    || near(a.rect.center().x, b.rect.center().x))
        };
        let (mut a, mut b) = (at, at + 1);
        while a > 0 && same(&self.lines[a - 1], &self.lines[a]) {
            a -= 1
        }
        while b < self.lines.len() && same(&self.lines[b - 1], &self.lines[b]) {
            b += 1
        }
        a..b
    }
    pub fn slice(&self, r: Range<usize>) -> &str {
        self.text.get(r).unwrap_or("")
    }
}
/// Order in which visually sorted glyphs are read.
fn logical(row: &[G], rtl: bool) -> Vec<usize> {
    let n = row.len();
    // Resolve each glyph to a direction: digits run left to right, neutrals follow both neighbours.
    let mut d: Vec<Option<bool>> = row
        .iter()
        .map(|g| {
            g.dir.or_else(|| {
                g.text
                    .chars()
                    .any(|c| {
                        c.is_ascii_digit()
                            || matches!(c, '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}')
                    })
                    .then_some(false)
            })
        })
        .collect();
    let digit = |g: &G| g.dir.is_none() && !g.space;
    let mut i = 0;
    while i < n {
        if d[i].is_some() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && d[j].is_none() {
            j += 1
        }
        let (a, b) = (
            i.checked_sub(1).and_then(|k| d[k]),
            d.get(j).copied().flatten(),
        );
        // Punctuation inside a number stays with it, but spaces between numbers follow the line.
        let nums = i > 0 && j < n && digit(&row[i - 1]) && digit(&row[j]);
        let joined = !nums || !row[i..j].iter().any(|g| g.space);
        let v = match (a, b) {
            (Some(a), Some(b)) if a == b && joined => a,
            _ => rtl,
        };
        d[i..j].fill(Some(v));
        i = j
    }
    let mut out = Vec::with_capacity(n);
    let mut runs = vec![];
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && d[j] == d[i] {
            j += 1
        }
        runs.push((i..j, d[i] == Some(true)));
        i = j
    }
    if rtl {
        runs.reverse()
    }
    for (r, back) in runs {
        if back {
            out.extend(r.rev())
        } else {
            out.extend(r)
        }
    }
    out
}
/// Text folded for search, with the source byte of every folded byte.
/// Ignores case, vowel marks, tatweel and spelling variants of alef, yeh and teh marbuta.
pub fn fold(s: &str) -> (String, Vec<usize>) {
    let (mut out, mut map) = (
        String::with_capacity(s.len()),
        Vec::with_capacity(s.len() + 1),
    );
    for (i, c) in s.char_indices() {
        if is_mark(c) || matches!(c, '\u{640}' | '\u{200c}'..='\u{200f}' | '\u{ad}') {
            continue;
        }
        let c = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' | 'ی' => 'ي',
            'ک' => 'ك',
            'ة' => 'ه',
            '\u{660}'..='\u{669}' => (c as u32 - 0x660 + 48) as u8 as char,
            '\n' | '\t' | '\u{a0}' => ' ',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            c => c,
        };
        for l in c.to_lowercase() {
            let at = out.len();
            out.push(l);
            map.extend(std::iter::repeat_n(i, out.len() - at))
        }
    }
    map.push(s.len());
    (out, map)
}
/// Byte ranges in `s` that match a query already folded with [`fold`].
pub fn find(s: &str, folded: &str) -> Vec<Range<usize>> {
    if folded.trim().is_empty() {
        return vec![];
    }
    let (f, map) = fold(s);
    f.match_indices(folded)
        .map(|(i, m)| {
            let end = i + m.len();
            // Include marks that belong to the last matched letter.
            let mut e = map[end];
            if end < map.len() - 1 || e == s.len() {
                let last = map[end - 1];
                let c = s[last..].chars().next().map_or(0, char::len_utf8);
                e = last + c;
                e += s[e..]
                    .chars()
                    .take_while(|c| is_mark(*c))
                    .map(char::len_utf8)
                    .sum::<usize>();
            }
            map[i]..e
        })
        .collect()
}
#[test]
fn arabic_search_folds_marks() {
    let s = "وَرَّاق Warraq إدارة ٢٠٢٦";
    let q = |t: &str| find(s, &fold(t).0);
    assert_eq!(&s[q("وراق")[0].clone()], "وَرَّاق");
    assert_eq!(&s[q("اداره")[0].clone()], "إدارة");
    assert_eq!(&s[q("2026")[0].clone()], "٢٠٢٦");
    assert_eq!(q("warraq").len(), 1);
    assert!(q(" ").is_empty());
}
