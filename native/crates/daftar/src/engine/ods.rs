//! Reads and writes OpenDocument spreadsheets.
use super::book::*;
use super::edit::Join;
use super::parse::{tokenize, Tok};
use super::sheet::*;
use super::style::*;
use super::value::*;
use quick_xml::events::{BytesStart, Event};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::Arc;
use warraq_chart::numfmt;
use warraq_ooxml::{el, entity, escape, Node, Package};

const BAD: &str = "This spreadsheet is damaged and could not be opened.";
const PX: f32 = 96.;

fn length(s: &str) -> Option<f32> {
    let s = s.trim();
    let at = s.find(|c: char| c.is_ascii_alphabetic())?;
    let n: f32 = s[..at].parse().ok()?;
    let k = match &s[at..] {
        "in" => PX,
        "cm" => PX / 2.54,
        "mm" => PX / 25.4,
        "pt" => PX / 72.,
        "pc" => PX / 6.,
        "px" => 1.,
        _ => return None,
    };
    Some(n * k).filter(|v| v.is_finite() && v.abs() < 1e5)
}
fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.strip_prefix('#')?, 16)
        .ok()
        .filter(|_| s.len() == 7)
}
/// Turns a number style into a format code.
fn code_of(n: &Node) -> String {
    let mut o = String::new();
    let long = |n: &Node| n.attr("style") == Some("long");
    for e in n.elements() {
        match local(&e.name) {
            "number" | "scientific-number" => {
                let dec = e.num("decimal-places").unwrap_or(0.).clamp(0., 30.) as usize;
                let min = e.num("min-integer-digits").unwrap_or(1.).clamp(0., 30.) as usize;
                let body = format!("{}{}", "0".repeat(min), if min == 0 { "#" } else { "" });
                if e.attr("grouping") == Some("true") {
                    o.push_str(&format!(
                        "#,{}{body}",
                        "#".repeat(3usize.saturating_sub(body.len()))
                    ));
                } else {
                    o.push_str(&body);
                }
                if dec > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(dec));
                }
                if local(&e.name) == "scientific-number" {
                    o.push_str(&format!(
                        "E+{}",
                        "0".repeat(
                            e.num("min-exponent-digits").unwrap_or(2.).clamp(1., 9.) as usize
                        )
                    ));
                }
            }
            "fraction" => {
                let q = |k| "?".repeat(e.num(k).unwrap_or(1.).clamp(1., 5.) as usize);
                o.push_str(&format!(
                    "# {}/{}",
                    q("min-numerator-digits"),
                    q("min-denominator-digits")
                ));
            }
            "text" | "currency-symbol" => {
                let t = e.text();
                if t.chars().all(|c| " -/:.,%()".contains(c)) {
                    o.push_str(&t)
                } else {
                    o.push_str(&format!("\"{}\"", t.replace('"', "")))
                }
            }
            "day" => o.push_str(if long(e) { "dd" } else { "d" }),
            "day-of-week" => o.push_str(if long(e) { "dddd" } else { "ddd" }),
            "month" => o.push_str(match (e.attr("textual") == Some("true"), long(e)) {
                (true, true) => "mmmm",
                (true, _) => "mmm",
                (_, true) => "mm",
                _ => "m",
            }),
            "year" => o.push_str(if long(e) { "yyyy" } else { "yy" }),
            "hours" => o.push_str(if long(e) { "hh" } else { "h" }),
            "minutes" => o.push_str(if long(e) { "mm" } else { "m" }),
            "seconds" => o.push_str(if long(e) { "ss" } else { "s" }),
            "am-pm" => o.push_str("AM/PM"),
            "text-content" => o.push('@'),
            _ => {}
        }
    }
    if n.attr("truncate-on-overflow") == Some("false") {
        o = o.replacen("hh", "[h]", 1);
    }
    if o.is_empty() {
        "General".into()
    } else {
        o
    }
}
fn local(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
}
#[derive(Default)]
struct Styles_ {
    cells: HashMap<String, u32>,
    widths: HashMap<String, f32>,
    heights: HashMap<String, (f32, bool)>,
    tables: HashMap<String, (bool, bool)>,
}
fn styles(b: &Book, parts: &[&Node]) -> Styles_ {
    let mut out = Styles_::default();
    let mut codes: HashMap<&str, String> = HashMap::new();
    let mut raw: HashMap<(&str, &str), &Node> = HashMap::new();
    for p in parts {
        for group in ["styles", "automatic-styles"] {
            for n in p.child(group).into_iter().flat_map(Node::elements) {
                match (local(&n.name), n.attr("name")) {
                    (
                        "number-style" | "currency-style" | "percentage-style" | "date-style"
                        | "time-style" | "text-style" | "boolean-style",
                        Some(name),
                    ) => _ = codes.insert(name, code_of(n)),
                    ("style", Some(name)) => {
                        _ = raw.insert((n.attr("family").unwrap_or(""), name), n)
                    }
                    ("default-style", _) => _ = raw.insert((n.attr("family").unwrap_or(""), ""), n),
                    _ => {}
                }
            }
        }
    }
    for ((family, name), n) in &raw {
        let prop = |k: &str| n.child(k);
        match *family {
            "table-column" => {
                _ = prop("table-column-properties")
                    .and_then(|p| length(p.attr("column-width")?))
                    .map(|w| out.widths.insert(name.to_string(), w))
            }
            "table-row" => {
                if let Some(p) = prop("table-row-properties") {
                    if let Some(h) = p.attr("row-height").and_then(length) {
                        out.heights.insert(
                            name.to_string(),
                            (h, p.attr("use-optimal-row-height") == Some("false")),
                        );
                    }
                }
            }
            "table" => {
                let p = prop("table-properties");
                out.tables.insert(
                    name.to_string(),
                    (
                        p.and_then(|p| p.attr("writing-mode"))
                            .is_some_and(|m| m.starts_with("rl")),
                        p.and_then(|p| p.attr("display")) != Some("false"),
                    ),
                );
            }
            "table-cell" => {
                // Parents come first, so that a style can change what it inherits.
                let mut chain = vec![*n];
                let mut at = n.attr("parent-style-name");
                while let Some(p) = at
                    .and_then(|a| raw.get(&("table-cell", a)))
                    .filter(|_| chain.len() < 12)
                {
                    chain.push(p);
                    at = p.attr("parent-style-name");
                }
                let mut s = Style::default();
                for n in chain.iter().rev() {
                    apply(&mut s, n);
                    if let Some(c) = n.attr("data-style-name").and_then(|d| codes.get(d)) {
                        s.set_format(c);
                    }
                }
                out.cells.insert(name.to_string(), b.styles.intern(s));
            }
            _ => {}
        }
    }
    out
}
fn apply(s: &mut Style, n: &Node) {
    if let Some(p) = n.child("table-cell-properties") {
        if let Some(c) = p.attr("background-color") {
            s.fill = hex(c);
        }
        for (k, side) in [
            ("border-left", LEFT),
            ("border-right", RIGHT),
            ("border-top", TOP),
            ("border-bottom", BOTTOM),
        ] {
            if let Some(v) = p.attr(k).or_else(|| p.attr("border")) {
                s.borders[side] = line(v);
            }
        }
        match p.attr("vertical-align") {
            Some("top") => s.valign = VAlign::Top,
            Some("middle") => s.valign = VAlign::Middle,
            Some("bottom") => s.valign = VAlign::Bottom,
            _ => {}
        }
        if let Some(w) = p.attr("wrap-option") {
            s.wrap = w == "wrap";
        }
        if let Some(a) = p.num("rotation-angle") {
            let a = a.rem_euclid(360.);
            s.rotation = if a > 180. { a - 360. } else { a }.clamp(-90., 90.) as i16;
        }
        if p.attr("shrink-to-fit") == Some("true") {
            s.shrink = true;
        }
    }
    if let Some(p) = n.child("paragraph-properties") {
        match p.attr("text-align") {
            Some("center") => s.halign = HAlign::Center,
            Some("end" | "right") => s.halign = HAlign::Right,
            Some("start" | "left") => s.halign = HAlign::Left,
            Some("justify") => s.halign = HAlign::Justify,
            _ => {}
        }
        if let Some(m) = p.attr("margin-left").and_then(length) {
            s.indent = (m / 9.).round().clamp(0., 15.) as u8;
        }
        match p.attr("writing-mode") {
            Some("rl-tb") => s.rtl = Some(true),
            Some("lr-tb") => s.rtl = Some(false),
            _ => {}
        }
    }
    if let Some(p) = n.child("text-properties") {
        if let Some(w) = p.attr("font-weight") {
            s.bold = w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600);
        }
        if let Some(w) = p.attr("font-style") {
            s.italic = w != "normal";
        }
        if let Some(w) = p.attr("text-underline-style") {
            s.underline = if w == "none" {
                0
            } else if p.attr("text-underline-type") == Some("double") {
                2
            } else {
                1
            };
        }
        if let Some(w) = p.attr("text-line-through-style") {
            s.strike = w != "none";
        }
        if let Some(c) = p.attr("color").and_then(hex) {
            s.color = Some(c).filter(|c| *c != 0);
        }
        if let Some(z) = p
            .attr("font-size")
            .and_then(|z| z.strip_suffix("pt")?.parse::<f32>().ok())
        {
            s.size = (z * 2.).round().clamp(2., 800.) as u16;
        }
        if let Some(f) = p.attr("font-name").or_else(|| p.attr("font-family")) {
            s.font = Some(f.trim_matches('\'').into());
        }
    }
}
fn line(v: &str) -> Option<Border> {
    let mut w = 1.;
    let mut b = Border::default();
    let mut on = false;
    for p in v.split_whitespace() {
        match p {
            "none" => return None,
            "solid" => on = true,
            "double" | "double-thin" => (on, b.line) = (true, Line::Double),
            "dotted" => (on, b.line) = (true, Line::Dotted),
            "dashed" | "fine-dashed" => (on, b.line) = (true, Line::Dashed),
            "dash-dot" => (on, b.line) = (true, Line::DashDot),
            "dash-dot-dot" => (on, b.line) = (true, Line::DashDotDot),
            p => {
                if let Some(c) = hex(p) {
                    b.color = Some(c).filter(|c| *c != 0);
                } else if let Some(l) = length(p) {
                    w = l;
                }
            }
        }
    }
    if b.line == Line::Thin {
        b.line = if w > 3. {
            Line::Thick
        } else if w > 1.7 {
            Line::Medium
        } else {
            Line::Thin
        };
    }
    on.then_some(b)
}
/// `of:=SUM([.A1:.B2];[$Sheet2.A1])` as people type it.
pub fn import(f: &str) -> Option<String> {
    let f = f
        .strip_prefix("of:")
        .or_else(|| f.strip_prefix("oooc:"))
        .unwrap_or(f);
    let f = f.strip_prefix('=')?;
    let (mut o, mut rest) = (String::new(), f);
    while let Some(c) = rest.chars().next() {
        match c {
            '"' => {
                let end = rest[1..].find('"').map_or(rest.len(), |e| e + 2);
                o.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            '[' => {
                let end = rest.find(']')?;
                o.push_str(&reference(&rest[1..end])?);
                rest = &rest[end + 1..];
            }
            ';' => {
                o.push(',');
                rest = &rest[1..];
            }
            '~' => return None,
            c => {
                o.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    for (a, b) in [
        ("COM.MICROSOFT.", ""),
        ("ORG.LIBREOFFICE.", ""),
        ("ORG.OPENOFFICE.", ""),
        ("|", ";"),
    ] {
        o = o.replace(a, b);
    }
    Some(o)
}
/// `$Sheet1.$A$1:.B2` as `Sheet1!$A$1:B2`.
fn reference(t: &str) -> Option<String> {
    let part = |t: &str| -> Option<(Option<String>, String)> {
        let dot = if t.starts_with('\'') || t.starts_with("$'") {
            t.rfind("'.")? + 1
        } else {
            t.rfind('.')?
        };
        let (s, c) = (t[..dot].trim_start_matches('$'), &t[dot + 1..]);
        let name = s
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .map_or(s.to_string(), |s| s.replace("''", "'"));
        Some(((!name.is_empty()).then_some(name), c.to_string()))
    };
    if t.contains("#REF!") {
        return Some("#REF!".into());
    }
    let mut out = String::new();
    // A colon inside a quoted sheet name does not split the range.
    let cut = t
        .char_indices()
        .fold((None, false), |(at, q), (i, c)| {
            if c == '\'' {
                (at, !q)
            } else if c == ':' && !q {
                (at.or(Some(i)), q)
            } else {
                (at, q)
            }
        })
        .0;
    let (a, b) = cut.map_or((t, None), |i| (&t[..i], Some(&t[i + 1..])));
    let (s, a) = part(a)?;
    if let Some(s) = s {
        out.push_str(&quote_sheet(&s));
        out.push('!');
    }
    out.push_str(&a);
    if let Some(b) = b {
        out.push(':');
        out.push_str(&part(b)?.1);
    }
    Some(out)
}
fn attr<'a>(e: &'a BytesStart, k: &[u8]) -> Option<Cow<'a, str>> {
    let a = e
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.as_ref() == k)?;
    let raw = match a.value {
        Cow::Borrowed(b) => std::str::from_utf8(b).ok().map(Cow::Borrowed),
        Cow::Owned(b) => String::from_utf8(b).ok().map(Cow::Owned),
    }?;
    Some(if raw.contains('&') {
        Cow::Owned(quick_xml::escape::unescape(&raw).ok()?.into_owned())
    } else {
        raw
    })
}
fn seconds(t: &str) -> Option<f64> {
    // PT12H30M05S
    let (mut n, mut v) = (String::new(), 0.);
    for c in t.strip_prefix("PT")?.chars() {
        match c {
            'H' | 'M' | 'S' => {
                v += n.parse::<f64>().ok()?
                    * match c {
                        'H' => 3600.,
                        'M' => 60.,
                        _ => 1.,
                    };
                n.clear();
            }
            c => n.push(c),
        }
    }
    Some(v)
}

pub fn read(bytes: &[u8]) -> Result<Book, String> {
    let pack = Package::read(bytes).map_err(|_| BAD.to_string())?;
    let content = pack.get("content.xml").ok_or(BAD)?;
    if pack
        .xml("META-INF/manifest.xml")
        .is_some_and(|m| m.elements().any(|e| e.child("encryption-data").is_some()))
    {
        return Err("This spreadsheet is protected with a password. Remove the password in the program that made it, then open it again.".into());
    }
    let text = warraq_ooxml::utf8(content).map_err(|_| BAD.to_string())?;
    // Styles come before the cells, so they can be read as a small document of their own.
    let from = text.find("<office:body").ok_or(BAD)?;
    let head =
        warraq_ooxml::parse(format!("{}</office:document-content>", &text[..from]).as_bytes())
            .map_err(|_| BAD.to_string())?;
    let shared = pack.xml("styles.xml");
    let mut b = Book {
        day_first: true,
        ..Book::empty()
    };
    let parts: Vec<&Node> = shared.iter().chain([&head]).collect();
    let st = styles(&b, &parts);
    let mut r = quick_xml::Reader::from_str(&text[from..]);
    r.config_mut().check_end_names = false;
    r.config_mut().allow_unmatched_ends = true;
    let bad = |_| BAD.to_string();
    let mut lost: Vec<[&'static str; 2]> = vec![];
    let mut lose = |x: [&'static str; 2]| {
        if !lost.contains(&x) {
            lost.push(x)
        }
    };
    // Position while reading.
    let (mut i, mut row, mut col, mut rows) = (usize::MAX, 0u32, 0u32, 1u32);
    let (mut next_col, mut depth_sub, mut in_note, mut in_shape) = (0u32, 0u32, false, 0u32);
    let mut row_from = 0u32;
    struct Now {
        value: Value,
        formula: Option<String>,
        style: u32,
        times: u32,
        text: String,
        paras: u32,
        typed: bool,
        span: (u32, u32),
        note: String,
        author: String,
        link: Option<String>,
        covered: bool,
        matrix: (u32, u32),
    }
    let mut now: Option<Now> = None;
    let mut col_style: BTreeMap<u32, u32> = BTreeMap::new();
    let mut quiet = false;
    // Results of array formulas are worked out again, not kept as values.
    let mut filled: Vec<Range> = vec![];
    let mut author = false;
    loop {
        let ev = r.read_event().map_err(bad)?;
        let empty = matches!(ev, Event::Empty(_));
        let mut ending: Option<Vec<u8>> = None;
        match &ev {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name();
                match name.as_ref() {
                    b"table:table" if i == usize::MAX || depth_sub == 0 => {
                        depth_sub += !empty as u32;
                        let n = attr(e, b"table:name").unwrap_or_default().to_string();
                        i = b.push_sheet(&n);
                        (row, next_col, rows) = (0, 0, 1);
                        col_style.clear();
                        filled.clear();
                        let (rtl, shown) = attr(e, b"table:style-name")
                            .and_then(|s| st.tables.get(&*s).copied())
                            .unwrap_or((false, true));
                        let s = b.sheet_mut(i);
                        s.rtl = rtl;
                        s.hidden = !shown;
                    }
                    b"table:table" => depth_sub += !empty as u32,
                    b"table:table-column" if i != usize::MAX => {
                        let n = attr(e, b"table:number-columns-repeated")
                            .and_then(|v| v.parse::<u32>().ok())
                            .unwrap_or(1)
                            .min(MAX_COLS - next_col.min(MAX_COLS));
                        let w =
                            attr(e, b"table:style-name").and_then(|s| st.widths.get(&*s).copied());
                        let hidden = attr(e, b"table:visibility").is_some_and(|v| v != "visible");
                        let id = attr(e, b"table:default-cell-style-name")
                            .and_then(|s| st.cells.get(&*s).copied())
                            .unwrap_or(0);
                        let s = b.sheet_mut(i);
                        let whole = next_col + n >= MAX_COLS;
                        if let Some(w) = w.filter(|w| (w - s.widths.default).abs() > 0.5) {
                            // A width for all the rest is the sheet's own default.
                            let end = if whole {
                                next_col + n.min(256)
                            } else {
                                next_col + n
                            };
                            Arc::make_mut(&mut s.widths)
                                .edit(next_col..end, |_, z| (z.size, z.fixed) = (w, true));
                        }
                        if hidden {
                            Arc::make_mut(&mut s.widths)
                                .edit(next_col..next_col + n.min(1024), |_, z| z.hidden = true);
                        }
                        if id != 0 {
                            for c in next_col..next_col + n {
                                col_style.insert(c, id);
                            }
                            if !whole {
                                Arc::make_mut(&mut s.col_styles)
                                    .extend((next_col..next_col + n).map(|c| (c, id)));
                            }
                        }
                        next_col += n;
                    }
                    b"table:table-row" if i != usize::MAX => {
                        rows = attr(e, b"table:number-rows-repeated")
                            .and_then(|v| v.parse::<u32>().ok())
                            .unwrap_or(1)
                            .max(1);
                        (col, row_from) = (0, row);
                        if row < MAX_ROWS {
                            let h = attr(e, b"table:style-name")
                                .and_then(|s| st.heights.get(&*s).copied());
                            let hidden = attr(e, b"table:visibility").map_or(0, |v| match &*v {
                                "collapse" => 1,
                                "filter" => 2,
                                _ => 0,
                            });
                            let s = b.sheet_mut(i);
                            let d = s.heights.default;
                            if rows < 20_000
                                && (hidden > 0 || h.is_some_and(|h| (h.0 - d).abs() > 2.5))
                            {
                                Arc::make_mut(&mut s.heights).edit(
                                    row..(row + rows).min(MAX_ROWS),
                                    |_, z| {
                                        (z.size, z.fixed) = h.unwrap_or((d, false));
                                        z.hidden = hidden == 1;
                                        z.filtered = hidden == 2;
                                    },
                                );
                            }
                        }
                        if empty {
                            row = row.saturating_add(rows);
                        }
                    }
                    b"table:table-cell" | b"table:covered-table-cell"
                        if i != usize::MAX && now.is_none() =>
                    {
                        let n = |k: &[u8]| {
                            attr(e, k)
                                .and_then(|v| v.parse::<u32>().ok())
                                .unwrap_or(1)
                                .max(1)
                        };
                        let kind = attr(e, b"office:value-type")
                            .or_else(|| attr(e, b"calcext:value-type"))
                            .unwrap_or_default();
                        let val = |k: &[u8]| attr(e, k);
                        let value = match &*kind {
                            "float" | "percentage" | "currency" => val(b"office:value")
                                .and_then(|v| v.parse::<f64>().ok())
                                .map_or(Value::Empty, Value::finite),
                            "boolean" => {
                                (val(b"office:boolean-value").as_deref() == Some("true")).into()
                            }
                            "date" => val(b"office:date-value")
                                .and_then(|v| parse_date(&v.replace('T', " "), false))
                                .map_or(Value::Empty, Value::Num),
                            "time" => val(b"office:time-value")
                                .and_then(|v| seconds(&v))
                                .map_or(Value::Empty, |v| Value::Num(v / 86400.)),
                            "string" => val(b"office:string-value")
                                .map_or(Value::Empty, |v| v.into_owned().into()),
                            _ => Value::Empty,
                        };
                        let own =
                            attr(e, b"table:style-name").and_then(|s| st.cells.get(&*s).copied());
                        now = Some(Now {
                            formula: attr(e, b"table:formula").map(|f| f.into_owned()),
                            style: own.or_else(|| col_style.get(&col).copied()).unwrap_or(0),
                            times: n(b"table:number-columns-repeated"),
                            text: String::new(),
                            paras: 0,
                            typed: kind == "string" && value.is_empty(),
                            value,
                            span: (
                                n(b"table:number-rows-spanned"),
                                n(b"table:number-columns-spanned"),
                            ),
                            note: String::new(),
                            author: String::new(),
                            link: None,
                            matrix: (
                                n(b"table:number-matrix-rows-spanned"),
                                n(b"table:number-matrix-columns-spanned"),
                            ),
                            covered: name.as_ref() == b"table:covered-table-cell",
                        });
                        if empty {
                            ending = Some(b"table:table-cell".to_vec());
                        }
                    }
                    b"office:annotation" => in_note = !empty,
                    b"dc:creator" => author = !empty && in_note,
                    b"dc:date" => quiet = !empty,
                    n if n.starts_with(b"draw:") => {
                        lose(["Charts and pictures", "الرسوم والصور"]);
                        in_shape += (!empty && in_shape == 0 && !in_note) as u32;
                    }
                    b"text:p" => {
                        if let Some(k) = now.as_mut().filter(|_| in_shape == 0) {
                            if in_note {
                                if !k.note.is_empty() {
                                    k.note.push('\n');
                                }
                            } else {
                                if k.paras > 0 {
                                    k.text.push('\n');
                                }
                                k.paras += 1;
                            }
                        }
                    }
                    b"text:s" | b"text:tab" | b"text:line-break" => {
                        if let Some(k) = now.as_mut().filter(|_| in_shape == 0) {
                            let t = match name.as_ref() {
                                b"text:tab" => "\t".to_string(),
                                b"text:line-break" => "\n".into(),
                                _ => " ".repeat(
                                    attr(e, b"text:c")
                                        .and_then(|c| c.parse().ok())
                                        .unwrap_or(1)
                                        .min(1000),
                                ),
                            };
                            if in_note {
                                k.note.push_str(&t)
                            } else {
                                k.text.push_str(&t)
                            }
                        }
                    }
                    b"text:a" => {
                        if let Some(k) = &mut now {
                            k.link = attr(e, b"xlink:href").map(Cow::into_owned);
                        }
                    }
                    b"table:named-range" => {
                        let (n, t) = (
                            attr(e, b"table:name"),
                            attr(e, b"table:cell-range-address").and_then(|t| reference(&t)),
                        );
                        if let (Some(n), Some(t)) = (n, t) {
                            b.set_name(&n, &t, None);
                        }
                    }
                    b"table:database-range"
                        if attr(e, b"table:display-filter-buttons").as_deref() == Some("true") =>
                    {
                        if let Some((s, g)) = attr(e, b"table:target-range-address")
                            .and_then(|t| reference(&t))
                            .and_then(|t| super::link::areas(&b, 0, &t).first().copied())
                        {
                            b.sheet_mut(s).filter = Some(Arc::new(Filter {
                                range: g,
                                cols: BTreeMap::new(),
                            }));
                        }
                    }
                    b"table:content-validation" => {
                        lose(["Data validation", "التحقق من صحة البيانات"])
                    }
                    b"calcext:conditional-format" => {
                        lose(["Conditional formatting", "التنسيق الشرطي"])
                    }
                    b"table:data-pilot-table" => {
                        lose(["Pivot table settings", "إعدادات الجداول المحورية"])
                    }
                    _ => {}
                }
            }
            Event::End(e) => ending = Some(e.name().as_ref().to_vec()),
            Event::Text(t) if !quiet && in_shape == 0 => {
                if let Some(k) = &mut now {
                    let t = t.decode().map_err(|_| BAD.to_string())?;
                    if author {
                        k.author.push_str(&t)
                    } else if in_note {
                        k.note.push_str(&t)
                    } else if k.paras > 0 {
                        k.text.push_str(&t)
                    }
                }
            }
            Event::GeneralRef(e) if !quiet && in_shape == 0 => {
                if let Some(k) = &mut now {
                    let t = entity(e);
                    if in_note {
                        k.note.push_str(&t)
                    } else {
                        k.text.push_str(&t)
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        match ending.as_deref() {
            Some(b"table:table") => {
                depth_sub = depth_sub.saturating_sub(1);
            }
            Some(b"table:table-row") if i != usize::MAX => row = row_from.saturating_add(rows),
            Some(b"office:annotation") => in_note = false,
            Some(b"dc:creator") => author = false,
            Some(b"dc:date") => quiet = false,
            Some(n)
                if n.starts_with(b"draw:")
                    && matches!(
                        n,
                        b"draw:frame"
                            | b"draw:custom-shape"
                            | b"draw:rect"
                            | b"draw:line"
                            | b"draw:g"
                    ) =>
            {
                in_shape = 0
            }
            Some(b"table:table-cell" | b"table:covered-table-cell") => {
                let Some(k) = now.take() else { continue };
                in_shape = 0;
                let v = if k.typed {
                    Value::Text(k.text.clone().into())
                } else if k.value.is_empty() && !k.text.is_empty() {
                    Error::parse(&k.text).map_or_else(|| k.text.clone().into(), Value::Err)
                } else {
                    k.value.clone()
                };
                let blank = v.is_empty() && k.formula.is_none();
                // Repeats fill the rest of the sheet when they are only empty space.
                if row < MAX_ROWS
                    && col < MAX_COLS
                    && (!blank || k.style != 0 || !k.note.is_empty())
                {
                    let (h, w) = (rows.min(MAX_ROWS - row), k.times.min(MAX_COLS - col));
                    let f = k
                        .formula
                        .as_deref()
                        .and_then(import)
                        .map(|f| Formula::new(&f));
                    if k.formula.is_some() && f.is_none() {
                        lose([
                            "Some formulas, kept as their results",
                            "بعض الصيغ، بقيت نتائجها",
                        ]);
                    }
                    let far = h as u64 * w as u64 > 200_000 || (blank && (w > 512 || h > 5000));
                    let base = col_style.get(&col).copied().unwrap_or(0);
                    let s = b.sheet_mut(i);
                    if !(blank && far) {
                        for r in row..row + h {
                            for c in col..col + w {
                                if k.style != 0 && (!blank || k.style != base) {
                                    s.set_style(r, c, k.style);
                                }
                                if !k.covered {
                                    if let Some(f) = &f {
                                        s.set_formula(r, c, Some(f.clone()));
                                    }
                                    if !v.is_empty()
                                        && !(f.is_none() && filled.iter().any(|g| g.has(r, c)))
                                    {
                                        s.set_value(r, c, v.clone());
                                    }
                                }
                            }
                        }
                    }
                    let at = cell(row, col);
                    if !k.note.is_empty() {
                        Arc::make_mut(&mut s.notes).insert(
                            at,
                            Note {
                                text: k.note.into(),
                                author: k.author.into(),
                            },
                        );
                    }
                    if let Some(u) = k.link.as_deref() {
                        let u = match u.strip_prefix('#') {
                            Some(t) => Some(format!(
                                "#{}",
                                t.rsplit_once('.').map_or(t.to_string(), |(s, c)| format!(
                                    "{}!{c}",
                                    quote_sheet(s.trim_matches('\''))
                                ))
                            )),
                            None => super::xlsx_read::safe_url(u).map(String::from),
                        };
                        if let Some(u) = u {
                            Arc::make_mut(&mut s.links).insert(
                                at,
                                Link {
                                    url: u.into(),
                                    tip: "".into(),
                                },
                            );
                        }
                    }
                }
                if k.matrix != (1, 1) && row < MAX_ROWS && col < MAX_COLS {
                    filled.push(range(
                        row,
                        col,
                        row.saturating_add(k.matrix.0 - 1).min(MAX_ROWS - 1),
                        col.saturating_add(k.matrix.1 - 1).min(MAX_COLS - 1),
                    ));
                }
                if k.span != (1, 1) && row < MAX_ROWS && col < MAX_COLS {
                    b.merge(
                        i,
                        range(
                            row,
                            col,
                            row.saturating_add(k.span.0 - 1).min(MAX_ROWS - 1),
                            col.saturating_add(k.span.1 - 1).min(MAX_COLS - 1),
                        ),
                        Join::All,
                    );
                }
                col = col.saturating_add(k.times);
            }
            _ => {}
        }
    }
    if b.sheets.is_empty() {
        return Err(BAD.into());
    }
    if let Some(m) = pack.xml("meta.xml") {
        let m = m.child("meta").cloned().unwrap_or_else(|| el("x"));
        let t = |k: &str| m.child(k).map_or(String::new(), |n| n.text());
        b.props = Arc::new(Props {
            title: t("title"),
            author: t("initial-creator"),
            subject: t("subject"),
            description: t("description"),
            created: t("creation-date"),
            modified: t("date"),
            modified_by: t("creator"),
            application: t("generator"),
            ..Default::default()
        });
    }
    settings(&pack, &mut b);
    b.lost = Arc::new(lost);
    Ok(b)
}
/// The open sheet, frozen lines, grid and zoom.
fn settings(pack: &Package, b: &mut Book) {
    let Some(s) = pack.xml("settings.xml") else {
        return;
    };
    fn walk<'a>(n: &'a Node, f: &mut dyn FnMut(&'a Node)) {
        f(n);
        n.elements().for_each(|e| walk(e, f));
    }
    let mut found: Vec<(&str, HashMap<&str, String>)> = vec![];
    let mut active = String::new();
    walk(&s, &mut |n| {
        let name = n.attr("name").unwrap_or("");
        if name == "ActiveTable" {
            active = n.text();
        }
        if name == "Tables" {
            for t in n.elements() {
                found.push((
                    t.attr("name").unwrap_or(""),
                    t.elements()
                        .filter_map(|i| Some((i.attr("name")?, i.text())))
                        .collect(),
                ));
            }
        }
    });
    for (name, m) in found {
        let Some(i) = b.find(name) else { continue };
        let n = |k: &str| m.get(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let s = b.sheet_mut(i);
        s.freeze = cell(
            if n("VerticalSplitMode") == 2 {
                n("VerticalSplitPosition").min(1000)
            } else {
                0
            },
            if n("HorizontalSplitMode") == 2 {
                n("HorizontalSplitPosition").min(200)
            } else {
                0
            },
        );
        s.grid = m.get("ShowGrid").is_none_or(|v| v != "false");
        if (20..=400).contains(&n("ZoomValue")) {
            s.zoom = n("ZoomValue") as f32 / 100.;
        }
    }
    b.active = b.find(&active).unwrap_or(0);
}

const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:version=\"1.3\"";

fn esc(s: &str) -> String {
    let mut o = String::new();
    escape(s, &mut o, true);
    o
}
fn sheet_ref(n: &str) -> String {
    format!("$'{}'", n.replace('\'', "''"))
}
/// A formula in the form OpenDocument files store.
fn export(f: &str) -> Option<String> {
    let mut o = String::from("of:=");
    let mut last = 0;
    for t in tokenize(f).ok()? {
        o.push_str(&f[last..t.start]);
        match &t.tok {
            Tok::Ref(r) => {
                let body = f[t.start..t.end].rsplit('!').next().unwrap_or("");
                let s = r.sheet.as_ref().map_or(String::new(), |s| sheet_ref(s));
                let ps: Vec<&str> = body.split(':').collect();
                // Whole rows and columns are written out to the edge of the sheet.
                let whole = |p: &str, end: bool| {
                    let bare = p.replace('$', "");
                    if bare.bytes().all(|b| b.is_ascii_digit()) {
                        format!("${}{p}", if end { "XFD" } else { "A" })
                    } else if bare.bytes().all(|b| b.is_ascii_alphabetic()) {
                        format!("{p}${}", if end { MAX_ROWS } else { 1 })
                    } else {
                        p.to_string()
                    }
                };
                match ps[..] {
                    [a] => _ = write!(o, "[{s}.{a}]"),
                    [a, b] => _ = write!(o, "[{s}.{}:.{}]", whole(a, false), whole(b, true)),
                    _ => return None,
                }
            }
            Tok::Table(..) => return None,
            _ => {
                let s = &f[t.start..t.end];
                o.push_str(if s == "," {
                    ";"
                } else if s == ";" {
                    "|"
                } else {
                    s
                });
            }
        }
        last = t.end;
    }
    o.push_str(&f[last..]);
    Some(o)
}
/// A format code as an OpenDocument number style, when it can be expressed.
fn number_style(name: &str, code: &str) -> Option<String> {
    let code = code.split(';').next().unwrap_or("");
    if code.contains(['*', '?']) && !code.contains('/') || code.contains("hijri") {
        return None;
    }
    let mut body = String::new();
    let date = numfmt::is_date(code);
    let mut it = code.chars().peekable();
    let (mut digits, mut dec, mut dot, mut group, mut sci) = (0, 0, false, false, false);
    let mut any = false;
    let mut hour = false;
    let text = |body: &mut String, s: &str| {
        if !s.is_empty() {
            _ = write!(body, "<number:text>{}</number:text>", esc(s));
        }
    };
    let flush = |body: &mut String,
                 digits: &mut usize,
                 dec: &mut usize,
                 group: bool,
                 sci: bool,
                 any: &mut bool| {
        if *any {
            _ = write!(body, "<number:{} number:decimal-places=\"{dec}\" number:min-integer-digits=\"{digits}\"{}{}/>", if sci { "scientific-number" } else { "number" }, if group { " number:grouping=\"true\"" } else { "" }, if sci { " number:min-exponent-digits=\"2\"" } else { "" });
            *any = false;
        }
    };
    let mut percent = false;
    let mut long_hours = false;
    while let Some(c) = it.next() {
        let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
            let mut n = 1;
            while it.next_if(|x| x.eq_ignore_ascii_case(&c)).is_some() {
                n += 1;
            }
            n
        };
        match c {
            '0' | '#' if !date => {
                any = true;
                if dot {
                    dec += 1
                } else if c == '0' {
                    digits += 1
                }
            }
            '.' if !date && any => dot = true,
            ',' if !date && any => group = true,
            'E' if !date && any => {
                sci = true;
                while it.next_if(|c| matches!(c, '+' | '-' | '0')).is_some() {}
            }
            '"' => {
                flush(&mut body, &mut digits, &mut dec, group, sci, &mut any);
                let s: String = it.by_ref().take_while(|c| *c != '"').collect();
                text(&mut body, &s);
            }
            '\\' => {
                let s: String = it.next().into_iter().collect();
                text(&mut body, &s);
            }
            '_' => _ = it.next(),
            '[' => {
                let s: String = it.by_ref().take_while(|c| *c != ']').collect();
                if s.eq_ignore_ascii_case("h") || s.eq_ignore_ascii_case("hh") {
                    long_hours = true;
                    hour = true;
                    body.push_str("<number:hours number:style=\"long\"/>");
                }
            }
            'y' | 'Y' if date => body.push_str(if run(&mut it) > 2 {
                "<number:year number:style=\"long\"/>"
            } else {
                "<number:year/>"
            }),
            'd' | 'D' if date => body.push_str(
                [
                    "<number:day/>",
                    "<number:day number:style=\"long\"/>",
                    "<number:day-of-week/>",
                    "<number:day-of-week number:style=\"long\"/>",
                ][run(&mut it).min(4) - 1],
            ),
            'h' | 'H' if date => {
                hour = true;
                body.push_str(if run(&mut it) > 1 {
                    "<number:hours number:style=\"long\"/>"
                } else {
                    "<number:hours/>"
                });
            }
            's' | 'S' if date => body.push_str(if run(&mut it) > 1 {
                "<number:seconds number:style=\"long\"/>"
            } else {
                "<number:seconds/>"
            }),
            'm' | 'M' if date => {
                let n = run(&mut it);
                body.push_str(if hour {
                    [
                        "<number:minutes/>",
                        "<number:minutes number:style=\"long\"/>",
                    ][(n - 1).min(1)]
                } else {
                    [
                        "<number:month/>",
                        "<number:month number:style=\"long\"/>",
                        "<number:month number:textual=\"true\"/>",
                        "<number:month number:textual=\"true\" number:style=\"long\"/>",
                    ][(n - 1).min(3)]
                });
                hour = false;
            }
            'A' if date => {
                while it.next_if(|c| "aAmMpP/".contains(*c)).is_some() {}
                body.push_str("<number:am-pm/>");
            }
            '@' => body.push_str("<number:text-content/>"),
            '?' | '/' if !date && code.contains('/') => return None,
            c => {
                flush(&mut body, &mut digits, &mut dec, group, sci, &mut any);
                percent |= c == '%';
                text(&mut body, &c.to_string());
            }
        }
    }
    flush(&mut body, &mut digits, &mut dec, group, sci, &mut any);
    let kind = if date {
        if body.contains(":day") || body.contains(":year") || body.contains(":month") {
            "date-style"
        } else {
            "time-style"
        }
    } else if percent {
        "percentage-style"
    } else if code == "@" {
        "text-style"
    } else {
        "number-style"
    };
    Some(format!(
        "<number:{kind} style:name=\"{name}\"{}>{body}</number:{kind}>",
        if long_hours {
            " number:truncate-on-overflow=\"false\""
        } else {
            ""
        }
    ))
}
fn cell_style(b: &Book, s: &Style, name: &str, data: Option<&str>) -> String {
    let mut c = String::new();
    if let Some(f) = s.fill {
        _ = write!(c, " fo:background-color=\"#{f:06x}\"");
    }
    for (k, n) in ["left", "right", "top", "bottom"].iter().enumerate() {
        if let Some(e) = s.borders[k] {
            let kind = match e.line {
                Line::Double => "double",
                Line::Dotted | Line::Hair => "dotted",
                Line::Dashed | Line::MediumDashed => "dashed",
                Line::DashDot | Line::MediumDashDot | Line::SlantDashDot => "dash-dot",
                Line::DashDotDot | Line::MediumDashDotDot => "dash-dot-dot",
                _ => "solid",
            };
            let w = if e.line == Line::Double {
                2.5
            } else {
                e.line.width() * 0.75
            };
            _ = write!(
                c,
                " fo:border-{n}=\"{w}pt {kind} #{:06x}\"",
                e.color.unwrap_or(0)
            );
        }
    }
    c.push_str(match s.valign {
        VAlign::Top => " style:vertical-align=\"top\"",
        VAlign::Middle => " style:vertical-align=\"middle\"",
        VAlign::Bottom => " style:vertical-align=\"bottom\"",
    });
    if s.wrap {
        c.push_str(" fo:wrap-option=\"wrap\"");
    }
    if s.shrink {
        c.push_str(" style:shrink-to-fit=\"true\"");
    }
    if s.rotation != 0 {
        _ = write!(
            c,
            " style:rotation-angle=\"{}\"",
            (s.rotation as i32).rem_euclid(360)
        );
    }
    if s.halign != HAlign::Auto {
        c.push_str(" style:text-align-source=\"fix\"");
    }
    let mut p = String::new();
    match s.halign {
        HAlign::Auto => {}
        HAlign::Left => p.push_str(" fo:text-align=\"left\""),
        HAlign::Center => p.push_str(" fo:text-align=\"center\""),
        HAlign::Right => p.push_str(" fo:text-align=\"right\""),
        HAlign::Justify => p.push_str(" fo:text-align=\"justify\""),
    }
    if s.indent > 0 {
        _ = write!(p, " fo:margin-left=\"{}pt\"", s.indent as f32 * 6.75);
    }
    if let Some(r) = s.rtl {
        _ = write!(
            p,
            " style:writing-mode=\"{}\"",
            if r { "rl-tb" } else { "lr-tb" }
        );
    }
    let mut t = String::new();
    let mut font = |k: &str, v: &str| {
        _ = write!(
            t,
            " fo:{k}=\"{v}\" style:{k}-asian=\"{v}\" style:{k}-complex=\"{v}\""
        )
    };
    if s.bold {
        font("font-weight", "bold");
    }
    if s.italic {
        font("font-style", "italic");
    }
    let size = if s.size == 0 { b.size } else { s.size } as f32 / 2.;
    font("font-size", &format!("{size}pt"));
    if let Some(f) = s.font.as_deref().or(b.font.as_deref()) {
        let f = esc(f);
        _ = write!(t, " fo:font-family=\"{f}\" style:font-family-asian=\"{f}\" style:font-family-complex=\"{f}\"");
    }
    if s.underline > 0 {
        _ = write!(t, " style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"{}", if s.underline == 2 { " style:text-underline-type=\"double\"" } else { "" });
    }
    if s.strike {
        t.push_str(" style:text-line-through-style=\"solid\"");
    }
    if let Some(c) = s.color {
        _ = write!(t, " fo:color=\"#{c:06x}\"");
    }
    let data = data.map_or(String::new(), |d| format!(" style:data-style-name=\"{d}\""));
    format!("<style:style style:name=\"{name}\" style:family=\"table-cell\" style:parent-style-name=\"Default\"{data}><style:table-cell-properties{c}/><style:paragraph-properties{p}/><style:text-properties{t}/></style:style>")
}
fn address(b: &Book, i: usize, g: Range) -> String {
    let s = sheet_ref(&b.sheets[i].name);
    let one = |c: Cell| format!("{s}.${}${}", col_name(c.c), c.r + 1);
    format!("{}:{}", one(g.start()), one(g.end()))
}
/// Runs of columns or rows that look the same.
fn runs<T: PartialEq>(end: u32, f: impl Fn(u32) -> T) -> Vec<(u32, u32, T)> {
    let mut out: Vec<(u32, u32, T)> = vec![];
    for k in 0..end {
        let v = f(k);
        match out.last_mut() {
            Some(l) if l.2 == v => l.1 += 1,
            _ => out.push((k, 1, v)),
        }
    }
    out
}
pub fn write(b: &Book) -> Result<Vec<u8>, String> {
    let (mut auto, mut body) = (String::new(), String::new());
    let mut codes: HashMap<Arc<str>, Option<String>> = HashMap::new();
    let mut named: HashMap<u32, String> = HashMap::new();
    let mut sizes: HashMap<(bool, u32, bool), String> = HashMap::new();
    let mut size = |auto: &mut String, rows: bool, px: f32, fixed: bool| -> String {
        let n = sizes.len();
        sizes
            .entry((rows, px.to_bits(), fixed))
            .or_insert_with(|| {
                let inch = px / PX;
                if rows {
                    _ = write!(auto, "<style:style style:name=\"ro{n}\" style:family=\"table-row\"><style:table-row-properties style:row-height=\"{inch}in\" style:use-optimal-row-height=\"{}\"/></style:style>", !fixed);
                    format!("ro{n}")
                } else {
                    _ = write!(auto, "<style:style style:name=\"co{n}\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{inch}in\"/></style:style>");
                    format!("co{n}")
                }
            })
            .clone()
    };
    let mut style = |auto: &mut String, id: u32| -> String {
        if let Some(n) = named.get(&id) {
            return n.clone();
        }
        let s = b.styles.get(id);
        let k = codes.len();
        let data = match s.format.as_ref().filter(|c| &***c != "General") {
            Some(c) => codes
                .entry(c.clone())
                .or_insert_with(|| {
                    let name = format!("N{}", 100 + k);
                    number_style(&name, c).map(|x| {
                        auto.push_str(&x);
                        name
                    })
                })
                .clone(),
            None => None,
        };
        let name = format!("ce{}", named.len());
        auto.push_str(&cell_style(b, &s, &name, data.as_deref()));
        named.insert(id, name.clone());
        name
    };
    for (i, s) in b.sheets.iter().enumerate() {
        _ = write!(auto, "<style:style style:name=\"ta{i}\" style:family=\"table\" style:master-page-name=\"Default\"><style:table-properties table:display=\"{}\" style:writing-mode=\"{}\"/></style:style>", !s.hidden, if s.rtl { "rl-tb" } else { "lr-tb" });
        _ = write!(
            body,
            "<table:table table:name=\"{}\" table:style-name=\"ta{i}\"{}>",
            esc(&s.name),
            s.page.area.map_or(String::new(), |g| format!(
                " table:print-ranges=\"{}\"",
                esc(&address(b, i, g).replace('$', ""))
            ))
        );
        let (er, ec) = s.extent();
        let end = ec
            .max(s.widths.entries().last().map_or(0, |x| x.0 + 1))
            .max(s.col_styles.keys().last().map_or(0, |c| c + 1))
            .max(s.merges.iter().map(|m| m.c2 + 1).max().unwrap_or(0))
            .max(1);
        for (_, n, (z, id)) in runs(end, |c| {
            (s.widths.full(c), s.col_styles.get(&c).copied().unwrap_or(0))
        }) {
            let w = size(&mut auto, false, z.size, true);
            let d = if id != 0 {
                format!(
                    " table:default-cell-style-name=\"{}\"",
                    style(&mut auto, id)
                )
            } else {
                String::new()
            };
            _ = write!(
                body,
                "<table:table-column table:style-name=\"{w}\"{d}{}{}/>",
                if n > 1 {
                    format!(" table:number-columns-repeated=\"{n}\"")
                } else {
                    String::new()
                },
                if z.hidden {
                    " table:visibility=\"collapse\""
                } else {
                    ""
                }
            );
        }
        let last = er
            .max(s.heights.entries().last().map_or(0, |x| x.0 + 1))
            .max(s.merges.iter().map(|m| m.r2 + 1).max().unwrap_or(0))
            .max(1);
        let mut gap = 0u32;
        let blank = |body: &mut String, n: u32| {
            if n > 0 {
                _ = write!(body, "<table:table-row table:number-rows-repeated=\"{n}\"><table:table-cell table:number-columns-repeated=\"{end}\"/></table:table-row>");
            }
        };
        for r in 0..last {
            let z = s.heights.full(r);
            let mut cells = s.cells_in(range(r, 0, r, MAX_COLS - 1));
            // Cells that only carry a note, a link or part of a merged block count too.
            cells.extend(
                s.notes
                    .range(cell(r, 0)..=cell(r, MAX_COLS))
                    .map(|x| (r, x.0.c)),
            );
            let merged: Vec<Range> = s
                .merges
                .iter()
                .filter(|m| m.r1 <= r && r <= m.r2)
                .copied()
                .collect();
            merged
                .iter()
                .for_each(|m| cells.extend((m.c1..=m.c2).map(|c| (r, c))));
            cells.sort_unstable();
            cells.dedup();
            let row_style = s.row_styles.get(&r).copied().unwrap_or(0);
            if cells.is_empty()
                && row_style == 0
                && z == (Size {
                    size: s.heights.default,
                    hidden: false,
                    filtered: false,
                    fixed: false,
                })
            {
                gap += 1;
                continue;
            }
            blank(&mut body, gap);
            gap = 0;
            let h = size(&mut auto, true, z.size, z.fixed);
            _ = write!(
                body,
                "<table:table-row table:style-name=\"{h}\"{}>",
                if z.hidden {
                    " table:visibility=\"collapse\""
                } else if z.filtered {
                    " table:visibility=\"filter\""
                } else {
                    ""
                }
            );
            let mut c = 0;
            let fill = |body: &mut String,
                        auto: &mut String,
                        style: &mut dyn FnMut(&mut String, u32) -> String,
                        n: u32| {
                if n > 0 {
                    let st = if row_style != 0 {
                        format!(" table:style-name=\"{}\"", style(auto, row_style))
                    } else {
                        String::new()
                    };
                    _ = write!(
                        body,
                        "<table:table-cell{st}{}/>",
                        if n > 1 {
                            format!(" table:number-columns-repeated=\"{n}\"")
                        } else {
                            String::new()
                        }
                    );
                }
            };
            for (_, at) in cells {
                fill(&mut body, &mut auto, &mut style, at - c);
                c = at + 1;
                one_cell(
                    b,
                    i,
                    r,
                    at,
                    merged.iter().find(|m| m.has(r, at)),
                    &mut body,
                    &mut |id| style(&mut auto, id),
                );
            }
            if row_style != 0 {
                fill(&mut body, &mut auto, &mut style, end.saturating_sub(c));
            } else if c == 0 {
                body.push_str("<table:table-cell/>");
            }
            body.push_str("</table:table-row>");
        }
        blank(&mut body, gap);
        body.push_str("</table:table>");
    }
    let names: String = b.names.values().filter_map(|n| {
        let (s, g) = *super::link::areas(b, 0, &n.text).first()?;
        let base = address(b, s, Range::from(g.start()));
        Some(format!("<table:named-range table:name=\"{}\" table:base-cell-address=\"{}\" table:cell-range-address=\"{}\"/>", esc(&n.name), esc(base.split(':').next().unwrap_or("")), esc(&address(b, s, g))))
    }).collect();
    if !names.is_empty() {
        _ = write!(
            body,
            "<table:named-expressions>{names}</table:named-expressions>"
        );
    }
    let filters: String = b.sheets.iter().enumerate().filter_map(|(i, s)| Some(format!("<table:database-range table:name=\"__Anonymous_Sheet_DB__{i}\" table:target-range-address=\"{}\" table:display-filter-buttons=\"true\"/>", esc(&address(b, i, s.filter.as_ref()?.range).replace('$', ""))))).collect();
    if !filters.is_empty() {
        _ = write!(
            body,
            "<table:database-ranges>{filters}</table:database-ranges>"
        );
    }
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
    let mut pack = Package::default();
    // The type comes first and is stored as is, so that programs can recognise the file.
    pack.set(
        "mimetype",
        b"application/vnd.oasis.opendocument.spreadsheet".to_vec(),
    );
    pack.set("content.xml", format!("{HEAD}<office:document-content {NS}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:spreadsheet>{body}</office:spreadsheet></office:body></office:document-content>"));
    let font = esc(b.font.as_deref().unwrap_or("Calibri"));
    pack.set("styles.xml", format!("{HEAD}<office:document-styles {NS}><office:styles><style:default-style style:family=\"table-cell\"><style:text-properties fo:font-family=\"{font}\" fo:font-size=\"{}pt\"/></style:default-style><style:style style:name=\"Default\" style:family=\"table-cell\"/></office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"8.27in\" fo:page-height=\"11.69in\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Default\" style:page-layout-name=\"pm1\"/></office:master-styles></office:document-styles>", b.size as f32 / 2.));
    let p = &b.props;
    let tag = |k: &str, v: &str| {
        if v.is_empty() {
            String::new()
        } else {
            format!("<{k}>{}</{k}>", esc(v))
        }
    };
    pack.set("meta.xml", format!("{HEAD}<office:document-meta {NS}><office:meta><meta:generator>Warraq Daftar</meta:generator>{}{}{}{}</office:meta></office:document-meta>", tag("dc:title", &p.title), tag("dc:subject", &p.subject), tag("dc:description", &p.description), tag("meta:initial-creator", &p.author)));
    let views: String = b
        .sheets
        .iter()
        .map(|s| {
            let item = |k: &str, t: &str, v: String| format!("<config:config-item config:name=\"{k}\" config:type=\"{t}\">{v}</config:config-item>");
            let split = |n: u32| if n > 0 { "2" } else { "0" }.to_string();
            format!(
                "<config:config-item-map-entry config:name=\"{}\">{}{}{}{}{}{}{}{}{}</config:config-item-map-entry>",
                esc(&s.name),
                item("HorizontalSplitMode", "short", split(s.freeze.c)),
                item("VerticalSplitMode", "short", split(s.freeze.r)),
                item("HorizontalSplitPosition", "int", s.freeze.c.to_string()),
                item("VerticalSplitPosition", "int", s.freeze.r.to_string()),
                item("PositionRight", "int", s.freeze.c.to_string()),
                item("PositionBottom", "int", s.freeze.r.to_string()),
                item("ZoomType", "short", "0".into()),
                item("ZoomValue", "int", format!("{:.0}", s.zoom * 100.)),
                item("ShowGrid", "boolean", s.grid.to_string())
            )
        })
        .collect();
    pack.set("settings.xml", format!("{HEAD}<office:document-settings {NS}><office:settings><config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item-map-named config:name=\"Tables\">{views}</config:config-item-map-named><config:config-item config:name=\"ActiveTable\" config:type=\"string\">{}</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>", esc(&b.sheets[b.active].name)));
    let files: String = ["content.xml", "styles.xml", "meta.xml", "settings.xml"].iter().map(|f| format!("<manifest:file-entry manifest:full-path=\"{f}\" manifest:media-type=\"text/xml\"/>")).collect();
    pack.set("META-INF/manifest.xml", format!("{HEAD}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/>{files}</manifest:manifest>"));
    debug_assert!(NS.contains(OFFICE));
    pack.write()
}
fn one_cell(
    b: &Book,
    i: usize,
    r: u32,
    c: u32,
    m: Option<&Range>,
    o: &mut String,
    style: &mut dyn FnMut(u32) -> String,
) {
    let s = &b.sheets[i];
    let covered = m.is_some_and(|m| m.start() != cell(r, c));
    let tag = if covered {
        "table:covered-table-cell"
    } else {
        "table:table-cell"
    };
    _ = write!(o, "<{tag}");
    let id = s.style(r, c);
    if id != 0 {
        _ = write!(o, " table:style-name=\"{}\"", style(id));
    }
    if let Some(m) = m.filter(|_| !covered) {
        _ = write!(
            o,
            " table:number-columns-spanned=\"{}\" table:number-rows-spanned=\"{}\"",
            m.cols(),
            m.rows()
        );
    }
    if let Some(f) = s.formula(r, c).and_then(|f| export(&f.text)) {
        if let Some((h, w, _)) = s.spills.anchors.get(&cell(r, c)) {
            _ = write!(o, " table:number-matrix-columns-spanned=\"{w}\" table:number-matrix-rows-spanned=\"{h}\"");
        }
        _ = write!(o, " table:formula=\"{}\"", esc(&f));
    }
    let v = s.value(r, c);
    let code = b.style_at(s, r, c);
    let shown = b.text(s, r, c);
    match &v {
        Value::Empty => {}
        Value::Num(n) if numfmt::is_date(code.code()) && *n >= 61. => {
            let t = show(
                &v,
                if n.fract() == 0. {
                    "yyyy-mm-dd"
                } else {
                    "yyyy-mm-dd hh:mm:ss"
                },
                &Default::default(),
            )
            .text
            .replace(' ', "T");
            _ = write!(o, " office:value-type=\"date\" office:date-value=\"{t}\"");
        }
        Value::Num(n) if numfmt::is_date(code.code()) && *n >= 0. => {
            let t = (n * 86400.).round() as u64;
            _ = write!(
                o,
                " office:value-type=\"time\" office:time-value=\"PT{:02}H{:02}M{:02}S\"",
                t / 3600,
                t / 60 % 60,
                t % 60
            );
        }
        Value::Num(n) => {
            _ = write!(
                o,
                " office:value-type=\"{}\" office:value=\"{n}\"",
                if code.code().contains('%') {
                    "percentage"
                } else {
                    "float"
                }
            )
        }
        Value::Bool(x) => {
            _ = write!(
                o,
                " office:value-type=\"boolean\" office:boolean-value=\"{x}\""
            )
        }
        Value::Text(_) | Value::Err(_) => o.push_str(" office:value-type=\"string\""),
    }
    o.push('>');
    if let Some(n) = s.notes.get(&cell(r, c)) {
        _ = write!(
            o,
            "<office:annotation><dc:creator>{}</dc:creator>{}</office:annotation>",
            esc(&n.author),
            paragraphs(&n.text)
        );
    }
    if !v.is_empty() {
        let text = if let Value::Text(t) = &v {
            t.to_string()
        } else {
            shown
        };
        match s.links.get(&cell(r, c)) {
            Some(l) => {
                let url = match l.url.strip_prefix('#') {
                    Some(t) => format!("#{}", t.replace('!', ".")),
                    None => l.url.to_string(),
                };
                _ = write!(
                    o,
                    "<text:p><text:a xlink:type=\"simple\" xlink:href=\"{}\">{}</text:a></text:p>",
                    esc(&url),
                    esc(&text)
                );
            }
            None => o.push_str(&paragraphs(&text)),
        }
    }
    _ = write!(o, "</{tag}>");
}
/// Repeated spaces need their own element, or readers join them.
fn paragraphs(t: &str) -> String {
    let mut o = String::new();
    for l in t.split('\n') {
        o.push_str("<text:p>");
        let mut run = 0;
        let mut plain = String::new();
        for (k, c) in l.char_indices() {
            if c == ' ' && (run > 0 || k == 0 || k + 1 == l.len()) {
                run += 1;
                escape(&plain, &mut o, false);
                plain.clear();
                o.push_str("<text:s/>");
                continue;
            }
            run = (c == ' ') as u32;
            if c == '\t' {
                escape(&plain, &mut o, false);
                plain.clear();
                o.push_str("<text:tab/>");
            } else {
                plain.push(c);
            }
        }
        escape(&plain, &mut o, false);
        o.push_str("</text:p>");
    }
    o
}
/// What this format does not keep.
pub fn losses(b: &Book) -> Vec<[&'static str; 2]> {
    let any = |f: &dyn Fn(&Sheet) -> bool| b.sheets.iter().any(|s| f(s));
    let all: [(bool, [&'static str; 2]); 7] = [
        (
            any(&|s| !s.objects.is_empty()),
            ["Charts and pictures", "الرسوم والصور"],
        ),
        (
            any(&|s| !s.rules.is_empty()),
            ["Conditional formatting", "التنسيق الشرطي"],
        ),
        (
            any(&|s| !s.checks.is_empty()),
            ["Data validation", "التحقق من صحة البيانات"],
        ),
        (
            any(&|s| !s.sparks.is_empty()),
            ["Sparklines", "المخططات المصغّرة"],
        ),
        (
            any(&|s| s.filter.as_ref().is_some_and(|f| !f.cols.is_empty())),
            ["Filter conditions", "شروط التصفية"],
        ),
        (!b.tables.is_empty(), ["Table styles", "أنماط الجداول"]),
        (
            any(&|s| *s.page != Page::default()),
            ["Page setup", "إعداد الصفحة"],
        ),
    ];
    all.into_iter().filter(|x| x.0).map(|x| x.1).collect()
}
