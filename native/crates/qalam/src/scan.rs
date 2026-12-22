//! Content stream reader: finds every glyph with its position, and rewrites streams without some glyphs.
use crate::{
    model::{apply, bounds, map_rect},
    widths,
};
use lopdf::{Dictionary, Document, Encoding, Object, ObjectId};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use warraq_ui::{
    gfx::{then, translate, Matrix3x2},
    theme::*,
};

/// Largest decoded content or font stream we read.
pub const MAX_STREAM: usize = 64 << 20;
const MAX_GLYPHS: usize = 400_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f32),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Arr(Vec<Tok>),
    Dict(Vec<(Vec<u8>, Tok)>),
    Other,
}
impl Tok {
    fn num(&self) -> f32 {
        match self {
            Tok::Num(v) => *v,
            _ => 0.,
        }
    }
}
/// One operator with its operands and the bytes it occupies.
#[derive(Clone, Debug)]
pub struct Op {
    pub name: Vec<u8>,
    pub args: Vec<Tok>,
    pub start: usize,
    pub end: usize,
}
struct Lex<'a> {
    b: &'a [u8],
    i: usize,
}
fn white(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delim(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}
enum Lexed {
    Tok(Tok),
    Word(Vec<u8>),
    Close,
    End,
}
impl Lex<'_> {
    fn skip(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if white(c) {
                self.i += 1
            } else if c == b'%' {
                while self.b.get(self.i).is_some_and(|c| *c != 10 && *c != 13) {
                    self.i += 1
                }
            } else {
                break;
            }
        }
    }
    fn word(&mut self) -> &[u8] {
        let s = self.i;
        while self.b.get(self.i).is_some_and(|c| !white(*c) && !delim(*c)) {
            self.i += 1
        }
        &self.b[s..self.i]
    }
    fn next(&mut self, depth: u32) -> Lexed {
        self.skip();
        let Some(&c) = self.b.get(self.i) else {
            return Lexed::End;
        };
        match c {
            b'(' => Lexed::Tok(Tok::Str(self.literal())),
            b'<' if self.b.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                let mut v = self.list(depth);
                let mut d = vec![];
                while v.len() >= 2 {
                    let x = v.remove(1);
                    if let Tok::Name(k) = v.remove(0) {
                        d.push((k, x))
                    }
                }
                Lexed::Tok(Tok::Dict(d))
            }
            b'<' => {
                self.i += 1;
                let (mut out, mut hi) = (vec![], None);
                while let Some(&c) = self.b.get(self.i) {
                    self.i += 1;
                    if c == b'>' {
                        break;
                    }
                    if let Some(d) = (c as char).to_digit(16) {
                        match hi.take() {
                            Some(h) => out.push((h * 16 + d) as u8),
                            None => hi = Some(d),
                        }
                    }
                }
                if let Some(h) = hi {
                    out.push((h * 16) as u8)
                }
                Lexed::Tok(Tok::Str(out))
            }
            b'[' => {
                self.i += 1;
                Lexed::Tok(Tok::Arr(self.list(depth)))
            }
            b']' => {
                self.i += 1;
                Lexed::Close
            }
            b'>' => {
                self.i += if self.b.get(self.i + 1) == Some(&b'>') {
                    2
                } else {
                    1
                };
                Lexed::Close
            }
            b'/' => {
                self.i += 1;
                let w = self.word().to_vec();
                let mut n = Vec::with_capacity(w.len());
                let mut i = 0;
                while i < w.len() {
                    let hex = |k: usize| w.get(k).and_then(|c| (*c as char).to_digit(16));
                    match (w[i], hex(i + 1), hex(i + 2)) {
                        (b'#', Some(a), Some(b)) => {
                            n.push((a * 16 + b) as u8);
                            i += 3
                        }
                        (c, ..) => {
                            n.push(c);
                            i += 1
                        }
                    }
                }
                Lexed::Tok(Tok::Name(n))
            }
            b')' | b'{' | b'}' => {
                self.i += 1;
                Lexed::Tok(Tok::Other)
            }
            _ => {
                let w = self.word();
                match c {
                    b'0'..=b'9' | b'+' | b'-' | b'.' => Lexed::Tok(Tok::Num(number(w))),
                    _ if w == b"true" || w == b"false" || w == b"null" => Lexed::Tok(Tok::Other),
                    _ => Lexed::Word(w.to_vec()),
                }
            }
        }
    }
    fn list(&mut self, depth: u32) -> Vec<Tok> {
        let mut v = vec![];
        if depth >= 32 {
            return v;
        }
        loop {
            match self.next(depth + 1) {
                Lexed::Tok(t) => v.push(t),
                Lexed::Word(_) => v.push(Tok::Other),
                _ => break,
            }
        }
        v
    }
    fn literal(&mut self) -> Vec<u8> {
        self.i += 1;
        let (mut out, mut open) = (vec![], 1);
        while let Some(&c) = self.b.get(self.i) {
            self.i += 1;
            match c {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(&e) = self.b.get(self.i) else { break };
                    self.i += 1;
                    match e {
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.b.get(self.i) {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + (d - b'0') as u32;
                                        self.i += 1
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v as u8)
                        }
                        13 => {
                            if self.b.get(self.i) == Some(&10) {
                                self.i += 1
                            }
                        }
                        10 => {}
                        e => out.push(e),
                    }
                    continue;
                }
                _ => {}
            }
            out.push(c)
        }
        out
    }
}
fn number(w: &[u8]) -> f32 {
    let s = std::str::from_utf8(w).unwrap_or("0");
    s.parse()
        .ok()
        .filter(|v: &f32| v.is_finite())
        .or_else(|| s.trim_start_matches('-').split('-').next()?.parse().ok())
        .unwrap_or(0.)
}
pub fn ops(b: &[u8]) -> Vec<Op> {
    let mut l = Lex { b, i: 0 };
    let (mut out, mut args) = (vec![], vec![]);
    let mut start = 0;
    loop {
        if args.is_empty() {
            l.skip();
            start = l.i
        }
        match l.next(0) {
            Lexed::End => break,
            Lexed::Close => args.push(Tok::Other),
            Lexed::Tok(t) => {
                if args.len() < 64 {
                    args.push(t)
                }
            }
            Lexed::Word(name) => {
                if name == b"BI" {
                    // Skip the binary data up to a delimited EI.
                    let from = l.i;
                    let at = b[from..]
                        .windows(4)
                        .position(|w| white(w[0]) && &w[1..3] == b"EI" && white(w[3]));
                    l.i = at.map_or(b.len(), |p| from + p + 3);
                }
                out.push(Op {
                    name,
                    args: std::mem::take(&mut args),
                    start,
                    end: l.i,
                })
            }
        }
    }
    out
}
enum Enc {
    One(Vec<String>),
    Map(Encoding<'static>),
}
pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub mono: bool,
    two: bool,
    vertical: bool,
    enc: Option<Enc>,
    widths: HashMap<u32, f32>,
    default: f32,
    /// Glyph space to text space.
    unit: f32,
    std: Option<&'static [u16; 95]>,
}
fn num(o: Option<&Object>) -> Option<f32> {
    o.and_then(|o| o.as_float().ok()).filter(|v| v.is_finite())
}
impl Font {
    fn load(doc: &Document, d: &Dictionary) -> Font {
        let get = |d: &Dictionary, k: &[u8]| d.get_deref(k, doc).ok().cloned();
        let sub = get(d, b"Subtype")
            .and_then(|o| o.as_name().ok().map(<[u8]>::to_vec))
            .unwrap_or_default();
        let raw = get(d, b"BaseFont")
            .and_then(|o| {
                o.as_name()
                    .ok()
                    .map(|n| String::from_utf8_lossy(n).into_owned())
            })
            .unwrap_or_default();
        let name = match raw.split_once('+') {
            Some((p, n)) if p.len() == 6 => n.to_owned(),
            _ => raw,
        };
        let low = name.to_lowercase();
        let two = sub == b"Type0";
        let cid = get(d, b"DescendantFonts")
            .and_then(|a| a.as_array().ok()?.first().cloned())
            .and_then(|o| doc.dereference(&o).ok()?.1.as_dict().ok().cloned());
        let body = cid.as_ref().unwrap_or(d);
        let desc = get(body, b"FontDescriptor").and_then(|o| o.as_dict().ok().cloned());
        let flags = desc
            .as_ref()
            .and_then(|x| x.get(b"Flags").ok()?.as_i64().ok())
            .unwrap_or(0);
        let enc = d
            .get_font_encoding_with_limit(doc, MAX_STREAM)
            .ok()
            .and_then(|e| match e {
                e if !two => Some(Enc::One(
                    (0..=255u8)
                        .map(|c| e.bytes_to_string(&[c]).unwrap_or_default())
                        .collect(),
                )),
                Encoding::UnicodeMapEncoding(m) => Some(Enc::Map(Encoding::UnicodeMapEncoding(m))),
                Encoding::SimpleEncoding(n)
                    if n.windows(4).any(|w| w == b"UCS2" || w == b"UTF1") =>
                {
                    Some(Enc::Map(Encoding::SimpleEncoding(b"UniJIS-UTF16-H")))
                }
                _ => None,
            });
        let mut widths = HashMap::new();
        let mut default;
        let mut unit = 0.001;
        let mut std = None;
        if two {
            default = num(body.get(b"DW").ok()).unwrap_or(1000.);
            if let Some(Object::Array(w)) = get(body, b"W") {
                let mut i = 0;
                while i + 1 < w.len() && widths.len() < 70_000 {
                    let first = num(w.get(i)).unwrap_or(0.).max(0.) as u32;
                    match doc.dereference(&w[i + 1]).map(|x| x.1) {
                        Ok(Object::Array(a)) => {
                            for (k, v) in a.iter().enumerate().take(65536) {
                                widths.insert(first + k as u32, num(Some(v)).unwrap_or(0.));
                            }
                            i += 2
                        }
                        Ok(o) => {
                            let last = num(Some(o)).unwrap_or(0.).max(0.) as u32;
                            let v = num(w.get(i + 2)).unwrap_or(0.);
                            for c in first..=last.min(first.saturating_add(65535)) {
                                widths.insert(c, v);
                            }
                            i += 3
                        }
                        _ => break,
                    }
                }
            }
        } else {
            if let Some(Object::Array(w)) = get(d, b"Widths") {
                let first = num(d.get_deref(b"FirstChar", doc).ok()).unwrap_or(0.) as u32;
                for (k, v) in w.iter().enumerate().take(256) {
                    let v = doc.dereference(v).ok().and_then(|x| num(Some(x.1)));
                    widths.insert(first + k as u32, v.unwrap_or(0.));
                }
            }
            if sub == b"Type3" {
                if let Some(Object::Array(m)) = get(d, b"FontMatrix") {
                    unit = num(m.first()).unwrap_or(0.001).abs();
                }
            }
            default = num(desc.as_ref().and_then(|x| x.get(b"MissingWidth").ok())).unwrap_or(0.);
            if widths.is_empty() {
                let bold = low.contains("bold");
                default = 500.;
                if low.contains("courier") {
                    default = 600.
                } else if low.contains("times") {
                    std = Some(if bold {
                        &widths::SERIF_BOLD
                    } else {
                        &widths::SERIF
                    })
                } else {
                    std = Some(if bold {
                        &widths::SANS_BOLD
                    } else {
                        &widths::SANS
                    })
                }
            }
        }
        let weight = num(desc.as_ref().and_then(|x| x.get(b"FontWeight").ok())).unwrap_or(400.);
        Font {
            bold: weight >= 600.
                || flags & 1 << 18 != 0
                || ["bold", "black", "heavy"].iter().any(|k| low.contains(k)),
            italic: flags & 64 != 0 || low.contains("italic") || low.contains("oblique"),
            serif: flags & 2 != 0
                || ["times", "serif", "georgia", "garamond"]
                    .iter()
                    .any(|k| low.contains(k) && !low.contains("sans")),
            mono: flags & 1 != 0 || low.contains("courier") || low.contains("mono"),
            name,
            two,
            vertical: d
                .get(b"Encoding")
                .and_then(Object::as_name)
                .is_ok_and(|n| n.ends_with(b"-V")),
            enc,
            widths,
            default,
            unit,
            std,
        }
    }
    fn width(&self, c: u32) -> f32 {
        if let (Some(s), 32..=126) = (self.std, c) {
            return s[c as usize - 32] as f32 * self.unit;
        }
        self.widths.get(&c).copied().unwrap_or(self.default) * self.unit
    }
}
#[derive(Clone, Debug)]
pub struct Glyph {
    pub text: String,
    /// The file does not say which letter this is.
    pub lost: bool,
    /// Baseline start and the advance, in base space.
    pub at: Point,
    pub adv: Point,
    /// Box between ascent and descent.
    pub rect: Rect,
    pub size: f32,
    pub font: usize,
    pub color: Color,
    /// Index of the operator in the page's own stream, and of the code in it.
    /// `None` inside a form XObject.
    pub op: Option<(u32, u32)>,
}
/// Something painted that is not text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Rects(Rect),
    Path(Rect),
    Image(Rect),
}
#[derive(Default)]
pub struct Scan {
    pub glyphs: Vec<Glyph>,
    pub fonts: Vec<Arc<Font>>,
    pub paints: Vec<Paint>,
}
#[derive(Clone)]
struct Gs {
    ctm: Matrix3x2,
    font: Option<usize>,
    size: f32,
    tc: f32,
    tw: f32,
    th: f32,
    tl: f32,
    rise: f32,
    color: Color,
}
struct Run<'a> {
    doc: &'a Document,
    out: Scan,
    ids: HashMap<ObjectId, usize>,
    active: HashSet<ObjectId>,
    budget: usize,
}
fn mat(a: &[Tok]) -> Matrix3x2 {
    let g = |i: usize| a.get(i).map_or(0., Tok::num);
    Matrix3x2 {
        M11: g(0),
        M12: g(1),
        M21: g(2),
        M22: g(3),
        M31: g(4),
        M32: g(5),
    }
}
pub fn dict<'a>(doc: &'a Document, d: &'a Dictionary, k: &[u8]) -> Option<&'a Dictionary> {
    d.get_deref(k, doc).ok()?.as_dict().ok()
}
fn cmyk(c: f32, m: f32, y: f32, k: f32) -> Color {
    let f = |v: f32| (1. - v.clamp(0., 1.)) * (1. - k.clamp(0., 1.));
    Color {
        r: f(c),
        g: f(m),
        b: f(y),
        a: 1.,
    }
}
fn color(a: &[Tok]) -> Option<Color> {
    let v: Vec<f32> = a
        .iter()
        .filter_map(|t| match t {
            Tok::Num(v) => Some(*v),
            _ => None,
        })
        .collect();
    match v[..] {
        [g] => Some(Color {
            r: g,
            g,
            b: g,
            a: 1.,
        }),
        [r, g, b] => Some(Color { r, g, b, a: 1. }),
        [c, m, y, k] => Some(cmyk(c, m, y, k)),
        _ => None,
    }
}
impl Run<'_> {
    fn font(&mut self, res: &Dictionary, name: &[u8]) -> Option<usize> {
        let fonts = dict(self.doc, res, b"Font")?;
        let o = fonts.get(name).ok()?;
        let id = o.as_reference().ok();
        if let Some(i) = id.and_then(|i| self.ids.get(&i)) {
            return Some(*i);
        }
        let d = self.doc.dereference(o).ok()?.1.as_dict().ok()?;
        self.out.fonts.push(Arc::new(Font::load(self.doc, d)));
        let i = self.out.fonts.len() - 1;
        if let Some(id) = id {
            self.ids.insert(id, i);
        }
        Some(i)
    }
    fn show(&mut self, gs: &Gs, tm: &mut Matrix3x2, s: &[u8], op: Option<(u32, &mut u32)>) {
        let Some(fi) = gs.font else { return };
        let f = self.out.fonts[fi].clone();
        let n = if f.two { 2 } else { 1 };
        let mut op = op;
        for c in s.chunks(n) {
            if self.out.glyphs.len() >= MAX_GLYPHS {
                return;
            }
            let code = c.iter().fold(0, |a, b| a << 8 | *b as u32);
            let mut text = f
                .enc
                .as_ref()
                .and_then(|e| match e {
                    Enc::One(t) => t.get(code as usize).cloned(),
                    Enc::Map(m) => m.bytes_to_string(c).ok(),
                })
                .unwrap_or_default();
            text.retain(|c| c != '\u{fffd}' && (!c.is_control() || c == '\t'));
            let lost = text.is_empty();
            let space = !f.two && code == 32;
            let w = f.width(code) * gs.size;
            let extra = gs.tc + if space { gs.tw } else { 0. };
            let step = (w + extra) * gs.th;
            let m = then(*tm, gs.ctm);
            let p = |x: f32, y: f32| apply(&m, pt(x, y + gs.rise));
            let (a, b) = (p(0., 0.), p(w * gs.th, 0.));
            let r = bounds(&[
                p(0., gs.size * 0.82),
                p(w * gs.th, gs.size * 0.82),
                p(0., -gs.size * 0.22),
                p(w * gs.th, -gs.size * 0.22),
            ]);
            let up = p(0., gs.size);
            self.out.glyphs.push(Glyph {
                text,
                lost,
                at: a,
                adv: pt(b.x - a.x, b.y - a.y),
                rect: r,
                size: (up.x - a.x).hypot(up.y - a.y),
                font: fi,
                color: gs.color,
                op: op.as_mut().map(|(o, k)| {
                    **k += 1;
                    (*o, **k - 1)
                }),
            });
            *tm = if f.vertical {
                then(translate(0., -(gs.size + extra)), *tm)
            } else {
                then(translate(step, 0.), *tm)
            };
        }
    }
    fn stream(&mut self, b: &[u8], res: &Dictionary, gs0: Gs, top: bool, depth: u32) {
        let list = ops(b);
        if list.len() > self.budget {
            return;
        }
        self.budget -= list.len();
        let mut gs = gs0;
        let mut stack: Vec<Gs> = vec![];
        let id = translate(0., 0.);
        let (mut tm, mut lm) = (id, id);
        // Current path: points and whether it is only rectangles.
        let (mut path, mut plain): (Vec<Point>, bool) = (vec![], true);
        // Replacement text for the glyphs of a marked span.
        let mut marks: Vec<Option<(String, usize)>> = vec![];
        for (i, op) in list.iter().enumerate() {
            let a = &op.args;
            let g = |i: usize| a.get(i).map_or(0., Tok::num);
            let next = |lm: &mut Matrix3x2, tm: &mut Matrix3x2, x: f32, y: f32| {
                *lm = then(translate(x, y), *lm);
                *tm = *lm
            };
            match &op.name[..] {
                b"q" if stack.len() < 256 => stack.push(gs.clone()),
                b"Q" => {
                    if let Some(s) = stack.pop() {
                        gs = s
                    }
                }
                b"cm" => gs.ctm = then(mat(a), gs.ctm),
                b"BT" => (tm, lm) = (id, id),
                b"Tf" => {
                    if let Some(Tok::Name(n)) = a.first() {
                        gs.font = self.font(res, n)
                    }
                    gs.size = g(1)
                }
                b"Tc" => gs.tc = g(0),
                b"Tw" => gs.tw = g(0),
                b"Tz" => gs.th = g(0) / 100.,
                b"TL" => gs.tl = g(0),
                b"Ts" => gs.rise = g(0),
                b"Td" => next(&mut lm, &mut tm, g(0), g(1)),
                b"TD" => {
                    gs.tl = -g(1);
                    next(&mut lm, &mut tm, g(0), g(1))
                }
                b"Tm" => {
                    lm = mat(a);
                    tm = lm
                }
                b"T*" => next(&mut lm, &mut tm, 0., -gs.tl),
                b"Tj" | b"'" | b"\"" | b"TJ" => {
                    if op.name == b"\"" {
                        gs.tw = g(0);
                        gs.tc = g(1);
                    }
                    if op.name != b"Tj" && op.name != b"TJ" {
                        next(&mut lm, &mut tm, 0., -gs.tl)
                    }
                    let mut k = 0;
                    let one;
                    let parts = match a.last() {
                        Some(Tok::Arr(v)) => &v[..],
                        Some(t) => {
                            one = [t.clone()];
                            &one[..]
                        }
                        None => &[],
                    };
                    for t in parts {
                        match t {
                            Tok::Str(s) => {
                                self.show(&gs, &mut tm, s, top.then_some((i as u32, &mut k)))
                            }
                            Tok::Num(v) => {
                                tm = then(translate(-v / 1000. * gs.size * gs.th, 0.), tm)
                            }
                            _ => {}
                        }
                    }
                }
                b"rg" | b"g" | b"k" | b"sc" | b"scn" => {
                    if let Some(c) = color(a) {
                        gs.color = c
                    }
                }
                b"cs" => gs.color = Color::BLACK,
                b"BDC" | b"BMC" => marks.push(match a.get(1) {
                    Some(Tok::Dict(d)) => {
                        d.iter()
                            .find(|x| x.0 == b"ActualText")
                            .and_then(|x| match &x.1 {
                                Tok::Str(s) => Some((pdf_text(s), self.out.glyphs.len())),
                                _ => None,
                            })
                    }
                    _ => None,
                }),
                b"EMC" => {
                    if let Some(Some((s, from))) = marks.pop() {
                        let v = &mut self.out.glyphs[from..];
                        // Long spans keep their per-letter positions when those are readable.
                        if v.len() == 1
                            || (!v.is_empty()
                                && (s.chars().count() <= 4 || v.iter().any(|g| g.lost)))
                        {
                            for g in v.iter_mut() {
                                g.text.clear();
                                g.lost = false
                            }
                            v[0].text = s
                        }
                    }
                }
                b"m" | b"l" => {
                    if op.name == b"l" {
                        plain = false
                    }
                    path.push(apply(&gs.ctm, pt(g(0), g(1))))
                }
                b"c" | b"v" | b"y" => {
                    plain = false;
                    for k in 0..a.len() / 2 {
                        path.push(apply(&gs.ctm, pt(g(k * 2), g(k * 2 + 1))))
                    }
                }
                b"re" => {
                    let r = map_rect(&gs.ctm, rect(g(0), g(1), 0., 0.)).union(&bounds(&[
                        apply(&gs.ctm, pt(g(0) + g(2), g(1) + g(3))),
                        apply(&gs.ctm, pt(g(0), g(1) + g(3))),
                        apply(&gs.ctm, pt(g(0) + g(2), g(1))),
                    ]));
                    path.push(pt(r.x, r.y));
                    path.push(pt(r.right(), r.bottom()));
                }
                b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                    if !path.is_empty() && self.out.paints.len() < MAX_GLYPHS {
                        let r = bounds(&path);
                        self.out.paints.push(if plain {
                            Paint::Rects(r)
                        } else {
                            Paint::Path(r)
                        })
                    }
                    path.clear();
                    plain = true
                }
                b"n" => {
                    path.clear();
                    plain = true
                }
                b"BI" => self
                    .out
                    .paints
                    .push(Paint::Image(map_rect(&gs.ctm, rect(0., 0., 1., 1.)))),
                b"Do" => {
                    let Some(Tok::Name(n)) = a.first() else {
                        continue;
                    };
                    let Some(o) = dict(self.doc, res, b"XObject").and_then(|x| x.get(n).ok())
                    else {
                        continue;
                    };
                    let Ok((oid, Object::Stream(s))) = self.doc.dereference(o) else {
                        continue;
                    };
                    if s.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form") {
                        self.out
                            .paints
                            .push(Paint::Image(map_rect(&gs.ctm, rect(0., 0., 1., 1.))));
                        continue;
                    }
                    let oid = oid.unwrap_or_default();
                    if depth > 12 || !self.active.insert(oid) {
                        continue;
                    }
                    let mut g2 = gs.clone();
                    if let Ok(Object::Array(m)) = s.dict.get_deref(b"Matrix", self.doc) {
                        let m: Vec<Tok> = m
                            .iter()
                            .map(|v| Tok::Num(num(Some(v)).unwrap_or(0.)))
                            .collect();
                        g2.ctm = then(mat(&m), g2.ctm)
                    }
                    if let Ok(b) = s.get_plain_content_with_limit(MAX_STREAM) {
                        let r = dict(self.doc, &s.dict, b"Resources").unwrap_or(res);
                        self.stream(&b, r, g2, false, depth + 1)
                    }
                    self.active.remove(&oid);
                }
                _ => {}
            }
        }
    }
}
/// PDF text string: UTF-16 with a mark, UTF-8 with a mark, or PDFDocEncoding.
pub fn pdf_text(b: &[u8]) -> String {
    lopdf::decode_text_string(&Object::string_literal(b.to_vec()))
        .unwrap_or_else(|_| b.iter().map(|c| *c as char).collect())
}
/// Reads a page. `to_base` maps PDF user space to base space.
pub fn scan(doc: &Document, content: &[u8], res: &Dictionary, to_base: Matrix3x2) -> Scan {
    let mut r = Run {
        doc,
        out: Scan::default(),
        ids: HashMap::new(),
        active: HashSet::new(),
        budget: 4_000_000,
    };
    r.stream(
        content,
        res,
        Gs {
            ctm: to_base,
            font: None,
            size: 1.,
            tc: 0.,
            tw: 0.,
            th: 1.,
            tl: 0.,
            rise: 0.,
            color: Color::BLACK,
        },
        true,
        0,
    );
    r.out
}
/// Rewrites a page stream without the given glyphs. Spacing keeps the rest in place, and
/// replacement text that could still spell the removed letters is dropped.
pub fn without(content: &[u8], scan: &Scan, gone: &HashSet<(u32, u32)>) -> Vec<u8> {
    let list = ops(content);
    let touched: HashSet<u32> = gone.iter().map(|g| g.0).collect();
    let mut by_op: HashMap<u32, Vec<&Glyph>> = HashMap::new();
    for g in &scan.glyphs {
        if let Some((o, _)) = g.op.filter(|o| touched.contains(&o.0)) {
            by_op.entry(o).or_default().push(g)
        }
    }
    let mut out = Vec::with_capacity(content.len());
    let mut at = 0;
    let (mut size, mut tc, mut tw) = (1f32, 0f32, 0f32);
    let mut stack = vec![];
    let mut marks: Vec<(usize, usize, bool)> = vec![];
    let mut cuts: Vec<(usize, usize)> = vec![];
    for (i, op) in list.iter().enumerate() {
        let g = |k: usize| op.args.get(k).map_or(0., Tok::num);
        match &op.name[..] {
            b"q" => stack.push((size, tc, tw)),
            b"Q" => {
                if let Some(s) = stack.pop() {
                    (size, tc, tw) = s
                }
            }
            b"Tf" => size = g(1),
            b"Tc" => tc = g(0),
            b"Tw" => tw = g(0),
            b"BDC" | b"BMC" => marks.push((op.start, op.end, false)),
            b"EMC" => {
                if let Some((a, b, true)) = marks.pop() {
                    cuts.push((a, b))
                }
            }
            _ => {}
        }
        if op.name == b"\"" {
            (tw, tc) = (g(0), g(1))
        }
        let Some(gl) = by_op.get(&(i as u32)) else {
            continue;
        };
        for m in &mut marks {
            m.2 = true
        }
        out.extend_from_slice(&content[at..op.start]);
        at = op.end;
        match &op.name[..] {
            b"'" => out.extend_from_slice(b"T* "),
            b"\"" => out.extend_from_slice(format!("{tw} Tw {tc} Tc T* ").as_bytes()),
            _ => {}
        }
        let font = &scan.fonts[gl[0].font];
        let n = if font.two { 2 } else { 1 };
        let one;
        let parts = match op.args.last() {
            Some(Tok::Arr(v)) => &v[..],
            Some(t) => {
                one = [t.clone()];
                &one[..]
            }
            None => &[],
        };
        out.push(b'[');
        let (mut k, mut skip) = (0u32, 0f32);
        for t in parts {
            match t {
                Tok::Num(v) => skip += v,
                Tok::Str(s) => {
                    for c in s.chunks(n) {
                        if gone.contains(&(i as u32, k)) {
                            let code = c.iter().fold(0, |a, b| a << 8 | *b as u32);
                            let sp = if n == 1 && code == 32 { tw } else { 0. };
                            let sz = if size == 0. { 1. } else { size };
                            skip -= (font.width(code) + (tc + sp) / sz) * 1000.;
                        } else {
                            if skip != 0. {
                                out.extend_from_slice(format!(" {skip:.3} ").as_bytes());
                                skip = 0.
                            }
                            out.push(b'<');
                            for b in c {
                                out.extend_from_slice(format!("{b:02X}").as_bytes())
                            }
                            out.push(b'>');
                        }
                        k += 1;
                    }
                }
                _ => {}
            }
        }
        if skip != 0. {
            out.extend_from_slice(format!(" {skip:.3} ").as_bytes())
        }
        out.extend_from_slice(b"] TJ");
    }
    out.extend_from_slice(&content[at..]);
    if cuts.is_empty() {
        return out;
    }
    // Second pass on the shorter stream: the same marked-content operators, counted in order.
    let nth: HashSet<usize> = list
        .iter()
        .filter(|o| o.name == b"BDC" || o.name == b"BMC")
        .enumerate()
        .filter(|(_, o)| cuts.contains(&(o.start, o.end)))
        .map(|x| x.0)
        .collect();
    let (mut fin, mut at, mut n) = (Vec::with_capacity(out.len()), 0, 0);
    for o in ops(&out) {
        if o.name != b"BDC" && o.name != b"BMC" {
            continue;
        }
        if nth.contains(&n) {
            if let Some(Tok::Dict(d)) = o.args.get(1) {
                if d.iter()
                    .any(|x| matches!(&x.0[..], b"ActualText" | b"Alt" | b"E"))
                {
                    fin.extend_from_slice(&out[at..o.start]);
                    fin.extend_from_slice(b"/Span BMC");
                    at = o.end
                }
            }
        }
        n += 1
    }
    fin.extend_from_slice(&out[at..]);
    fin
}
