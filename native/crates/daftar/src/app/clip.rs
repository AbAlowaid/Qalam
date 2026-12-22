//! Cut, copy and paste. Other programs get text and HTML, and other Warraq windows get a small workbook.
use super::view::{family, pt_size};
use super::*;
use crate::engine::csv;
use crate::engine::edit::*;
use crate::engine::style::*;
use crate::engine::{xlsx_read, xlsx_write};
use std::fmt::Write;
use warraq_ooxml::escape;
use warraq_ui::clipboard;

const NAME: &str = "Warraq cells";

impl Daftar {
    pub fn copy(&mut self, cut: bool, cx: &mut Cx) {
        let sel = self.sel();
        if self.object.is_some() {
            return self.copy_object(cut);
        }
        if sel.ranges.len() > 1 {
            return cx.toast(cx.tr("Copy one range at a time.", "انسخ نطاقاً واحداً في كل مرة."));
        }
        let (i, g) = (self.i(), sel.last());
        let b = self.book();
        let s = self.sheet();
        let clip = b.copy(i, g);
        let u = s.clamp(g).unwrap_or(Range::from(g.start()));
        let mut text = String::new();
        if u.area() <= 2_000_000 {
            csv::write_range(b, i, u, '\t', &mut text);
        }
        let small = u.area() <= 20_000;
        let custom = (small && clip.cells.len() <= 20_000).then(|| {
            // Formulas keep the cells they mean, so the copy stays at the same place on its sheet.
            let mut t = Book::new(&s.name);
            t.paste(0, u, &clip, PasteHow::default());
            t.props = Arc::new(crate::engine::book::Props {
                title: g.name(),
                ..Default::default()
            });
            xlsx_write::write(&t, "").ok()
        });
        clipboard::set(clipboard::Data {
            html: small.then(|| html(b, i, u)),
            custom: custom.flatten().map(|d| (NAME, d)),
            text: Some(text.clone()),
            ..Default::default()
        });
        self.copied = Some(Copied {
            clip,
            sheet: s.id,
            range: g,
            cut,
            text,
        });
    }
    pub fn paste(&mut self, how: PasteHow, cx: &mut Cx) {
        let now = clipboard::text();
        let lines = |t: &str| t.replace("\r\n", "\n");
        let own = self.copied.as_ref().filter(|c| {
            now.as_ref().is_none_or(|t| lines(t) == lines(&c.text))
                && self.book().by_id(c.sheet).is_some()
        });
        if let Some(c) = own {
            let cut = c.cut && how == PasteHow::default();
            let clip = c.clip.clone();
            self.place(&clip, PasteHow { cut, ..how }, cx);
            if cut {
                self.copied = None;
            }
            return;
        }
        self.copied = None;
        let from = clipboard::custom(NAME)
            .and_then(|d| xlsx_read::read(&d).ok())
            .and_then(|(b, _)| {
                let g = parse_range(&b.props.title)?;
                Some(b.copy(0, b.sheets[0].clamp(g).unwrap_or(Range::from(g.start()))))
            });
        if let Some(c) = from {
            return self.place(&c, how, cx);
        }
        let day_first = self.book().day_first;
        if let Some(c) = clipboard::html().and_then(|h| read_html(&h, day_first)) {
            return self.place(&c, how, cx);
        }
        if let Some(t) = now.filter(|t| !t.is_empty()) {
            let t = t.trim_end_matches(['\r', '\n']);
            let mut b = Book::new("x");
            b.day_first = day_first;
            if !csv::load(&mut b, 0, cell(0, 0), t, '\t') {
                return cx.toast(cx.tr(
                    "There are too many rows or columns to paste.",
                    "عدد الصفوف أو الأعمدة أكبر من أن يُلصق.",
                ));
            }
            let (r, c) = b.sheets[0].extent();
            let clip = b.copy(0, range(0, 0, r.max(1) - 1, c.max(1) - 1));
            // Text takes the look of the cells it lands on.
            return self.place(
                &clip,
                PasteHow {
                    what: if how.what == Paste::All {
                        Paste::Formulas
                    } else {
                        how.what
                    },
                    ..how
                },
                cx,
            );
        }
        if let Some(png) = clipboard::png() {
            return self.add_picture("png", png, cx);
        }
        cx.toast(cx.tr("There is nothing to paste.", "لا يوجد ما يُلصق."));
    }
    pub fn place(&mut self, clip: &Clip, how: PasteHow, cx: &mut Cx) {
        let i = self.i();
        let dest = self.sel().last();
        match self.doc.attempt(|b| b.paste(i, dest, clip, how).ok_or(())) {
            Ok(g) => {
                self.select_range(g);
                self.fit_changed(&[g]);
            }
            Err(()) => cx.toast(cx.tr(
                "The copied cells do not fit here.",
                "الخلايا المنسوخة لا تتسع هنا.",
            )),
        }
    }
    pub fn move_cells(&mut self, src: Range, to: Range, copy: bool, cx: &mut Cx) {
        let i = self.i();
        let clip = self.book().copy(i, src);
        let r = self.doc.attempt(|b| {
            b.paste(
                i,
                to,
                &clip,
                PasteHow {
                    cut: !copy,
                    ..Default::default()
                },
            )
            .ok_or(())
        });
        if r.is_ok() {
            self.select_range(to)
        } else {
            cx.toast(cx.tr("The cells do not fit there.", "الخلايا لا تتسع هناك."))
        }
    }
    /// Starts or ends copying of formats onto the next cells clicked.
    pub fn take_format(&mut self, keep: bool) {
        self.brush = if self.brush.is_some() {
            None
        } else {
            Some((self.book().copy(self.i(), self.sel().last()), keep))
        };
    }
    pub fn paint_format(&mut self, cx: &mut Cx) {
        let Some((clip, keep)) = self.brush.take() else {
            return;
        };
        self.place(
            &clip,
            PasteHow {
                what: Paste::Formats,
                ..Default::default()
            },
            cx,
        );
        if keep {
            self.brush = Some((clip, true));
        }
    }
}
fn html(b: &Book, i: usize, g: Range) -> String {
    let s = &b.sheets[i];
    let mut o = format!(
        "<table dir=\"{}\" style=\"border-collapse:collapse\">",
        if s.rtl { "rtl" } else { "ltr" }
    );
    for r in g.r1..=g.r2 {
        if s.heights.full(r).filtered {
            continue;
        }
        o.push_str("<tr>");
        for c in g.c1..=g.c2 {
            let m = s.merge_at(r, c);
            if m.is_some_and(|m| m.start() != cell(r, c)) {
                continue;
            }
            let st = b.style_at(s, r, c);
            let mut css = format!(
                "font-family:'{}';font-size:{}pt;",
                family(b, &st).replace(['\'', '"', '<', '>', '&', ';'], ""),
                pt_size(b, &st)
            );
            let mut add = |on: bool, t: &str| {
                if on {
                    css.push_str(t)
                }
            };
            add(st.bold, "font-weight:bold;");
            add(st.italic, "font-style:italic;");
            add(st.underline > 0 && !st.strike, "text-decoration:underline;");
            add(st.strike, "text-decoration:line-through;");
            add(st.wrap, "white-space:normal;");
            add(st.halign == HAlign::Center, "text-align:center;");
            add(st.halign == HAlign::Left, "text-align:left;");
            add(
                st.halign == HAlign::Right
                    || (st.halign == HAlign::Auto && s.value(r, c).num().is_some()),
                "text-align:right;",
            );
            if let Some(c) = st.color {
                _ = write!(css, "color:#{c:06X};");
            }
            if let Some(c) = st.fill {
                _ = write!(css, "background:#{c:06X};");
            }
            for (k, n) in ["left", "right", "top", "bottom"].iter().enumerate() {
                if let Some(e) = st.borders[k] {
                    _ = write!(
                        css,
                        "border-{n}:{}px solid #{:06X};",
                        e.line.width().ceil(),
                        e.color.unwrap_or(0)
                    );
                }
            }
            let mut text = String::new();
            escape(&b.text(s, r, c), &mut text, false);
            let span = m.map_or(String::new(), |m| {
                format!(" colspan=\"{}\" rowspan=\"{}\"", m.cols(), m.rows())
            });
            let text = text.replace('\n', "<br>");
            _ = write!(
                o,
                "<td{span} style=\"{css}\">{}</td>",
                match s.links.get(&cell(r, c)).filter(|l| !l.url.starts_with('#')) {
                    Some(l) => {
                        let mut u = String::new();
                        escape(&l.url, &mut u, true);
                        format!("<a href=\"{u}\">{text}</a>")
                    }
                    None => text,
                }
            );
        }
        o.push_str("</tr>");
    }
    o + "</table>"
}
fn decode(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        o.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest
            .char_indices()
            .take(12)
            .find(|x| x.1 == ';')
            .map(|x| x.0);
        let got = end.and_then(|e| {
            let n = &rest[1..e];
            let c = match n {
                "nbsp" => ' ',
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let d = n.strip_prefix('#')?;
                    let v = d
                        .strip_prefix(['x', 'X'])
                        .map_or_else(|| d.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
                    if v == 160 {
                        ' '
                    } else {
                        char::from_u32(v)?
                    }
                }
            };
            Some((c, e + 1))
        });
        let (c, n) = got.unwrap_or(('&', 1));
        o.push(c);
        rest = &rest[n..];
    }
    o + rest
}
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low.get(from..)?.find(name) {
        let i = from + i;
        from = i + name.len();
        if !low[..i].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let v = tag[from..].trim_start().strip_prefix('=')?.trim_start();
        return Some(match v.chars().next()? {
            q @ ('"' | '\'') => v[1..].split(q).next()?,
            _ => v
                .split(|c: char| c.is_ascii_whitespace() || c == '>')
                .next()?,
        });
    }
    None
}
fn css(s: &mut Style, text: &str) {
    for d in text.split(';') {
        let Some((k, v)) = d.split_once(':') else {
            continue;
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        let low = v.to_ascii_lowercase();
        let color = |v: &str| {
            let c = v
                .strip_prefix("rgb(")
                .and_then(|x| x.strip_suffix(')'))
                .map_or_else(
                    || Color::parse(v),
                    |x| {
                        let p: Vec<u32> =
                            x.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                        (p.len() == 3 && p.iter().all(|n| *n < 256))
                            .then(|| rgb(p[0] << 16 | p[1] << 8 | p[2]))
                    },
                );
            c.or(match v {
                "white" => Some(rgb(0xFFFFFF)),
                "black" => Some(rgb(0)),
                "red" => Some(rgb(0xFF0000)),
                "yellow" => Some(rgb(0xFFFF00)),
                "blue" => Some(rgb(0xFF)),
                "green" => Some(rgb(0x8000)),
                _ => None,
            })
            .map(|c| c.to_rgb() & 0xFFFFFF)
        };
        match &*k {
            "font-weight" => s.bold = low == "bold" || low.parse::<u32>().is_ok_and(|n| n >= 600),
            "font-style" => s.italic = low == "italic",
            "text-decoration" | "text-decoration-line" => {
                s.underline = low.contains("underline") as u8;
                s.strike = low.contains("line-through");
            }
            "color" => s.color = color(&low).filter(|c| *c != 0),
            "background" | "background-color" => {
                s.fill =
                    color(low.split_whitespace().next().unwrap_or("")).filter(|c| *c != 0xFFFFFF)
            }
            "text-align" => {
                s.halign = match &*low {
                    "center" => HAlign::Center,
                    "left" => HAlign::Left,
                    "right" => HAlign::Right,
                    _ => HAlign::Auto,
                }
            }
            "font-size" => {
                let n = |u: &str| {
                    low.strip_suffix(u)
                        .and_then(|n| n.trim().parse::<f32>().ok())
                };
                if let Some(p) = n("pt")
                    .or_else(|| n("px").map(|p| p * 0.75))
                    .filter(|p| (4.0..200.).contains(p))
                {
                    s.size = (p * 2.).round() as u16;
                }
            }
            "font-family" => {
                let f = v
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches(['"', '\'']);
                if !f.is_empty() && f.len() < 60 && !f.contains("Plex Sans Arabic") {
                    s.font = Some(f.into());
                }
            }
            "white-space" => s.wrap = low == "normal" && s.wrap,
            _ => {}
        }
    }
}
/// Reads the first table of an HTML fragment. Text outside tables is left to plain pasting.
pub fn read_html(h: &str, day_first: bool) -> Option<Clip> {
    let low = h.to_ascii_lowercase();
    let from = low.find("<table")?;
    let mut classes: HashMap<String, String> = HashMap::new();
    if let Some((a, z)) = low
        .find("<style")
        .and_then(|a| Some((a, low[a..].find("</style")? + a)))
    {
        for rule in h[a..z].split('}') {
            if let Some((name, body)) = rule.split_once('{') {
                for n in name.split(',') {
                    if let Some(c) = n.rsplit('.').next().filter(|_| n.contains('.')) {
                        classes.insert(c.trim().to_string(), body.replace(['\r', '\n'], " "));
                    }
                }
            }
        }
    }
    let end = low[from..].find("</table").map_or(h.len(), |e| from + e);
    let mut b = Book::new("x");
    b.day_first = day_first;
    let mut taken: HashMap<(u32, u32), ()> = HashMap::new();
    let (mut r, mut c) = (-1i64, 0u32);
    let mut open: Option<(String, Style, u32, u32, Option<String>)> = None;
    let mut rest = &h[from..end];
    let mut size = (0u32, 0u32);
    let mut close = |open: &mut Option<(String, Style, u32, u32, Option<String>)>,
                     b: &mut Book,
                     r: i64,
                     c: &mut u32| {
        let Some((text, st, cs, rs, link)) = open.take() else {
            return;
        };
        let r = r.max(0) as u32;
        while taken.contains_key(&(r, *c)) {
            *c += 1;
        }
        if r + rs >= MAX_ROWS || *c + cs >= MAX_COLS {
            return;
        }
        let lines: Vec<String> = text
            .split('\n')
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        csv::put_plain(b, 0, r, *c, lines.join("\n").trim());
        let id = b.sheets[0].style(r, *c);
        let mut st = st;
        st.format = b.styles.get(id).format.clone();
        let id = b.styles.intern(st);
        let s = b.sheet_mut(0);
        s.set_style(r, *c, id);
        if let Some(u) = link.as_deref().and_then(xlsx_read::safe_url) {
            Arc::make_mut(&mut s.links).insert(
                cell(r, *c),
                Link {
                    url: u.into(),
                    tip: "".into(),
                },
            );
        }
        if cs > 1 || rs > 1 {
            for y in r..r + rs {
                for x in *c..*c + cs {
                    taken.insert((y, x), ());
                }
            }
            b.merge(0, range(r, *c, r + rs - 1, *c + cs - 1), Join::All);
        }
        size = (size.0.max(r + rs), size.1.max(*c + cs));
        *c += cs;
    };
    while let Some(i) = rest.find('<') {
        if let Some(o) = &mut open {
            o.0.push_str(&decode(&rest[..i].replace(['\r', '\n'], " ")));
        }
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        let e = rest.find('>').unwrap_or(rest.len() - 1);
        let tag = &rest[1..e];
        let name = tag
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let ending = tag
            .starts_with('/')
            .then(|| tag[1..].trim().to_ascii_lowercase());
        match (&*name, ending.as_deref()) {
            ("tr", _) => {
                close(&mut open, &mut b, r, &mut c);
                r += 1;
                c = 0;
            }
            ("td" | "th", _) => {
                close(&mut open, &mut b, r, &mut c);
                let mut st = Style {
                    bold: name == "th",
                    ..Default::default()
                };
                for k in attr(tag, "class").unwrap_or("").split_whitespace() {
                    if let Some(t) = classes.get(k) {
                        css(&mut st, t);
                    }
                }
                if let Some(c) = attr(tag, "bgcolor") {
                    css(&mut st, &format!("background:{c}"));
                }
                css(&mut st, &decode(attr(tag, "style").unwrap_or("")));
                let n = |k| {
                    attr(tag, k)
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1000)
                };
                open = Some((String::new(), st, n("colspan"), n("rowspan"), None));
            }
            (_, Some("td" | "th" | "tr")) => close(&mut open, &mut b, r, &mut c),
            ("br", _) => {
                if let Some(o) = &mut open {
                    o.0.push('\n');
                }
            }
            (_, Some("p" | "div")) => {
                if let Some(o) = &mut open {
                    o.0.push('\n');
                }
            }
            ("b" | "strong" | "i" | "em" | "u" | "a" | "span" | "font", None) => {
                if let Some(o) = &mut open {
                    match &*name {
                        "b" | "strong" => o.1.bold = true,
                        "i" | "em" => o.1.italic = true,
                        "u" => o.1.underline = 1,
                        "a" => o.4 = attr(tag, "href").map(decode),
                        _ if o.0.trim().is_empty() => {
                            css(&mut o.1, &decode(attr(tag, "style").unwrap_or("")))
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        rest = rest.get(e + 1..).unwrap_or("");
    }
    close(&mut open, &mut b, r, &mut c);
    (size.0 > 0).then(|| b.copy(0, range(0, 0, size.0 - 1, size.1.max(1) - 1)))
}
