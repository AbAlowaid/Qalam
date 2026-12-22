//! HTML from web pages and the clipboard, and back. Nothing is fetched: only embedded pictures are kept.
use crate::{build::*, fonts, model::*};
use std::{collections::HashMap, fmt::Write as _, sync::Arc};
use warraq_ooxml::escape;
use warraq_ui::{
    text::{Align, Style},
    theme::*,
};
/// A CSS length in DIPs.
pub fn length(s: &str) -> Option<f32> {
    let s = s.trim();
    let n = s
        .find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c)))
        .unwrap_or(s.len());
    let v: f32 = s[..n].parse().ok().filter(|v: &f32| v.is_finite())?;
    let k = match s[n..].trim().to_ascii_lowercase().as_str() {
        "" | "px" => 1.,
        "pt" => PT,
        "pc" => 16.,
        "in" => 96.,
        "cm" => CM,
        "mm" => CM / 10.,
        "em" | "rem" => 16.,
        _ => return None,
    };
    Some(v * k)
}
pub fn color(s: &str) -> Option<Color> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            3 => Some(rgb((v >> 8 & 15) * 17 << 16
                | (v >> 4 & 15) * 17 << 8
                | (v & 15) * 17)),
            6 => Some(rgb(v)),
            _ => None,
        };
    }
    if let Some(v) = s.strip_prefix("rgb") {
        let v = v
            .trim_start_matches('a')
            .trim_matches(|c| c == '(' || c == ')');
        let v: Vec<f32> = v
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.trim().trim_end_matches('%').parse().ok())
            .collect();
        if v.len() < 3 || v.get(3) == Some(&0.) {
            return None;
        }
        let b = |i: usize| v[i].clamp(0., 255.) as u32;
        return Some(rgb(b(0) << 16 | b(1) << 8 | b(2)));
    }
    let v = match s.as_str() {
        "black" | "windowtext" => 0,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "lightgrey" | "lightgray" => 0xd3d3d3,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "maroon" => 0x800000,
        "lime" => 0x00ff00,
        "aqua" | "cyan" => 0x00ffff,
        "fuchsia" | "magenta" => 0xff00ff,
        "olive" => 0x808000,
        "pink" => 0xffc0cb,
        "brown" => 0xa52a2a,
        _ => return None,
    };
    Some(rgb(v))
}
// ---- parsing ----
enum N {
    El(El),
    Text(String),
}
#[derive(Default)]
struct El {
    tag: String,
    attrs: Vec<(String, String)>,
    kids: Vec<N>,
}
impl El {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str())
    }
}
const VOID: [&str; 14] = [
    "br", "img", "hr", "meta", "link", "input", "col", "wbr", "area", "base", "embed", "source",
    "track", "param",
];
const MAX_DEPTH: usize = 200;
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let c = end.and_then(|e| {
            let n = &rest[1..e];
            if let Some(n) = n.strip_prefix('#') {
                let v = match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => n.parse().ok()?,
                };
                return char::from_u32(v).filter(|c| *c != '\0');
            }
            Some(match n {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                "lsquo" => '‘',
                "rsquo" => '’',
                "ldquo" => '“',
                "rdquo" => '”',
                "laquo" => '«',
                "raquo" => '»',
                "bull" => '•',
                "middot" => '·',
                "copy" => '©',
                "reg" => '®',
                "trade" => '™',
                "deg" => '°',
                "times" => '×',
                "euro" => '€',
                "pound" => '£',
                "rlm" => '\u{200f}',
                "lrm" => '\u{200e}',
                "zwnj" => '\u{200c}',
                "zwj" => '\u{200d}',
                "shy" => '\u{ad}',
                "ensp" | "emsp" | "thinsp" => ' ',
                _ => return None,
            })
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..]
            }
            _ => {
                out.push('&');
                rest = &rest[1..]
            }
        }
    }
    out.push_str(rest);
    out
}
fn closes(open: &str, new: &str) -> bool {
    match new {
        "li" => open == "li",
        "tr" => matches!(open, "tr" | "td" | "th"),
        "td" | "th" => matches!(open, "td" | "th"),
        "tbody" | "tfoot" | "thead" => matches!(open, "tr" | "td" | "th" | "thead" | "tbody"),
        "dt" | "dd" => matches!(open, "dt" | "dd"),
        "p" | "div" | "ul" | "ol" | "table" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "hr"
        | "blockquote" | "pre" => open == "p",
        _ => false,
    }
}
fn tree(s: &str) -> (El, HashMap<String, String>) {
    let mut stack = vec![El::default()];
    let mut css = HashMap::new();
    let mut at = 0;
    fn pop(stack: &mut Vec<El>) {
        if stack.len() > 1 {
            if let Some(e) = stack.pop() {
                stack.last_mut().unwrap().kids.push(N::El(e))
            }
        }
    }
    let b = s.as_bytes();
    while at < s.len() {
        let lt = s[at..].find('<').map_or(s.len(), |i| at + i);
        if lt > at {
            let t = unescape(&s[at..lt]);
            stack.last_mut().unwrap().kids.push(N::Text(t));
            at = lt;
            continue;
        }
        if s[at..].starts_with("<!--") {
            at = s[at..].find("-->").map_or(s.len(), |i| at + i + 3);
            continue;
        }
        let c = b.get(at + 1).copied().unwrap_or(0);
        if c == b'!' || c == b'?' {
            at = s[at..].find('>').map_or(s.len(), |i| at + i + 1);
            continue;
        }
        let close = c == b'/';
        let mut i = at + 1 + close as usize;
        let start = i;
        while i < s.len() && (b[i].is_ascii_alphanumeric() || b[i] == b':' || b[i] == b'-') {
            i += 1
        }
        if i == start {
            stack.last_mut().unwrap().kids.push(N::Text("<".into()));
            at += 1;
            continue;
        }
        let tag = s[start..i].to_ascii_lowercase();
        let mut attrs = vec![];
        loop {
            while i < s.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
                i += 1
            }
            if i >= s.len() || b[i] == b'>' {
                i = (i + 1).min(s.len());
                break;
            }
            let k0 = i;
            while i < s.len() && !b[i].is_ascii_whitespace() && !b"=>/".contains(&b[i]) {
                i += 1
            }
            if i == k0 {
                i += 1;
                continue;
            }
            let k = s[k0..i].to_ascii_lowercase();
            while i < s.len() && b[i].is_ascii_whitespace() {
                i += 1
            }
            let mut v = "";
            if i < s.len() && b[i] == b'=' {
                i += 1;
                while i < s.len() && b[i].is_ascii_whitespace() {
                    i += 1
                }
                if i < s.len() && (b[i] == b'"' || b[i] == b'\'') {
                    let q = b[i] as char;
                    let e = s[i + 1..].find(q).map_or(s.len(), |e| i + 1 + e);
                    v = &s[i + 1..e];
                    i = (e + 1).min(s.len())
                } else {
                    let v0 = i;
                    while i < s.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                        i += 1
                    }
                    v = &s[v0..i]
                }
            }
            if attrs.len() < 64 {
                attrs.push((k, unescape(v)))
            }
        }
        at = i;
        if close {
            if let Some(k) = stack.iter().skip(1).rposition(|e| e.tag == tag) {
                while stack.len() > k + 1 {
                    pop(&mut stack)
                }
            }
            continue;
        }
        if matches!(
            tag.as_str(),
            "script" | "style" | "title" | "noscript" | "template" | "svg"
        ) {
            let end = format!("</{tag}");
            let e = s[at..]
                .to_ascii_lowercase()
                .find(&end)
                .map_or(s.len(), |e| at + e);
            if tag == "style" {
                rules(&s[at..e], &mut css)
            }
            at = s[e..].find('>').map_or(s.len(), |k| e + k + 1);
            continue;
        }
        // Tables bound what an unclosed tag inside a cell may close.
        while stack.len() > 1 && closes(&stack.last().unwrap().tag, &tag) {
            pop(&mut stack)
        }
        let e = El {
            tag,
            attrs,
            kids: vec![],
        };
        if VOID.contains(&e.tag.as_str()) {
            stack.last_mut().unwrap().kids.push(N::El(e))
        } else if stack.len() < MAX_DEPTH {
            stack.push(e)
        }
    }
    while stack.len() > 1 {
        pop(&mut stack)
    }
    (stack.pop().unwrap_or_default(), css)
}
/// Keeps rules with simple `tag`, `.class` and `tag.class` selectors.
fn rules(s: &str, out: &mut HashMap<String, String>) {
    let mut s = s.replace("<!--", "").replace("-->", "");
    while let (Some(a), Some(b)) = (s.find("/*"), s.find("*/")) {
        if b < a {
            break;
        }
        s.replace_range(a..b + 2, "")
    }
    for r in s.split('}').take(5000) {
        let Some((sel, body)) = r.rsplit_once('{') else {
            continue;
        };
        for sel in sel.split(',') {
            let sel = sel.trim().to_ascii_lowercase();
            if !sel.is_empty() && !sel.contains([' ', ':', '>', '@', '[', '#', '*']) {
                let e = out.entry(sel).or_default();
                e.push_str(body);
                e.push(';')
            }
        }
    }
}
// ---- blocks ----
#[derive(Clone, Default)]
struct Look {
    bold: Option<bool>,
    italic: Option<bool>,
    under: Option<bool>,
    strike: Option<bool>,
    color: Option<Color>,
    back: Option<Color>,
    size: Option<f32>,
    family: Option<Arc<str>>,
    script: Option<i8>,
    link: Option<Arc<str>>,
    pre: bool,
    hidden: bool,
    f: PFmt,
    list: Option<(u32, u8)>,
    depth: u8,
}
struct Reader<'a> {
    d: &'a mut Doc,
    css: HashMap<String, String>,
    out: Vec<Block>,
    cur: Option<Para>,
    space: bool,
    /// The next paragraph starts a list item.
    item: Option<ListRef>,
    lists: HashMap<String, u32>,
    width: f32,
}
pub fn read(d: &mut Doc, s: &str) -> Vec<Block> {
    // The clipboard format carries its own header with offsets.
    let s = match (s.find("<!--StartFragment"), s.starts_with("Version:")) {
        (Some(_), _) | (_, false) => s,
        _ => &s[s.find('<').unwrap_or(s.len())..],
    };
    let (root, css) = tree(s);
    let width = d.section.col_width();
    let mut r = Reader {
        d,
        css,
        out: vec![],
        cur: None,
        space: true,
        item: None,
        lists: HashMap::new(),
        width,
    };
    r.kids(&root, &Look::default());
    r.flush();
    r.out
}
impl Reader<'_> {
    fn flush(&mut self) {
        if let Some(mut p) = self.cur.take() {
            // Browsers do not show a line break that ends a paragraph.
            if p.text.ends_with(LINE_BREAK) {
                let n = p.len();
                p.delete(n - 3..n)
            }
            while p.text.ends_with(' ') && p.len() > 1 {
                let n = p.len();
                p.delete(n - 1..n)
            }
            self.out.push(Block::Para(Arc::new(p)))
        }
        self.space = true
    }
    fn open(&mut self, l: &Look) -> &mut Para {
        if self.cur.is_none() {
            let mut f = l.f.clone();
            if let Some(i) = self.item.take() {
                f.list = Some(i)
            } else if let Some((_, lvl)) = l.list {
                // Later paragraphs of an item line up with its text.
                f.start = Some((lvl as f32 + 1.) * 48.)
            }
            self.cur = Some(empty(self.d, f))
        }
        self.cur.as_mut().unwrap()
    }
    fn text(&mut self, t: &str, l: &Look) {
        if l.hidden {
            return;
        }
        let mut s = String::with_capacity(t.len());
        if l.pre {
            for c in t.chars() {
                match c {
                    '\n' => s.push(LINE_BREAK),
                    '\r' | OBJ | PAGE_BREAK => {}
                    c => s.push(c),
                }
            }
        } else {
            for c in t.chars() {
                if matches!(c, ' ' | '\n' | '\t' | '\r') {
                    if !self.space {
                        s.push(' ')
                    }
                    self.space = true
                } else if !c.is_control() && c != OBJ {
                    s.push(if c == '\u{a0}' && s.ends_with(' ') {
                        ' '
                    } else {
                        c
                    });
                    self.space = false
                }
            }
        }
        if s.is_empty() || (self.cur.is_none() && s.trim_matches(' ').is_empty()) {
            return;
        }
        self.open(l);
        let Some(mut p) = self.cur.take() else {
            return;
        };
        put(self.d, &mut p, &s, |x| paint(x, l));
        self.cur = Some(p)
    }
    fn kids(&mut self, e: &El, l: &Look) {
        for k in &e.kids {
            match k {
                N::Text(t) => self.text(t, l),
                N::El(e) => self.el(e, l),
            }
        }
    }
    fn el(&mut self, e: &El, l: &Look) {
        let tag = e.tag.as_str();
        let mut l = l.clone();
        let mut block = false;
        match tag {
            "b" | "strong" => l.bold = Some(true),
            "i" | "em" | "cite" | "var" | "dfn" => l.italic = Some(true),
            "u" | "ins" => l.under = Some(true),
            "s" | "strike" | "del" => l.strike = Some(true),
            "sup" => l.script = Some(1),
            "sub" => l.script = Some(-1),
            "mark" => l.back = Some(rgb(0xffff00)),
            "code" | "kbd" | "samp" | "tt" => l.family = Some(MONO.into()),
            "a" => {
                if let Some(h) = e.attr("href").and_then(safe_href) {
                    l.link = Some(h.into());
                    l.color = Some(rgb(LINK));
                    l.under = Some(true)
                }
            }
            "font" => {
                if let Some(c) = e.attr("color").and_then(color) {
                    l.color = Some(c)
                }
                if let Some(f) = e.attr("face").and_then(fonts::clean) {
                    l.family = Some(f)
                }
                if let Some(n) = e.attr("size").and_then(|s| s.parse::<usize>().ok()) {
                    l.size = [8., 10., 12., 14., 18., 24., 36.]
                        .get(n.wrapping_sub(1))
                        .map(|v| v * PT)
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                block = true;
                let n = (tag.as_bytes()[1] - b'0').min(3);
                let id = format!("Heading{n}");
                self.d_styles(&id);
                l.f = styled(&id)
            }
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "address"
            | "figure" | "figcaption" | "dl" | "dt" | "dd" | "nav" | "aside" | "form" | "body"
            | "center" => {
                block = true;
                if tag == "center" {
                    l.f.align = Some(Align::Center)
                }
            }
            "blockquote" => {
                block = true;
                self.d_styles("Quote");
                l.f = styled("Quote")
            }
            "pre" => {
                block = true;
                l.pre = true;
                l.family = Some(MONO.into())
            }
            "br" => {
                if self.apple_break(e) {
                    return;
                }
                if style(e, "page-break-before").is_some_and(|v| v == "always") {
                    self.page_break(&l);
                    return;
                }
                self.open(&l);
                if let Some(mut p) = self.cur.take() {
                    put(self.d, &mut p, "\u{2028}", |x| paint(x, &l));
                    self.cur = Some(p)
                }
                self.space = true;
                return;
            }
            "hr" => {
                self.flush();
                if e.attr("class").is_some_and(|c| c.contains("pb")) {
                    self.page_break(&l)
                } else {
                    let mut f = l.f.clone();
                    let mut b = [NO_EDGE; 4];
                    b[2] = edge(0.75, rgb(0x999999));
                    f.borders = Some(Arc::new(b));
                    self.out.push(Block::Para(Arc::new(empty(self.d, f))))
                }
                return;
            }
            "img" => {
                self.image(e, &l);
                return;
            }
            "ul" | "ol" => {
                self.flush();
                let lvl = l.depth.min(8);
                let kind = if tag == "ul" { "bullet" } else { "number" };
                // A nested list continues the definition of its parent when the kinds agree.
                let id = match l.list {
                    Some((id, _))
                        if self
                            .d
                            .num(id)
                            .and_then(|n| n.levels.get(lvl as usize))
                            .is_some_and(|v| (&*v.fmt == "bullet") == (tag == "ul")) =>
                    {
                        id
                    }
                    _ => add_list(self.d, kind),
                };
                l.list = Some((id, lvl));
                l.depth += 1;
                l.f.start = None;
                self.kids(e, &l);
                self.flush();
                return;
            }
            "li" => {
                block = true;
                if let Some((id, lvl)) = l.list {
                    self.flush();
                    self.item = Some(ListRef { num: id, lvl })
                }
            }
            "table" => {
                self.flush();
                self.table(e, &l);
                return;
            }
            "head" | "button" | "select" | "textarea" | "iframe" | "object" | "video" | "audio"
            | "canvas" | "math" => return,
            _ => {}
        }
        if block {
            self.flush()
        }
        self.css_of(e, &mut l, block);
        // Word marks list paragraphs with a private property and repeats the number as text.
        if block {
            if let Some(v) = style(e, "mso-list") {
                self.word_list(e, &v, &mut l)
            }
        }
        if style(e, "mso-list").is_some_and(|v| v.eq_ignore_ascii_case("ignore")) || l.hidden {
            return;
        }
        if block && style(e, "page-break-before").is_some_and(|v| v == "always") {
            l.f.break_before = Some(true)
        }
        if let Some(d) = e.attr("dir") {
            let v = match d {
                "rtl" => Some(true),
                "ltr" => Some(false),
                _ => None,
            };
            if block && v.is_some() {
                l.f.rtl = v
            }
        }
        if block {
            if let Some(a) = e
                .attr("align")
                .and_then(|a| align(a, l.f.rtl == Some(true)))
            {
                l.f.align = Some(a)
            }
        }
        let before = self.out.len();
        self.kids(e, &l);
        if block {
            // An empty paragraph on the page is a blank line here too.
            if self.cur.is_none() && self.out.len() == before && matches!(tag, "p" | "li") {
                self.open(&l);
            }
            self.flush()
        }
    }
    fn d_styles(&mut self, id: &str) {
        if !self.d.styles.has(id) {
            Arc::make_mut(&mut self.d.styles).ensure(id)
        }
    }
    fn apple_break(&self, e: &El) -> bool {
        e.attr("class") == Some("Apple-interchange-newline")
    }
    fn page_break(&mut self, l: &Look) {
        self.open(l);
        if let Some(mut p) = self.cur.take() {
            put(self.d, &mut p, "\u{c}", |_| {});
            self.cur = Some(p)
        }
    }
    fn word_list(&mut self, e: &El, v: &str, l: &mut Look) {
        let lvl = v
            .split_whitespace()
            .find_map(|p| p.strip_prefix("level")?.parse::<u8>().ok())
            .unwrap_or(1)
            .clamp(1, 9)
            - 1;
        let key = v
            .split_whitespace()
            .find(|p| p.starts_with("lfo"))
            .unwrap_or("lfo")
            .to_owned();
        let mut sign = String::new();
        ignored(e, &mut sign);
        let sign = sign.trim();
        let number =
            sign.chars().any(|c| c.is_numeric()) || (sign.ends_with(['.', ')']) && sign.len() > 1);
        let id = match self.lists.get(&key) {
            Some(id) => *id,
            None => {
                let id = add_list(self.d, if number { "number" } else { "bullet" });
                self.lists.insert(key, id);
                id
            }
        };
        l.f.start = None;
        l.f.first = None;
        self.item = Some(ListRef { num: id, lvl })
    }
    fn css_of(&mut self, e: &El, l: &mut Look, block: bool) {
        let mut all = String::new();
        if !self.css.is_empty() {
            if let Some(r) = self.css.get(&e.tag) {
                all.push_str(r)
            }
            for c in e.attr("class").unwrap_or("").split_whitespace().take(8) {
                let c = c.to_ascii_lowercase();
                for k in [format!(".{c}"), format!("{}.{c}", e.tag)] {
                    if let Some(r) = self.css.get(&k) {
                        all.push_str(r)
                    }
                }
            }
        }
        all.push_str(e.attr("style").unwrap_or(""));
        for (k, v) in decls(&all) {
            let low = v.to_ascii_lowercase();
            match k.as_str() {
                "font-weight" => {
                    l.bold = Some(match low.as_str() {
                        "bold" | "bolder" => true,
                        v => v.parse::<u32>().is_ok_and(|v| v >= 600),
                    })
                }
                "font-style" => l.italic = Some(low == "italic" || low == "oblique"),
                "text-decoration" | "text-decoration-line" => {
                    if low.contains("underline") {
                        l.under = Some(true)
                    } else if low.contains("none") {
                        l.under = Some(false);
                        l.strike = Some(false)
                    }
                    if low.contains("line-through") {
                        l.strike = Some(true)
                    }
                }
                "color" => {
                    if let Some(c) = color(&v) {
                        // Default black stays automatic.
                        l.color = (c != Color::BLACK).then_some(c)
                    }
                }
                "background" | "background-color" | "mso-highlight" => {
                    if let Some(c) = color(&v).filter(|c| *c != Color::WHITE) {
                        if block && k != "mso-highlight" {
                            l.f.shade = Some(Some(c))
                        } else {
                            l.back = Some(c)
                        }
                    }
                }
                "font-size" => l.size = length(&v).filter(|v| (4. ..=2000.).contains(v)).or(l.size),
                "font-family" => l.family = fonts::clean(&v).or(l.family.clone()),
                "vertical-align" => match low.as_str() {
                    "super" => l.script = Some(1),
                    "sub" => l.script = Some(-1),
                    _ => {}
                },
                "display" if low == "none" => l.hidden = true,
                "white-space" => l.pre = low.starts_with("pre"),
                "direction" if block => l.f.rtl = Some(low == "rtl"),
                "text-align" if block => {
                    if let Some(a) = align(&low, l.f.rtl == Some(true)) {
                        l.f.align = Some(a)
                    }
                }
                "margin-top" if block => {
                    l.f.before = length(&v).filter(|v| (0. ..500.).contains(v))
                }
                "margin-bottom" if block => {
                    l.f.after = length(&v).filter(|v| (0. ..500.).contains(v))
                }
                "text-indent" if block => {
                    l.f.first = length(&v).filter(|v| *v != 0. && v.abs() < 500.)
                }
                "line-height" if block => {
                    l.f.line = low
                        .trim_end_matches('%')
                        .parse::<f32>()
                        .ok()
                        .map(|v| if low.ends_with('%') { v / 100. } else { v })
                        .filter(|v| (0.5..6.).contains(v))
                        .map(|v| Spacing::Times((v * 100.).round() / 100.))
                        .or(l.f.line)
                }
                _ => {}
            }
        }
    }
    fn image(&mut self, e: &El, l: &Look) {
        let src = e.attr("src").unwrap_or("");
        let Some((_, data)) = src
            .strip_prefix("data:image/")
            .and_then(|s| s.split_once(";base64,"))
        else {
            return;
        };
        let dim = |k: &str| {
            style(e, k)
                .and_then(|v| length(&v))
                .or_else(|| length(e.attr(k)?))
                .filter(|v| *v >= 1.)
        };
        let bytes = unbase64(data);
        let size = match (dim("width"), dim("height"), dims(&bytes)) {
            (Some(w), Some(h), _) => Some((w, h)),
            (Some(w), None, Some(n)) if n.0 > 0 => Some((w, w * n.1 as f32 / n.0 as f32)),
            (None, Some(h), Some(n)) if n.1 > 0 => Some((h * n.0 as f32 / n.1 as f32, h)),
            _ => None,
        };
        if let Some(p) = picture(bytes, self.width, size, e.attr("alt").unwrap_or("")) {
            self.open(l);
            if let Some(mut c) = self.cur.take() {
                put_picture(self.d, &mut c, p);
                self.cur = Some(c)
            }
            self.space = false
        }
    }
    fn table(&mut self, e: &El, l: &Look) {
        let mut widths = vec![];
        let mut rows = vec![];
        self.rows(e, l, &mut rows, &mut widths, 0);
        let mut t = match table_from(self.d, rows, &widths, self.width) {
            Some(t) => t,
            None => return,
        };
        match e.attr("dir").or(style(e, "direction").as_deref()) {
            Some("rtl") => t.rtl = true,
            Some("ltr") => t.rtl = false,
            _ => {}
        }
        self.out.push(Block::Table(Arc::new(t)))
    }
    fn rows(
        &mut self,
        e: &El,
        l: &Look,
        rows: &mut Vec<Vec<RawCell>>,
        widths: &mut Vec<f32>,
        depth: u32,
    ) {
        let px = |e: &El| {
            style(e, "width")
                .and_then(|v| length(&v))
                .or_else(|| length(e.attr("width")?))
        };
        for k in &e.kids {
            let N::El(k) = k else { continue };
            match k.tag.as_str() {
                "col" => {
                    let n = k.attr("span").and_then(|s| s.parse().ok()).unwrap_or(1);
                    for _ in 0..usize::min(n, 63) {
                        widths.push(px(k).unwrap_or(0.))
                    }
                }
                "tr" => {
                    let mut row = vec![];
                    let mut ws = vec![];
                    for c in &k.kids {
                        let N::El(c) = c else { continue };
                        if !matches!(c.tag.as_str(), "td" | "th") {
                            continue;
                        }
                        let num = |k: &str| c.attr(k).and_then(|v| v.parse().ok()).unwrap_or(1);
                        let mut look = l.clone();
                        look.f = PFmt {
                            after: Some(0.),
                            rtl: l.f.rtl,
                            ..Default::default()
                        };
                        look.list = None;
                        look.depth = 0;
                        if c.tag == "th" {
                            look.bold = Some(true)
                        }
                        self.css_of(c, &mut look, true);
                        let shade = look
                            .f
                            .shade
                            .take()
                            .flatten()
                            .or_else(|| c.attr("bgcolor").and_then(color));
                        look.f.start = None;
                        let out = std::mem::take(&mut self.out);
                        let width = std::mem::replace(&mut self.width, 200.);
                        self.kids(c, &look);
                        self.flush();
                        self.width = width;
                        let blocks = std::mem::replace(&mut self.out, out);
                        let cols: usize = num("colspan");
                        ws.push(if cols == 1 { px(c).unwrap_or(0.) } else { 0. });
                        ws.extend(std::iter::repeat_n(0., cols.clamp(1, 63) - 1));
                        row.push(RawCell {
                            cols,
                            rows: num("rowspan"),
                            blocks,
                            shade,
                        })
                    }
                    for (i, w) in ws.into_iter().enumerate() {
                        if i >= widths.len() {
                            widths.push(w)
                        } else if widths[i] == 0. {
                            widths[i] = w
                        }
                    }
                    if !row.is_empty() {
                        rows.push(row)
                    }
                }
                _ if depth < 4 => self.rows(k, l, rows, widths, depth + 1),
                _ => {}
            }
        }
    }
}
/// Text Word hides from readers that understand its lists.
fn ignored(e: &El, out: &mut String) {
    let hit = style(e, "mso-list").is_some_and(|v| v.eq_ignore_ascii_case("ignore"));
    for k in &e.kids {
        match k {
            N::Text(t) if hit => out.push_str(t),
            N::El(k) if hit && k.attr("style").is_some_and(|s| s.contains("7.0pt")) => {}
            N::El(k) if hit => k.kids.iter().for_each(|k| {
                if let N::Text(t) = k {
                    out.push_str(t)
                }
            }),
            N::El(k) => ignored(k, out),
            _ => {}
        }
    }
}
fn paint(x: &mut Style, l: &Look) {
    if let Some(b) = l.bold {
        x.weight = if b { 700 } else { 400 }
    }
    x.italic = l.italic.unwrap_or(x.italic);
    x.underline = l.under.unwrap_or(x.underline);
    x.strike = l.strike.unwrap_or(x.strike);
    x.color = l.color.or(x.color);
    x.highlight = l.back.or(x.highlight);
    x.size = l.size.unwrap_or(x.size);
    x.script = l.script.unwrap_or(x.script);
    if let Some(f) = &l.family {
        x.family = f.clone()
    }
    x.link = l.link.clone()
}
fn align(a: &str, rtl: bool) -> Option<Align> {
    Some(match a.trim().to_ascii_lowercase().as_str() {
        "center" => Align::Center,
        "justify" => Align::Justify,
        "left" => {
            if rtl {
                Align::End
            } else {
                Align::Start
            }
        }
        "right" => {
            if rtl {
                Align::Start
            } else {
                Align::End
            }
        }
        "start" => Align::Start,
        "end" => Align::End,
        _ => return None,
    })
}
fn decls(s: &str) -> impl Iterator<Item = (String, String)> + '_ {
    s.split(';').filter_map(|d| {
        let (k, v) = d.split_once(':')?;
        Some((
            k.trim().to_ascii_lowercase(),
            v.trim().trim_end_matches("!important").trim().to_owned(),
        ))
    })
}
fn style(e: &El, k: &str) -> Option<String> {
    decls(e.attr("style")?).find(|d| d.0 == k).map(|d| d.1)
}
// ---- writing ----
fn css(s: &Style, base: &Style) -> String {
    let mut c = String::new();
    if s.family != base.family {
        let _ = write!(
            c,
            "font-family:'{}';",
            s.family.replace(['\'', '"', '<', '&'], "")
        );
    }
    if (s.size - base.size).abs() > 0.05 {
        let _ = write!(c, "font-size:{}pt;", (s.size / PT * 10.).round() / 10.);
    }
    if s.color != base.color {
        let _ = write!(c, "color:#{};", s.color.unwrap_or(Color::BLACK).hex());
    }
    if let Some(h) = s.highlight {
        let _ = write!(c, "background-color:#{};", h.hex());
    }
    if s.spacing != 0. {
        let _ = write!(c, "letter-spacing:{:.2}pt;", s.spacing / PT);
    }
    if s.weight < 600 && base.weight >= 600 {
        c.push_str("font-weight:normal;")
    }
    if base.italic && !s.italic {
        c.push_str("font-style:normal;")
    }
    c
}
struct Writer<'a> {
    d: &'a Doc,
    out: String,
    /// Clipboard text does not inherit a page style, so it carries its font and size.
    full: bool,
}
pub fn write(d: &Doc, blocks: &[Block], title: &str) -> String {
    let b = &d.styles.fallback.latin;
    let mut t = String::new();
    escape(title, &mut t, false);
    let (dir, lang) = if d.rtl { ("rtl", "ar") } else { ("ltr", "en") };
    let family = b.family.replace(['\'', '"', '<', ';', '}'], "");
    let mut heads = String::new();
    for (h, id) in [("h1", "Heading1"), ("h2", "Heading2"), ("h3", "Heading3")] {
        if d.styles.has(id) {
            let s = d.styles.base(id, false);
            let _ = write!(
                heads,
                "{h}{{font-size:{:.1}pt;font-weight:{};color:#{};margin:1em 0 .3em}}",
                s.size / PT,
                s.weight,
                s.color.unwrap_or(Color::BLACK).hex()
            );
        }
    }
    let body = body(d, blocks, true);
    format!("<!doctype html>\n<html lang=\"{lang}\" dir=\"{dir}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{t}</title><style>body{{max-width:42rem;margin:2rem auto;padding:0 1rem;font:{:.1}pt/1.5 '{family}',Arial,sans-serif;color:#000;background:#fff}}{heads}p{{margin:0 0 8pt}}table{{border-collapse:collapse;max-width:100%}}td{{padding:2px 8px;vertical-align:top}}td p{{margin:0}}img{{max-width:100%;height:auto}}a{{color:#0b5cad}}hr.pb{{border:0;border-top:1px dashed #bbb;margin:2rem 0}}</style></head><body>\n{body}</body></html>\n", b.size / PT)
}
pub fn body(d: &Doc, blocks: &[Block], full: bool) -> String {
    let mut w = Writer {
        d,
        out: String::new(),
        full,
    };
    w.blocks(blocks);
    w.out
}
impl Writer<'_> {
    fn blocks(&mut self, b: &[Block]) {
        // Open lists from the outermost: definition and tag.
        let mut open: Vec<(u32, &str)> = vec![];
        for b in b {
            let l = match b {
                Block::Para(p) => self.d.resolve(p).list,
                _ => None,
            };
            let depth = l.map_or(0, |l| l.lvl as usize + 1);
            while open.len() > depth
                || (open.len() == depth
                    && open.last().map(|o| o.0) != l.map(|l| l.num)
                    && depth > 0)
            {
                if let Some(o) = open.pop() {
                    let _ = write!(self.out, "</li></{}>", o.1);
                }
            }
            if let (Some(l), Block::Para(p)) = (l, b) {
                if open.len() == depth {
                    self.out.push_str("</li>")
                }
                while open.len() < depth {
                    let f = self
                        .d
                        .num(l.num)
                        .and_then(|n| n.levels.get(open.len()))
                        .map_or("decimal", |v| &v.fmt);
                    let (tag, attr) = match f {
                        "bullet" => ("ul", ""),
                        "lowerLetter" => ("ol", " type=\"a\""),
                        "upperLetter" => ("ol", " type=\"A\""),
                        "lowerRoman" => ("ol", " type=\"i\""),
                        "upperRoman" => ("ol", " type=\"I\""),
                        "hindiNumbers" => ("ol", " style=\"list-style-type:arabic-indic\""),
                        _ => ("ol", ""),
                    };
                    let dir = if self.d.rtl_of(p) { " dir=\"rtl\"" } else { "" };
                    let _ = write!(self.out, "<{tag}{attr}{dir}>");
                    open.push((l.num, tag));
                    if open.len() < depth {
                        self.out.push_str("<li style=\"list-style:none\">")
                    }
                }
                self.out.push_str("<li>");
                self.para(p, true);
                continue;
            }
            match b {
                Block::Para(p) => self.para(p, false),
                Block::Table(t) => self.table(t),
                Block::Raw(r) => {
                    self.out.push_str("<p>");
                    escape(&r.text, &mut self.out, false);
                    self.out.push_str("</p>\n")
                }
            }
        }
        while let Some(o) = open.pop() {
            let _ = writeln!(self.out, "</li></{}>", o.1);
        }
    }
    fn para(&mut self, p: &Para, item: bool) {
        let r = self.d.resolve(p);
        let id = p.fmt.style_id();
        let tag = match id {
            "Heading1" | "Title" => "h1",
            "Heading2" => "h2",
            "Heading3" => "h3",
            "Quote" => "blockquote",
            _ if r.outline == Some(0) => "h1",
            _ if r.outline == Some(1) => "h2",
            _ if r.outline.is_some() => "h3",
            _ => "p",
        };
        let mut c = String::new();
        match r.align {
            Align::Center => c.push_str("text-align:center;"),
            Align::Justify => c.push_str("text-align:justify;"),
            Align::End | Align::Right => c.push_str("text-align:end;"),
            _ => {}
        }
        if !item {
            if p.fmt.start.is_some_and(|v| v != 0.) {
                let _ = write!(c, "margin-inline-start:{:.1}pt;", r.start / PT);
            }
            if r.first != 0. {
                let _ = write!(c, "text-indent:{:.1}pt;", r.first / PT);
            }
        }
        if let Some(Spacing::Times(k)) = p.fmt.line {
            let _ = write!(c, "line-height:{k};");
        }
        if let Some(s) = r.shade {
            let _ = write!(c, "background-color:#{};", s.hex());
        }
        if r.break_before {
            c.push_str("page-break-before:always;")
        }
        if let Some(b) = &r.borders {
            for (k, e) in ["top", "inline-end", "bottom", "inline-start"]
                .iter()
                .zip(b.iter())
            {
                if e.kind != LineKind::None {
                    let _ = write!(c, "border-{k}:{}px solid #{};", e.w.max(1.), e.color.hex());
                }
            }
        }
        let open = if item { "span" } else { tag };
        if !(item && c.is_empty()) {
            let _ = write!(self.out, "<{open}");
            if r.rtl != self.d.rtl || !self.full {
                let _ = write!(self.out, " dir=\"{}\"", if r.rtl { "rtl" } else { "ltr" });
            }
            if !c.is_empty() {
                let _ = write!(self.out, " style=\"{c}\"");
            }
            self.out.push('>')
        }
        self.runs(p, id, r.rtl);
        if !(item && c.is_empty()) {
            let _ = writeln!(self.out, "</{open}>");
        }
    }
    fn runs(&mut self, p: &Para, id: &str, rtl: bool) {
        if p.is_empty() {
            self.out.push_str("<br>")
        }
        // Clipboard readers have no page style, so the base there is an empty one.
        let none = Style {
            family: "".into(),
            size: 0.,
            ..Default::default()
        };
        let mut last = ' ';
        for (r, s) in p.runs_in(0..p.len()) {
            let t = &p.text[r];
            if t.starts_with(OBJ) {
                self.object(s);
                continue;
            }
            if matches!(
                self.d.obj(s.object).map(|o| &**o),
                Some(Obj::Ext { hidden: true, .. })
            ) {
                continue;
            }
            let cs = t.chars().find(|c| c.is_alphabetic()).map_or(rtl, is_cs);
            let base = if self.full {
                self.d.styles.base(id, cs)
            } else {
                &none
            };
            let mut close = vec![];
            if let Some(l) = s.link.as_deref().and_then(safe_href) {
                self.out.push_str("<a href=\"");
                escape(&l, &mut self.out, true);
                self.out.push_str("\">");
                close.push("a")
            }
            let c = css(s, base);
            if !c.is_empty() {
                let _ = write!(self.out, "<span style=\"{c}\">");
                close.push("span")
            }
            let mut tag = |on: bool, t: &'static str| {
                if on {
                    let _ = write!(self.out, "<{t}>");
                    close.push(t)
                }
            };
            let head = self.d.styles.get(id).p.outline.is_some();
            tag(s.weight >= 600 && !(self.full && head), "b");
            tag(s.italic, "i");
            tag(s.underline && s.link.is_none(), "u");
            tag(s.strike, "s");
            tag(s.script > 0, "sup");
            tag(s.script < 0, "sub");
            for c in t.chars() {
                match c {
                    LINE_BREAK => self.out.push_str("<br>"),
                    PAGE_BREAK => self.out.push_str("<br style=\"page-break-before:always\">"),
                    '\t' => self.out.push_str("&emsp;"),
                    ' ' if last == ' ' => self.out.push_str("&nbsp;"),
                    c => {
                        let mut b = [0; 4];
                        escape(c.encode_utf8(&mut b), &mut self.out, false)
                    }
                }
                last = c
            }
            for t in close.iter().rev() {
                let _ = write!(self.out, "</{t}>");
            }
        }
    }
    fn object(&mut self, s: &Style) {
        match self.d.obj(s.object).map(|o| &**o) {
            Some(Obj::Picture(p)) => {
                let _ = write!(
                    self.out,
                    "<img src=\"data:image/{};base64,{}\" width=\"{}\" height=\"{}\" alt=\"",
                    p.ext,
                    base64(&p.data),
                    p.w.round(),
                    p.h.round()
                );
                escape(&p.alt, &mut self.out, true);
                self.out.push_str("\">")
            }
            Some(Obj::Raw { text, .. }) => escape(text, &mut self.out, false),
            Some(Obj::Footnote(id)) => {
                let n = self.d.notes.iter().position(|n| n.id == *id);
                let _ = write!(self.out, "<sup>{}</sup>", n.map_or(0, |n| n + 1));
            }
            _ => {}
        }
    }
    fn table(&mut self, t: &Table) {
        let dir = if t.rtl { "rtl" } else { "ltr" };
        let _ = write!(
            self.out,
            "<table dir=\"{dir}\" style=\"border-collapse:collapse\">"
        );
        for c in &t.cols {
            let _ = write!(self.out, "<col width=\"{}\">", c.round());
        }
        for (r, row) in t.rows.iter().enumerate() {
            self.out.push_str("<tr>");
            for (i, c) in row.cells.iter().enumerate() {
                if c.merge == VMerge::Continue {
                    continue;
                }
                self.out.push_str("<td");
                if c.span > 1 {
                    let _ = write!(self.out, " colspan=\"{}\"", c.span);
                }
                if c.merge == VMerge::Start {
                    let _ = write!(self.out, " rowspan=\"{}\"", crate::ops::row_span(t, r, i));
                }
                self.out.push_str(" style=\"");
                for (k, e) in ["top", "inline-end", "bottom", "inline-start"]
                    .iter()
                    .zip(&c.borders)
                {
                    if e.kind != LineKind::None {
                        let _ = write!(
                            self.out,
                            "border-{k}:{:.1}px solid #{};",
                            e.w.max(0.7),
                            e.color.hex()
                        );
                    }
                }
                if let Some(s) = c.shade {
                    let _ = write!(self.out, "background-color:#{};", s.hex());
                }
                if c.valign > 0 {
                    let v = if c.valign == 1 { "middle" } else { "bottom" };
                    let _ = write!(self.out, "vertical-align:{v};");
                }
                self.out.push_str("\">");
                self.blocks(&c.blocks);
                self.out.push_str("</td>")
            }
            self.out.push_str("</tr>")
        }
        self.out.push_str("</table>\n")
    }
}
