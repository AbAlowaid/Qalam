//! Reads .xlsx and .xlsm workbooks.
use super::book::*;
use super::sheet::*;
use super::style::*;
use super::value::*;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use warraq_chart::numfmt;
use warraq_ooxml::{entity, utf8, Node, Package, Rel};
use warraq_ui::theme::rgb;

const INDEXED: [u32; 64] = [
    0, 0xFFFFFF, 0xFF0000, 0xFF00, 0xFF, 0xFFFF00, 0xFF00FF, 0xFFFF, 0, 0xFFFFFF, 0xFF0000, 0xFF00,
    0xFF, 0xFFFF00, 0xFF00FF, 0xFFFF, 0x800000, 0x8000, 0x80, 0x808000, 0x800080, 0x8080, 0xC0C0C0,
    0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x66CC, 0xCCCCFF, 0x80,
    0xFF00FF, 0xFFFF00, 0xFFFF, 0x800080, 0x800000, 0x8080, 0xFF, 0xCCFF, 0xCCFFFF, 0xCCFFCC,
    0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00,
    0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x3366, 0x339966, 0x3300, 0x333300, 0x993300, 0x993366,
    0x333399, 0x333333,
];
pub const FORMATS: [(u32, &str); 27] = [
    (1, "0"),
    (2, "0.00"),
    (3, "#,##0"),
    (4, "#,##0.00"),
    (9, "0%"),
    (10, "0.00%"),
    (11, "0.00E+00"),
    (12, "# ?/?"),
    (13, "# ??/??"),
    (14, "m/d/yyyy"),
    (15, "d-mmm-yy"),
    (16, "d-mmm"),
    (17, "mmm-yy"),
    (18, "h:mm AM/PM"),
    (19, "h:mm:ss AM/PM"),
    (20, "h:mm"),
    (21, "h:mm:ss"),
    (22, "m/d/yyyy h:mm"),
    (37, "#,##0 ;(#,##0)"),
    (38, "#,##0 ;[Red](#,##0)"),
    (39, "#,##0.00;(#,##0.00)"),
    (40, "#,##0.00;[Red](#,##0.00)"),
    (45, "mm:ss"),
    (46, "[h]:mm:ss"),
    (47, "mmss.0"),
    (48, "##0.0E+0"),
    (49, "@"),
];

pub mod lost {
    pub const PROTECTION: [&str; 2] = ["Sheet protection", "حماية الورقة"];
    pub const PIVOTS: [&str; 2] = [
        "Pivot tables made in other programs are kept as plain values",
        "الجداول المحورية من برامج أخرى تبقى قيماً عادية",
    ];
    pub const MACROS: [&str; 2] = ["Macros", "وحدات الماكرو"];
    pub const THREADS: [&str; 2] = [
        "Threaded comments become notes",
        "التعليقات المتسلسلة تصبح ملاحظات",
    ];
    pub const EXTERNAL: [&str; 2] = ["Links to other workbooks", "الروابط إلى مصنفات أخرى"];
    pub const SLICERS: [&str; 2] = ["Slicers and timelines", "مقسمات العرض والمخططات الزمنية"];
    pub const RICH: [&str; 2] = [
        "Mixed formatting inside one cell",
        "التنسيق المختلط داخل الخلية الواحدة",
    ];
    pub const SHAPES: [&str; 2] = ["Shapes and text boxes", "الأشكال ومربعات النص"];
    pub const CHARTSHEET: [&str; 2] = ["Chart sheets", "أوراق المخططات"];
    pub const TABLES: [&str; 2] = [
        "What-if data tables are kept as values",
        "جداول بيانات «ماذا لو» تبقى قيماً",
    ];
    pub const DIAGONAL: [&str; 2] = [
        "Diagonal borders, patterns and gradient fills",
        "الحدود القطرية والنقوش وتعبئات التدرج",
    ];
}

struct Colors {
    theme: [u32; 12],
    indexed: Vec<u32>,
}
impl Colors {
    fn get(&self, n: &Node) -> Option<u32> {
        let base = if let Some(s) = n.attr("rgb") {
            let s = s.get(s.len().checked_sub(6)?..)?;
            u32::from_str_radix(s, 16).ok()?
        } else if let Some(t) = n.num("theme") {
            *self.theme.get(t as usize)?
        } else {
            *self.indexed.get(n.num("indexed")? as usize)?
        };
        Some(match n.num("tint") {
            Some(t) if t != 0. => tint(base, t as f32),
            _ => base,
        })
    }
    /// The first text colour of the theme means "automatic", which follows the page.
    fn text(&self, n: &Node) -> Option<u32> {
        if n.attr("theme") == Some("1") && n.num("tint").unwrap_or(0.) == 0. {
            return None;
        }
        self.get(n)
    }
}
fn tint(c: u32, t: f32) -> u32 {
    let ch = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32 / 255.);
    let (max, min) = (
        ch.iter().copied().fold(0., f32::max),
        ch.iter().copied().fold(1., f32::min),
    );
    let l = (max + min) / 2.;
    let n = if t < 0. {
        l * (1. + t)
    } else {
        l * (1. - t) + t
    };
    let d = max - min;
    let s = if d == 0. {
        0.
    } else {
        d / (1. - (2. * l - 1.).abs()).max(1e-6)
    };
    let h = if d == 0. {
        0.
    } else if max == ch[0] {
        ((ch[1] - ch[2]) / d).rem_euclid(6.)
    } else if max == ch[1] {
        (ch[2] - ch[0]) / d + 2.
    } else {
        (ch[0] - ch[1]) / d + 4.
    };
    let x = (1. - (2. * n - 1.).abs()) * s;
    let m = n - x / 2.;
    let y = x * (1. - (h % 2. - 1.).abs());
    let v = match h as u32 {
        0 => [x, y, 0.],
        1 => [y, x, 0.],
        2 => [0., x, y],
        3 => [0., y, x],
        4 => [y, 0., x],
        _ => [x, 0., y],
    };
    v.iter().fold(0, |a, k| {
        a << 8 | ((k + m).clamp(0., 1.) * 255.).round() as u32
    })
}
fn yes(n: &Node, k: &str) -> bool {
    matches!(n.attr(k), Some("1" | "true"))
}
fn on(n: &Node, k: &str) -> bool {
    !matches!(n.attr(k), Some("0" | "false") | None)
}
fn off(n: &Node, k: &str) -> bool {
    matches!(n.attr(k), Some("0" | "false"))
}
fn ranges(s: &str) -> Vec<Range> {
    s.split_whitespace().filter_map(parse_range).collect()
}
fn own_code(c: &str) -> String {
    super::xlsx_write::LOCALES
        .iter()
        .fold(c.to_string(), |s, (a, b)| s.replace(b, a))
}
/// Links that may be opened. Others, such as scripts and local programs, are dropped.
pub fn safe_url(s: &str) -> Option<&str> {
    let s = s.trim();
    let l = s.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "tel:", "#"]
        .iter()
        .any(|p| l.starts_with(p))
        .then_some(s)
}
/// Turns a stored formula into the form people type.
pub fn import_formula(f: &str) -> String {
    if !f.contains("_xl") {
        return f.into();
    }
    let mut s = f
        .replace("_xlfn._xlws.", "")
        .replace("_xlfn.", "")
        .replace("_xlws.", "")
        .replace("_xlpm.", "")
        .replace("_xlws.", "");
    for (name, before, after) in [("ANCHORARRAY(", "", "#"), ("SINGLE(", "@", "")] {
        while let Some(i) = s.find(name) {
            let Some(n) = s[i..].find(')') else { break };
            let inner = s[i + name.len()..i + n].to_string();
            if inner.contains('(') {
                break;
            }
            s.replace_range(i..=i + n, &format!("{before}{inner}{after}"));
        }
    }
    s
}

struct Load<'a> {
    pack: &'a Package,
    colors: Colors,
    strings: Vec<Arc<str>>,
    /// Workbook style number of each format in the file, and whether it shows dates.
    formats: Vec<(u32, bool)>,
    dxfs: Vec<Overlay>,
    lost: Vec<[&'static str; 2]>,
    old_dates: bool,
    /// Formulas the file has no result for.
    missing: Vec<(u32, Cell)>,
}
impl Load<'_> {
    fn lose(&mut self, what: [&'static str; 2]) {
        if !self.lost.contains(&what) {
            self.lost.push(what);
        }
    }
}

/// Reads a workbook. Also returns the formulas that still need calculating.
pub fn read(bytes: &[u8]) -> Result<(Book, Vec<(u32, Cell)>), String> {
    let pack = Package::read(bytes)?;
    let main = pack
        .main_part()
        .or_else(|| {
            pack.get("xl/workbook.xml")
                .map(|_| "xl/workbook.xml".into())
        })
        .ok_or("no workbook in this file")?;
    let wb = pack
        .xml(&main)
        .filter(|n| n.is("workbook"))
        .ok_or("this file is not a readable workbook")?;
    let rels = pack.rels(&main);
    let part = |kind: &str| {
        rels.iter()
            .find(|r| r.kind == kind)
            .map(|r| r.target.as_str())
    };
    let mut b = Book::empty();
    let mut theme = THEME;
    if let Some(p) = part("theme").and_then(|p| pack.get(p)) {
        b.theme_part = Some(p.into());
        if let Some(s) = warraq_ooxml::parse(p)
            .ok()
            .and_then(|x| x.path(&["themeElements", "clrScheme"]).cloned())
        {
            for (i, k) in [
                "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
                "accent6", "hlink", "folHlink",
            ]
            .into_iter()
            .enumerate()
            {
                let c = s
                    .child(k)
                    .and_then(|n| n.elements().next())
                    .and_then(|n| n.attr("lastClr").or(n.attr("val")))
                    .and_then(|v| u32::from_str_radix(v, 16).ok());
                theme[i] = c.unwrap_or(theme[i]) & 0xFFFFFF;
            }
        }
    }
    b.theme = Arc::new(theme);
    let mut l = Load {
        pack: &pack,
        colors: Colors {
            theme,
            indexed: INDEXED.to_vec(),
        },
        strings: vec![],
        formats: vec![(0, false)],
        dxfs: vec![],
        lost: vec![],
        old_dates: wb.child("workbookPr").is_some_and(|p| yes(p, "date1904")),
        missing: vec![],
    };
    if let Some(x) = part("styles").and_then(|p| pack.xml(p)) {
        styles(&mut l, &mut b, &x);
    }
    if let Some(p) = part("sharedStrings").and_then(|p| pack.get(p)) {
        let rich = shared_strings(p, &mut l.strings)?;
        if rich {
            l.lose(lost::RICH);
        }
    }
    for (k, what) in [
        ("vbaProject", lost::MACROS),
        ("externalLink", lost::EXTERNAL),
        ("slicerCache", lost::SLICERS),
        ("timelineCache", lost::SLICERS),
    ] {
        if rels.iter().any(|r| r.kind == k) {
            l.lose(what);
        }
    }
    let list: Vec<(&Node, Option<&Rel>)> = wb
        .child("sheets")
        .into_iter()
        .flat_map(|s| s.elements())
        .map(|s| {
            (
                s,
                rels.iter()
                    .find(|r| Some(r.id.as_str()) == s.attr("r:id").or(s.attr("id"))),
            )
        })
        .collect();
    // Later parts name sheets by their place in the file, including skipped ones.
    let mut ids = vec![];
    for (n, r) in &list {
        if r.is_some_and(|r| r.kind != "worksheet") {
            l.lose(lost::CHARTSHEET);
            ids.push(None);
            continue;
        }
        let name = n.attr("name").unwrap_or("Sheet");
        let name = if b.find(name).is_some() {
            b.free_name("Sheet")
        } else {
            name.to_string()
        };
        let i = b.push_sheet(&name);
        b.sheet_mut(i).hidden = n.attr("state").is_some_and(|s| s != "visible");
        ids.push(Some(i));
    }
    if b.sheets.is_empty() {
        return Err("this workbook has no sheets".into());
    }
    let mut late = vec![];
    for (k, (_, r)) in list.iter().enumerate() {
        if let (Some(i), Some(r)) = (ids[k], r) {
            if let Some(x) = pack.get(&r.target) {
                late.push((i, r.target.clone(), sheet(&mut l, &mut b, i, &r.target, x)?));
            }
        }
    }
    for n in wb
        .child("definedNames")
        .into_iter()
        .flat_map(|n| n.elements())
    {
        let (Some(name), text) = (n.attr("name"), import_formula(&n.text())) else {
            continue;
        };
        let scope = n
            .num("localSheetId")
            .and_then(|k| ids.get(k as usize).copied().flatten());
        match (name, scope) {
            ("_xlnm.Print_Area", Some(i)) => {
                let g = text
                    .split(',')
                    .next()
                    .and_then(|t| parse_range(t.rsplit('!').next()?));
                Arc::make_mut(&mut b.sheet_mut(i).page).area = g;
            }
            ("_xlnm.Print_Titles", Some(i)) => {
                let p = Arc::make_mut(&mut b.sheet_mut(i).page);
                for g in text
                    .split(',')
                    .filter_map(|t| parse_range(t.rsplit('!').next()?))
                {
                    if g.whole_cols() {
                        p.title_cols = Some((g.c1, g.c2));
                    } else if g.whole_rows() {
                        p.title_rows = Some((g.r1, g.r2));
                    }
                }
            }
            (n, _) if n.starts_with("_xl") => {}
            _ => {
                let scope = scope.map(|i| b.sheets[i].id);
                Arc::make_mut(&mut b.names).insert(
                    (scope, name.to_uppercase()),
                    Name {
                        name: name.into(),
                        scope,
                        text: text.trim_start_matches('=').into(),
                    },
                );
            }
        }
    }
    for (i, path, x) in late {
        extras(&mut l, &mut b, i, &path, &x);
    }
    if let Some(v) = wb
        .path(&["bookViews", "workbookView"])
        .and_then(|v| v.num("activeTab"))
    {
        b.active = ids.get(v as usize).copied().flatten().unwrap_or(0);
    }
    if b.sheets[b.active].hidden {
        b.active = b.sheets.iter().position(|s| !s.hidden).unwrap_or(0);
    }
    if b.sheets[b.active].hidden {
        let i = b.active;
        b.sheet_mut(i).hidden = false;
    }
    b.props = Arc::new(props(&pack));
    b.lost = Arc::new(l.lost);
    Ok((b, l.missing))
}

fn props(p: &Package) -> Props {
    let mut o = Props::default();
    let core = p
        .rels("")
        .into_iter()
        .find(|r| r.kind == "core-properties")
        .and_then(|r| p.xml(&r.target))
        .or_else(|| p.xml("docProps/core.xml"));
    if let Some(x) = core {
        let t = |k: &str| {
            x.child(k)
                .map(|n| n.text().trim().to_string())
                .unwrap_or_default()
        };
        o = Props {
            title: t("title"),
            author: t("creator"),
            subject: t("subject"),
            description: t("description"),
            modified_by: t("lastModifiedBy"),
            created: t("created"),
            modified: t("modified"),
            ..o
        };
    }
    if let Some(x) = p.xml("docProps/app.xml") {
        let t = |k: &str| {
            x.child(k)
                .map(|n| n.text().trim().to_string())
                .unwrap_or_default()
        };
        o.application = t("Application");
        o.company = t("Company");
    }
    o
}

fn shared_strings(bytes: &[u8], out: &mut Vec<Arc<str>>) -> Result<bool, String> {
    let s = utf8(bytes)?;
    let mut r = Reader::from_str(&s);
    let (mut cur, mut take, mut phonetic, mut runs, mut rich) =
        (String::new(), false, false, 0, false);
    loop {
        match r.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => match e.local_name().as_ref() {
                b"si" => {
                    cur.clear();
                    runs = 0;
                }
                b"t" => take = !phonetic,
                b"rPh" => phonetic = true,
                b"r" => runs += 1,
                _ => {}
            },
            Event::Empty(e) if e.local_name().as_ref() == b"si" => out.push("".into()),
            Event::End(e) => match e.local_name().as_ref() {
                b"si" => {
                    rich |= runs > 1;
                    out.push(unescape_x(&cur).into());
                }
                b"t" => take = false,
                b"rPh" => phonetic = false,
                _ => {}
            },
            Event::Text(t) if take => cur.push_str(&t.decode().map_err(|e| e.to_string())?),
            Event::CData(t) if take => cur.push_str(&t.decode().map_err(|e| e.to_string())?),
            Event::GeneralRef(e) if take => cur.push_str(&entity(&e)),
            Event::Eof => return Ok(rich),
            _ => {}
        }
    }
}
/// Control characters are stored as `_x000D_`.
fn unescape_x(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains("_x") {
        return s.into();
    }
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("_x") {
        out.push_str(&rest[..i]);
        let code = rest
            .get(i + 2..i + 6)
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .filter(|_| rest.as_bytes().get(i + 6) == Some(&b'_'));
        match code.and_then(char::from_u32) {
            Some(c) => {
                if c != '\r' {
                    out.push(c);
                }
                rest = &rest[i + 7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    out.into()
}

fn border(l: &Load, n: &Node) -> [Option<Border>; 4] {
    let side = |a: &str, b: &str| {
        let s = n.child(a).or_else(|| n.child(b))?;
        let line = Line::parse(s.attr("style")?)?;
        Some(Border {
            line,
            color: s.child("color").and_then(|c| l.colors.text(c)),
        })
    };
    [
        side("left", "start"),
        side("right", "end"),
        side("top", "top"),
        side("bottom", "bottom"),
    ]
}
fn styles(l: &mut Load, b: &mut Book, x: &Node) {
    if let Some(v) = x.path(&["colors", "indexedColors"]) {
        for (i, c) in v.elements().enumerate().take(64) {
            if let Some(n) = c
                .attr("rgb")
                .and_then(|s| u32::from_str_radix(s.get(s.len().saturating_sub(6)..)?, 16).ok())
            {
                l.colors.indexed[i] = n;
            }
        }
    }
    let list = |k: &str| {
        x.child(k)
            .into_iter()
            .flat_map(|n| n.elements())
            .collect::<Vec<_>>()
    };
    let codes: HashMap<u32, String> = list("numFmts")
        .into_iter()
        .filter_map(|n| Some((n.num("numFmtId")? as u32, own_code(n.attr("formatCode")?))))
        .collect();
    let code = |id: u32| {
        codes
            .get(&id)
            .cloned()
            .or_else(|| FORMATS.iter().find(|f| f.0 == id).map(|f| f.1.into()))
    };
    let font = |l: &Load, n: &Node, s: &mut Style| {
        s.font = n
            .val("name")
            .or(n.val("rFont"))
            .map(|f| f.chars().take(64).collect::<String>().into());
        s.size = n
            .child("sz")
            .and_then(|z| z.num("val"))
            .map_or(0, |v| (v * 2.).round().clamp(2., 818.) as u16);
        s.bold = n.flag("b").unwrap_or(false);
        s.italic = n.flag("i").unwrap_or(false);
        s.strike = n.flag("strike").unwrap_or(false);
        s.underline = n.child("u").map_or(0, |u| match u.attr("val") {
            Some("none") => 0,
            Some(v) if v.starts_with("double") => 2,
            _ => 1,
        });
        s.color = n.child("color").and_then(|c| l.colors.text(c));
    };
    let fonts: Vec<Style> = list("fonts")
        .into_iter()
        .map(|n| {
            let mut s = Style::default();
            font(l, n, &mut s);
            s
        })
        .collect();
    let mut odd = false;
    let mut fill = |l: &Load, n: &Node| {
        if let Some(g) = n.child("gradientFill") {
            odd = true;
            return g.elements().find_map(|s| l.colors.get(s.child("color")?));
        }
        let p = n.child("patternFill")?;
        match p.attr("patternType") {
            None | Some("none") => None,
            Some("solid") => p.child("fgColor").and_then(|c| l.colors.get(c)),
            Some(k) => {
                odd |= k != "gray125";
                p.child("bgColor")
                    .and_then(|c| l.colors.get(c))
                    .filter(|_| k != "gray125")
            }
        }
    };
    let fills: Vec<Option<u32>> = list("fills").into_iter().map(|n| fill(l, n)).collect();
    odd |= list("borders").iter().any(|n| {
        n.child("diagonal")
            .is_some_and(|d| d.attr("style").is_some())
    });
    if odd {
        l.lose(lost::DIAGONAL);
    }
    let borders: Vec<_> = list("borders").into_iter().map(|n| border(l, n)).collect();
    // The first font is the workbook's own, which unstyled cells use.
    if let Some(f) = fonts.first() {
        b.font = f.font.clone();
        b.size = if f.size == 0 { 22 } else { f.size };
    }
    let mut out = vec![];
    for n in list("cellXfs") {
        let at = |k: &str| n.num(k).unwrap_or(0.) as usize;
        let mut s = fonts.get(at("fontId")).cloned().unwrap_or_default();
        if s.font == b.font {
            s.font = None;
        }
        if s.size == b.size {
            s.size = 0;
        }
        s.fill = fills.get(at("fillId")).copied().flatten();
        s.borders = borders.get(at("borderId")).copied().unwrap_or_default();
        if let Some(c) = code(at("numFmtId") as u32) {
            s.set_format(&c);
        }
        if let Some(a) = n.child("alignment") {
            s.halign = match a.attr("horizontal") {
                Some("left") => HAlign::Left,
                Some("center" | "centerContinuous") => HAlign::Center,
                Some("right") => HAlign::Right,
                Some("justify" | "distributed" | "fill") => HAlign::Justify,
                _ => HAlign::Auto,
            };
            s.valign = match a.attr("vertical") {
                Some("top") => VAlign::Top,
                Some("center" | "justify" | "distributed") => VAlign::Middle,
                _ => VAlign::Bottom,
            };
            s.wrap = yes(a, "wrapText");
            s.shrink = yes(a, "shrinkToFit");
            s.indent = a.num("indent").unwrap_or(0.).clamp(0., 250.) as u8;
            s.rotation = match a.num("textRotation").unwrap_or(0.) as i16 {
                r @ 91..=180 => 90 - r,
                r => r,
            };
            s.rtl = match a.attr("readingOrder") {
                Some("1") => Some(false),
                Some("2") => Some(true),
                _ => None,
            };
        }
        let date = numfmt::is_date(s.code());
        out.push((b.styles.intern(s), date));
    }
    if !out.is_empty() {
        l.formats = out;
    }
    for n in list("dxfs") {
        let mut o = Overlay::default();
        if let Some(f) = n.child("font") {
            (o.bold, o.italic, o.strike) = (f.flag("b"), f.flag("i"), f.flag("strike"));
            o.underline = f
                .child("u")
                .map(|u| if u.attr("val") == Some("none") { 0 } else { 1 });
            o.color = f.child("color").and_then(|c| l.colors.get(c));
        }
        if let Some(p) = n.path(&["fill", "patternFill"]) {
            // Solid fills in this list keep their colour in the background slot.
            o.fill = p
                .child("bgColor")
                .or(p.child("fgColor"))
                .and_then(|c| l.colors.get(c));
        }
        if let Some(x) = n.child("border") {
            o.borders = border(l, x);
        }
        o.format = n
            .child("numFmt")
            .and_then(|f| f.attr("formatCode"))
            .map(|c| own_code(c).into());
        l.dxfs.push(o);
    }
}

fn attr<'a>(e: &'a quick_xml::events::BytesStart, k: &[u8]) -> Option<std::borrow::Cow<'a, str>> {
    let a = e
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.as_ref() == k)?;
    a.unescape_value().ok()
}
/// Splits a sheet into its cells and everything around them.
fn cut(s: &str) -> Option<(&str, String)> {
    let i = s.find("sheetData")?;
    let a = s[..i].rfind('<')?;
    let open = i + s[i..].find('>')?;
    if s.as_bytes()[open - 1] == b'/' {
        return Some(("", format!("{}{}", &s[..a], &s[open + 1..])));
    }
    let j = s.rfind("sheetData")?;
    let b = s[..j].rfind("</")?;
    let end = j + s[j..].find('>')? + 1;
    (b > open).then(|| (&s[open + 1..b], format!("{}{}", &s[..a], &s[end..])))
}
fn sheet(l: &mut Load, b: &mut Book, i: usize, path: &str, bytes: &[u8]) -> Result<Node, String> {
    let bad = || format!("{path} is damaged");
    let text = utf8(bytes)?;
    let (data, rest) = cut(&text).ok_or_else(bad)?;
    let x = warraq_ooxml::parse(rest.as_bytes()).map_err(|_| bad())?;
    let default_style = l.formats[0].0;
    let formats = l.formats.clone();
    let style = |k: f64| formats.get(k as usize).map_or(default_style, |f| f.0);
    let s = b.sheet_mut(i);
    if let Some(p) = x.child("sheetPr") {
        s.tab = p.child("tabColor").and_then(|c| l.colors.get(c));
    }
    if let Some(v) = x.path(&["sheetViews", "sheetView"]) {
        s.rtl = yes(v, "rightToLeft");
        s.grid = !off(v, "showGridLines");
        s.headings = !off(v, "showRowColHeaders");
        s.zoom = v
            .num("zoomScale")
            .map_or(1., |z| (z as f32 / 100.).clamp(0.25, 4.));
        if let Some(p) = v
            .child("pane")
            .filter(|p| p.attr("state").is_some_and(|s| s.starts_with("frozen")))
        {
            let n = |k: &str, m: u32| (p.num(k).unwrap_or(0.).max(0.) as u32).min(m);
            s.freeze = cell(n("ySplit", 1000), n("xSplit", 200));
        }
    }
    let width = |w: f64| (w * 7. + 5.).round().clamp(0., 2000.) as f32;
    let (mut dw, mut dh) = (69f32, 20f32);
    if let Some(f) = x.child("sheetFormatPr") {
        dw = f
            .num("defaultColWidth")
            .map(width)
            .or(f.num("baseColWidth").map(|w| width(w) + 0.))
            .unwrap_or(dw);
        dh = f
            .num("defaultRowHeight")
            .map_or(dh, |h| (h * 4. / 3.).round().clamp(1., 1000.) as f32);
    }
    let mut widths = vec![];
    let mut col_styles = BTreeMap::new();
    let mut groups = BTreeMap::new();
    for c in x.child("cols").into_iter().flat_map(|c| c.elements()) {
        let (Some(a), Some(z)) = (c.num("min"), c.num("max")) else {
            continue;
        };
        let (a, z) = (a.max(1.) as u32 - 1, (z as u32).clamp(1, MAX_COLS) - 1);
        let size = c.num("width").map_or(dw, width);
        let hidden = yes(c, "hidden");
        // One entry for all columns is the usual way to say "every column".
        if a == 0 && z >= MAX_COLS - 1 && !hidden {
            dw = size;
        }
        let id = c.num("style").map_or(0, style);
        for k in a..=z {
            if size != dw || hidden {
                widths.push((
                    k,
                    Size {
                        size: if size == 0. { dw } else { size },
                        hidden: hidden || size == 0.,
                        filtered: false,
                        fixed: true,
                    },
                ));
            }
            if id != 0 {
                col_styles.insert(k, id);
            }
            if let Some(o) = c.num("outlineLevel").filter(|o| *o > 0.) {
                groups.insert(k, o.min(7.) as u8);
            }
        }
    }
    s.widths = Arc::new(Sizes::from_entries(dw, MAX_COLS, widths));
    s.col_styles = Arc::new(col_styles);
    s.col_groups = Arc::new(groups);
    cells(l, b, i, data, dh).map_err(|_| bad())?;
    Ok(x)
}
fn cells(l: &mut Load, b: &mut Book, i: usize, data: &str, dh: f32) -> Result<(), String> {
    let err = |e: quick_xml::Error| e.to_string();
    let mut heights = vec![];
    let mut row_styles = BTreeMap::new();
    let mut groups = BTreeMap::new();
    let mut spills = BTreeMap::new();
    let mut shared: HashMap<String, (Cell, Arc<Formula>)> = HashMap::new();
    let s = b.sheet_mut(i);
    let id = s.id;
    let default_style = l.formats[0].0;
    let mut r = Reader::from_str(data);
    let (mut next, mut at) = (0u32, cell(0, 0));
    let (mut kind, mut value, mut formula, mut style, mut date) = (
        Kind::Num,
        String::new(),
        String::new(),
        default_style,
        false,
    );
    let (mut f_kind, mut f_ref, mut f_si, mut has_f, mut has_v) =
        (0u8, None, String::new(), false, false);
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        Num,
        Shared,
        Text,
        Bool,
        Err,
        Date,
    }
    #[derive(PartialEq)]
    enum In {
        None,
        Value,
        Formula,
    }
    let (mut inside, mut phonetic) = (In::None, false);
    let mut finish = |l: &mut Load,
                      s: &mut Sheet,
                      at: Cell,
                      kind: Kind,
                      value: &str,
                      formula: &str,
                      style: u32,
                      date: bool,
                      f: (u8, Option<Range>, &str, bool, bool)| {
        if at.r >= MAX_ROWS || at.c >= MAX_COLS {
            return;
        }
        let (r, c) = (at.r, at.c);
        let v = match kind {
            _ if !f.4 && kind != Kind::Text => Value::Empty,
            Kind::Num => match value.trim().parse::<f64>() {
                Ok(n) => Value::finite(if l.old_dates && date { n + 1462. } else { n }),
                Err(_) if value.trim().is_empty() => Value::Empty,
                Err(_) => value.into(),
            },
            Kind::Shared => l
                .strings
                .get(value.trim().parse::<usize>().unwrap_or(usize::MAX))
                .cloned()
                .map_or(Value::Empty, Value::Text),
            Kind::Text => Value::Text(unescape_x(value).into()),
            Kind::Bool => (value.trim() == "1" || value.trim() == "true").into(),
            Kind::Err => Error::parse(value.trim()).unwrap_or(Error::Na).into(),
            Kind::Date => {
                parse_date(&value.replace('T', " "), false).map_or_else(|| value.into(), Value::Num)
            }
        };
        if style != 0 || s.line_style(r, c) != 0 {
            s.set_style(r, c, style);
        }
        if f.3 && f.0 != 3 {
            let made = match (f.0, shared.get(f.2)) {
                (1, Some((from, base))) if formula.is_empty() => {
                    let moved = base.parsed().expr.as_ref().ok().and_then(|e| {
                        super::parse::offset(
                            &base.text,
                            e,
                            r as i64 - from.r as i64,
                            c as i64 - from.c as i64,
                        )
                    });
                    Some(moved.map_or_else(|| base.clone(), |t| Formula::new(&t)))
                }
                _ if formula.is_empty() => None,
                _ => Some(Formula::new(
                    import_formula(formula).trim_start_matches('='),
                )),
            };
            if let Some(made) = made {
                if f.0 == 1 && !formula.is_empty() {
                    shared.insert(f.2.into(), (at, made.clone()));
                }
                if let (2, Some(g)) = (f.0, f.1) {
                    if !g.is_cell() && g.start() == at && g.area() < 4_000_000 {
                        spills.insert(at, (g.rows(), g.cols(), false));
                    }
                }
                s.set_formula(r, c, Some(made));
                if !f.4 || (kind == Kind::Num && value.trim().is_empty()) {
                    l.missing.push((id, at));
                }
            }
        } else if f.0 == 3 {
            l.lose(lost::TABLES);
        }
        if !v.is_empty() {
            s.set_value(r, c, v);
        }
    };
    loop {
        let ev = r.read_event().map_err(err)?;
        let empty = matches!(ev, Event::Empty(_));
        match ev {
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                b"row" => {
                    let row = attr(&e, b"r")
                        .and_then(|v| v.parse::<u32>().ok())
                        .map_or(next, |v| v.max(1) - 1);
                    next = row + 1;
                    at = cell(row, 0);
                    if row >= MAX_ROWS {
                        continue;
                    }
                    let is = |k| attr(&e, k).is_some_and(|v| v == "1" || v == "true");
                    let ht = attr(&e, b"ht")
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(|h| (h * 4. / 3.).round().clamp(0., 1000.));
                    let hidden = is(b"hidden") || ht == Some(0.);
                    if hidden || ht.is_some_and(|h| h != dh) {
                        heights.push((
                            row,
                            Size {
                                size: ht.filter(|h| *h > 0.).unwrap_or(dh),
                                hidden,
                                filtered: false,
                                fixed: is(b"customHeight"),
                            },
                        ));
                    }
                    if let Some(k) = attr(&e, b"s")
                        .filter(|_| is(b"customFormat"))
                        .and_then(|v| v.parse::<usize>().ok())
                    {
                        let k = l.formats.get(k).map_or(0, |f| f.0);
                        if k != 0 {
                            row_styles.insert(row, k);
                            Arc::make_mut(&mut s.row_styles).insert(row, k);
                        }
                    }
                    if let Some(o) = attr(&e, b"outlineLevel")
                        .and_then(|v| v.parse::<u8>().ok())
                        .filter(|o| *o > 0)
                    {
                        groups.insert(row, o.min(7));
                    }
                }
                b"c" => {
                    (kind, style, date) = (Kind::Num, default_style, false);
                    (f_kind, f_ref, has_f, has_v) = (0, None, false, false);
                    value.clear();
                    formula.clear();
                    for a in e.attributes().with_checks(false).flatten() {
                        match a.key.as_ref() {
                            b"r" => {
                                if let Some(x) =
                                    std::str::from_utf8(&a.value).ok().and_then(parse_cell)
                                {
                                    at = x;
                                }
                            }
                            b"s" => {
                                (style, date) = std::str::from_utf8(&a.value)
                                    .ok()
                                    .and_then(|v| v.parse::<usize>().ok())
                                    .and_then(|k| l.formats.get(k).copied())
                                    .unwrap_or((default_style, false))
                            }
                            b"t" => {
                                kind = match &*a.value {
                                    b"s" => Kind::Shared,
                                    b"str" | b"inlineStr" => Kind::Text,
                                    b"b" => Kind::Bool,
                                    b"e" => Kind::Err,
                                    b"d" => Kind::Date,
                                    _ => Kind::Num,
                                }
                            }
                            _ => {}
                        }
                    }
                    if empty {
                        finish(
                            l,
                            s,
                            at,
                            Kind::Num,
                            "",
                            "",
                            style,
                            date,
                            (0, None, "", false, false),
                        );
                        at.c += 1;
                    }
                }
                b"v" | b"t" if !empty && !phonetic => {
                    inside = In::Value;
                    has_v = true;
                }
                b"rPh" => phonetic = !empty,
                b"f" => {
                    has_f = true;
                    f_kind = match attr(&e, b"t").as_deref() {
                        Some("shared") => 1,
                        Some("array") => 2,
                        Some("dataTable") => 3,
                        _ => 0,
                    };
                    f_ref = attr(&e, b"ref").and_then(|v| parse_range(&v));
                    f_si = attr(&e, b"si").unwrap_or_default().into_owned();
                    if !empty {
                        inside = In::Formula;
                    }
                }
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                b"c" => {
                    if kind == Kind::Text && !has_v {
                        kind = Kind::Num;
                    }
                    finish(
                        l,
                        s,
                        at,
                        kind,
                        &value,
                        &formula,
                        style,
                        date,
                        (f_kind, f_ref, &f_si, has_f, has_v),
                    );
                    at.c += 1;
                }
                b"rPh" => phonetic = false,
                b"v" | b"t" | b"f" => inside = In::None,
                _ => {}
            },
            Event::Text(t) if inside != In::None => {
                let t = t.decode().map_err(|e| e.to_string())?;
                if inside == In::Value {
                    value.push_str(&t)
                } else {
                    formula.push_str(&t)
                }
            }
            Event::CData(t) if inside != In::None => {
                let t = t.decode().map_err(|e| e.to_string())?;
                if inside == In::Value {
                    value.push_str(&t)
                } else {
                    formula.push_str(&t)
                }
            }
            Event::GeneralRef(e) if inside != In::None => {
                if inside == In::Value {
                    value.push_str(&entity(&e))
                } else {
                    formula.push_str(&entity(&e))
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    s.heights = Arc::new(Sizes::from_entries(dh, MAX_ROWS, heights));
    s.row_styles = Arc::new(row_styles);
    s.row_groups = Arc::new(groups);
    if !spills.is_empty() {
        // Cells under an old array formula hold copies of it in some files. Only the first one counts.
        for (at, (rows, cols, _)) in &spills {
            for (r, c) in range(at.r, at.c, at.r + rows - 1, at.c + cols - 1)
                .cells()
                .skip(1)
            {
                s.set_formula(r, c, None);
            }
        }
        s.spills = Arc::new(Spills { anchors: spills });
    }
    Ok(())
}

fn points(n: &Node) -> Vec<Point> {
    n.elements()
        .filter(|v| v.is("cfvo"))
        .map(|v| Point {
            kind: match v.attr("type") {
                Some("min" | "autoMin") => PointKind::Min,
                Some("max" | "autoMax") => PointKind::Max,
                Some("percent") => PointKind::Percent,
                Some("percentile") => PointKind::Percentile,
                Some("formula") => PointKind::Formula,
                _ => PointKind::Num,
            },
            val: v.attr("val").unwrap_or("").into(),
            gte: !off(v, "gte"),
        })
        .collect()
}
fn rule(l: &Load, n: &Node, at: &[Range]) -> Option<Rule> {
    let f: Vec<String> = n
        .elements()
        .filter(|x| x.is("formula"))
        .map(|x| import_formula(&x.text()))
        .collect();
    let one = |k: usize| f.get(k).cloned().unwrap_or_default();
    let text = |op| Test::Text {
        op,
        text: n.attr("text").unwrap_or("").into(),
    };
    let test = match n.attr("type")? {
        "cellIs" => Test::Cell {
            op: Cmp::parse(n.attr("operator").unwrap_or("equal")),
            a: one(0),
            b: one(1),
        },
        "expression" => Test::Expr(one(0)),
        "containsText" => text(TextOp::Contains),
        "notContainsText" => text(TextOp::NotContains),
        "beginsWith" => text(TextOp::Begins),
        "endsWith" => text(TextOp::Ends),
        "containsBlanks" => Test::Blank(true),
        "notContainsBlanks" => Test::Blank(false),
        "containsErrors" => Test::Error(true),
        "notContainsErrors" => Test::Error(false),
        "duplicateValues" => Test::Repeat { unique: false },
        "uniqueValues" => Test::Repeat { unique: true },
        "top10" => Test::Top {
            rank: n.num("rank").unwrap_or(10.) as u32,
            percent: yes(n, "percent"),
            bottom: yes(n, "bottom"),
        },
        "aboveAverage" => Test::Average {
            below: off(n, "aboveAverage"),
        },
        "timePeriod" => Test::When(match n.attr("timePeriod")? {
            "yesterday" => Period::Yesterday,
            "tomorrow" => Period::Tomorrow,
            "last7Days" => Period::Last7Days,
            "lastWeek" => Period::LastWeek,
            "thisWeek" => Period::ThisWeek,
            "nextWeek" => Period::NextWeek,
            "lastMonth" => Period::LastMonth,
            "thisMonth" => Period::ThisMonth,
            "nextMonth" => Period::NextMonth,
            _ => Period::Today,
        }),
        "colorScale" => {
            let c = n.child("colorScale")?;
            let colors: Vec<u32> = c
                .elements()
                .filter(|x| x.is("color"))
                .map(|x| l.colors.get(x).unwrap_or(0xFFFFFF))
                .collect();
            let points = points(c);
            if points.len() < 2 || points.len() != colors.len() {
                return None;
            }
            Test::Scale { points, colors }
        }
        "dataBar" => {
            let c = n.child("dataBar")?;
            let mut p = points(c).into_iter();
            Test::Bar {
                low: p.next()?,
                high: p.next()?,
                color: c
                    .child("color")
                    .and_then(|c| l.colors.get(c))
                    .unwrap_or(0x638EC6),
                show: !off(c, "showValue"),
            }
        }
        "iconSet" => {
            let c = n.child("iconSet")?;
            Test::Icons {
                set: c.attr("iconSet").unwrap_or("3TrafficLights1").into(),
                points: points(c),
                reverse: yes(c, "reverse"),
                show: !off(c, "showValue"),
            }
        }
        _ => return None,
    };
    let look = n
        .num("dxfId")
        .and_then(|k| l.dxfs.get(k as usize))
        .cloned()
        .unwrap_or_default();
    Some(Rule {
        ranges: at.to_vec(),
        test,
        look,
        priority: n.num("priority").unwrap_or(99.) as i32,
        stop: yes(n, "stopIfTrue"),
    })
}
fn check(n: &Node) -> Option<Check> {
    let formula = |k: &str| {
        n.child(k)
            .map(|f| import_formula(f.child("f").unwrap_or(f).text().trim()))
            .unwrap_or_default()
    };
    let t = |k: &str| n.attr(k).unwrap_or("").to_string();
    let kind = CheckKind::ALL
        .iter()
        .find(|k| Some(k.1) == n.attr("type"))
        .map_or(CheckKind::Any, |k| k.0);
    let at = n
        .attr("sqref")
        .map(ranges)
        .or_else(|| n.child("sqref").map(|s| ranges(&s.text())))?;
    if at.is_empty() {
        return None;
    }
    Some(Check {
        ranges: at,
        kind,
        op: Cmp::parse(n.attr("operator").unwrap_or("between")),
        a: formula("formula1"),
        b: formula("formula2"),
        blank: on(n, "allowBlank"),
        dropdown: !on(n, "showDropDown"),
        stop: matches!(n.attr("errorStyle"), None | Some("stop")) && on(n, "showErrorMessage"),
        error_title: t("errorTitle"),
        error: t("error"),
        prompt_title: t("promptTitle"),
        prompt: t("prompt"),
    })
}
/// Everything on a sheet besides its cells.
fn extras(l: &mut Load, b: &mut Book, i: usize, path: &str, x: &Node) {
    let rels = l.pack.rels(path);
    let rel = |id: Option<&str>| id.and_then(|id| rels.iter().find(|r| r.id == id));
    let id = b.sheets[i].id;
    if x.child("sheetProtection").is_some_and(|p| yes(p, "sheet")) {
        l.lose(lost::PROTECTION);
    }
    for (k, what) in [
        ("pivotTable", lost::PIVOTS),
        ("threadedComment", lost::THREADS),
        ("slicer", lost::SLICERS),
        ("timeline", lost::SLICERS),
    ] {
        if rels.iter().any(|r| r.kind == k) {
            l.lose(what);
        }
    }
    let kids = |k: &str| x.child(k).into_iter().flat_map(|n| n.elements());
    let mut merges: Vec<Range> = vec![];
    for g in kids("mergeCells")
        .filter_map(|m| parse_range(m.attr("ref")?))
        .filter(|g| !g.is_cell())
    {
        if x.child("mergeCells")
            .is_some_and(|m| m.children.len() > 5000)
            || !merges.iter().any(|m| m.meets(&g))
        {
            merges.push(g);
        }
    }
    let mut rules = vec![];
    for n in x.elements().filter(|n| n.is("conditionalFormatting")) {
        let at = n.attr("sqref").map(ranges).unwrap_or_default();
        rules.extend(
            n.elements()
                .filter(|r| r.is("cfRule") && !at.is_empty())
                .filter_map(|r| rule(l, r, &at)),
        );
    }
    let mut checks: Vec<Check> = kids("dataValidations").filter_map(check).collect();
    let mut sparks = vec![];
    for e in kids("extLst") {
        for n in e
            .child("dataValidations")
            .into_iter()
            .flat_map(|n| n.elements())
        {
            checks.extend(check(n));
        }
        for g in e
            .child("sparklineGroups")
            .into_iter()
            .flat_map(|n| n.elements())
        {
            let kind = match g.attr("type") {
                Some("column") => SparkKind::Column,
                Some("stacked") => SparkKind::WinLoss,
                _ => SparkKind::Line,
            };
            let color = g.child("colorSeries").and_then(|c| l.colors.get(c));
            for s in g.child("sparklines").into_iter().flat_map(|n| n.elements()) {
                let (Some(f), Some(at)) = (
                    s.child("f").map(Node::text),
                    s.child("sqref").and_then(|q| parse_range(&q.text())),
                ) else {
                    continue;
                };
                let (name, area) = f.rsplit_once('!').unwrap_or(("", &f));
                let name = name.trim_matches('\'').replace("''", "'");
                let sheet = if name.is_empty() {
                    Some(id)
                } else {
                    b.find(&name).map(|k| b.sheets[k].id)
                };
                if let (Some(sheet), Some(src)) = (sheet, parse_range(area)) {
                    sparks.push(Spark {
                        at: at.start(),
                        sheet: (sheet != id).then_some(sheet),
                        src,
                        kind,
                        color,
                    });
                }
            }
        }
    }
    let mut links = BTreeMap::new();
    for n in kids("hyperlinks") {
        let (Some(g), tip) = (
            n.attr("ref").and_then(parse_range),
            n.attr("tooltip").unwrap_or(""),
        ) else {
            continue;
        };
        let inner = n.attr("location").unwrap_or("");
        let url = match rel(n.attr("r:id")) {
            Some(r) if !inner.is_empty() => format!("{}#{inner}", r.target),
            Some(r) => r.target.clone(),
            None => format!("#{inner}"),
        };
        if let Some(url) = safe_url(&url).filter(|u| u.len() > 1) {
            for (r, c) in g.cells().take(2000) {
                links.insert(
                    cell(r, c),
                    Link {
                        url: url.into(),
                        tip: tip.into(),
                    },
                );
            }
        }
    }
    let mut notes = BTreeMap::new();
    for r in rels.iter().filter(|r| r.kind == "comments") {
        let Some(c) = l.pack.xml(&r.target) else {
            continue;
        };
        let authors: Vec<String> = c
            .child("authors")
            .into_iter()
            .flat_map(|n| n.elements())
            .map(|n| n.text())
            .collect();
        for n in c
            .child("commentList")
            .into_iter()
            .flat_map(|n| n.elements())
        {
            let (Some(at), Some(t)) = (n.attr("ref").and_then(parse_cell), n.child("text")) else {
                continue;
            };
            let author = n
                .num("authorId")
                .and_then(|k| authors.get(k as usize))
                .map_or("", |s| s.as_str());
            let mut text: String = t
                .elements()
                .filter(|e| e.is("t") || e.is("r"))
                .map(|e| {
                    if e.is("t") {
                        e.text()
                    } else {
                        e.child("t").map(Node::text).unwrap_or_default()
                    }
                })
                .collect();
            // Excel starts a note with its author's name in bold.
            if let Some(rest) = text
                .strip_prefix(author)
                .and_then(|t| t.strip_prefix(':'))
                .filter(|_| !author.is_empty())
            {
                text = rest.trim_start().into();
            }
            notes.insert(
                at,
                Note {
                    text: text.replace("\r\n", "\n").into(),
                    author: author.into(),
                },
            );
        }
    }
    let mut page = (*b.sheets[i].page).clone();
    page.fit = Fit::Scale(100);
    if let Some(m) = x.child("pageMargins") {
        page.margins = ["left", "top", "right", "bottom"]
            .map(|k| m.num(k).unwrap_or(0.7).clamp(0., 5.) as f32);
    }
    if let Some(p) = x.child("pageSetup") {
        page.landscape = p.attr("orientation") == Some("landscape");
        page.paper = Paper::ALL
            .iter()
            .find(|k| p.num("paperSize") == Some(k.4 as f64))
            .map_or(
                if p.num("paperSize").is_some() {
                    Paper::A4
                } else {
                    page.paper
                },
                |k| k.0,
            );
        page.fit = if x
            .path(&["sheetPr", "pageSetUpPr"])
            .is_some_and(|f| yes(f, "fitToPage"))
        {
            Fit::Pages(
                p.num("fitToWidth").unwrap_or(1.).clamp(0., 999.) as u16,
                p.num("fitToHeight").unwrap_or(1.).clamp(0., 999.) as u16,
            )
        } else {
            Fit::Scale(p.num("scale").unwrap_or(100.).clamp(10., 400.) as u16)
        };
    }
    if let Some(p) = x.child("printOptions") {
        (page.grid, page.headings, page.center) = (
            yes(p, "gridLines"),
            yes(p, "headings"),
            yes(p, "horizontalCentered"),
        );
    }
    if let Some(p) = x.child("headerFooter") {
        let t = |k: &str| p.child(k).map(Node::text).unwrap_or_default();
        (page.header, page.footer) = (t("oddHeader"), t("oddFooter"));
    }
    let mut filter = x.child("autoFilter").cloned();
    let mut tables = vec![];
    for r in rels.iter().filter(|r| r.kind == "table") {
        let Some(t) = l.pack.xml(&r.target) else {
            continue;
        };
        let Some(g) = t.attr("ref").and_then(parse_range) else {
            continue;
        };
        let st = t.child("tableStyleInfo");
        let is = |k: &str| st.is_some_and(|s| yes(s, k));
        filter = filter.or_else(|| t.child("autoFilter").cloned());
        tables.push(Table {
            name: t
                .attr("displayName")
                .or(t.attr("name"))
                .unwrap_or("Table")
                .into(),
            sheet: id,
            range: g,
            headers: t.num("headerRowCount") != Some(0.),
            totals: t.num("totalsRowCount").is_some_and(|n| n > 0.),
            style: st.and_then(|s| s.attr("name")).unwrap_or("").into(),
            stripes: is("showRowStripes"),
            col_stripes: is("showColumnStripes"),
            first: is("showFirstColumn"),
            last: is("showLastColumn"),
        });
    }
    if !tables.is_empty() {
        Arc::make_mut(&mut b.tables).extend(tables);
    }
    let filter = filter.and_then(|f| read_filter(b, i, &f));
    let objects = drawings(l, b, i, &rels);
    let s = b.sheet_mut(i);
    if let Some(f) = &filter {
        if !f.cols.is_empty() {
            let rows: Vec<u32> = s
                .heights
                .entries()
                .filter(|(r, z)| z.hidden && *r > f.range.r1 && *r <= f.range.r2)
                .map(|x| x.0)
                .collect();
            Arc::make_mut(&mut s.heights).edit(rows, |_, z| (z.hidden, z.filtered) = (false, true));
        }
    }
    s.filter = filter.map(Arc::new);
    s.merges = Arc::new(merges);
    s.rules = Arc::new(rules);
    s.checks = Arc::new(checks);
    s.sparks = Arc::new(sparks);
    s.links = Arc::new(links);
    s.notes = Arc::new(notes);
    s.page = Arc::new(page);
    s.objects = Arc::new(objects);
}
fn read_filter(b: &Book, i: usize, f: &Node) -> Option<Filter> {
    let range = parse_range(f.attr("ref")?)?;
    let s = &b.sheets[i];
    let mut cols = BTreeMap::new();
    for n in f.elements().filter(|n| n.is("filterColumn")) {
        let c = range.c1 + n.num("colId")? as u32;
        if c > range.c2 {
            continue;
        }
        let by = if let Some(v) = n.child("filters") {
            let keep: HashSet<String> = v
                .elements()
                .filter_map(|x| x.attr("val"))
                .map(|t| t.trim().to_lowercase())
                .collect();
            // Dates are stored by year, month and day.
            let dates: Vec<_> = v
                .elements()
                .filter(|x| x.is("dateGroupItem"))
                .map(|x| ["year", "month", "day"].map(|k| x.num(k).map(|n| n as i64)))
                .collect();
            let blank = yes(v, "blank");
            let mut hide = HashSet::new();
            for r in range.r1 + 1..=range.r2.min(s.extent().0.max(1) - 1) {
                let t = b.text(s, r, c);
                let t = t.trim();
                let by_date = || {
                    s.value(r, c).num().is_some_and(|n| {
                        let d = warraq_chart::date::ymd(n);
                        dates.iter().any(|x| {
                            x.iter()
                                .zip([d.y as i64, d.m as i64, d.d as i64])
                                .all(|(a, b)| a.is_none_or(|a| a == b))
                        })
                    })
                };
                if !(if t.is_empty() {
                    blank
                } else {
                    keep.contains(&t.to_lowercase()) || (!dates.is_empty() && by_date())
                }) {
                    hide.insert(t.into());
                }
            }
            FilterBy::Hide(hide)
        } else if let Some(t) = n.child("top10") {
            FilterBy::Cond {
                op: if off(t, "top") {
                    FilterOp::Bottom
                } else {
                    FilterOp::Top
                },
                a: t.attr("val").unwrap_or("10").into(),
                b: String::new(),
            }
        } else if let Some(t) = n.child("dynamicFilter") {
            match t.attr("type") {
                Some("aboveAverage") => FilterBy::Cond {
                    op: FilterOp::Above,
                    a: String::new(),
                    b: String::new(),
                },
                Some("belowAverage") => FilterBy::Cond {
                    op: FilterOp::Below,
                    a: String::new(),
                    b: String::new(),
                },
                _ => continue,
            }
        } else if let Some(t) = n.child("customFilters") {
            let v: Vec<_> = t
                .elements()
                .map(|x| {
                    (
                        x.attr("operator").unwrap_or("equal"),
                        x.attr("val").unwrap_or(""),
                    )
                })
                .collect();
            let (op, a) = *v.first()?;
            if let (true, Some(second)) = (
                op == "greaterThanOrEqual",
                v.get(1).filter(|x| x.0 == "lessThanOrEqual"),
            ) {
                FilterBy::Cond {
                    op: FilterOp::Between,
                    a: a.into(),
                    b: second.1.into(),
                }
            } else {
                let (lead, tail) = (a.starts_with('*'), a.len() > 1 && a.ends_with('*'));
                let bare = a.trim_matches('*').to_string();
                let op = match (op, lead, tail) {
                    ("equal", true, true) => FilterOp::Contains,
                    ("notEqual", true, true) => FilterOp::NotContains,
                    ("equal", false, true) => FilterOp::Begins,
                    ("equal", true, false) => FilterOp::Ends,
                    ("notEqual", ..) if a.trim().is_empty() => FilterOp::NotBlank,
                    ("equal", ..) if a.trim().is_empty() => FilterOp::Blank,
                    ("notEqual", ..) => FilterOp::NotEqual,
                    ("greaterThan", ..) => FilterOp::Greater,
                    ("greaterThanOrEqual", ..) => FilterOp::GreaterEqual,
                    ("lessThan", ..) => FilterOp::Less,
                    ("lessThanOrEqual", ..) => FilterOp::LessEqual,
                    _ => FilterOp::Equal,
                };
                FilterBy::Cond {
                    op,
                    a: bare,
                    b: String::new(),
                }
            }
        } else {
            continue;
        };
        cols.insert(c, by);
    }
    Some(Filter { range, cols })
}
fn drawings(l: &mut Load, b: &mut Book, i: usize, rels: &[Rel]) -> Vec<Object> {
    const EMU: f64 = 9525.;
    let mut out = vec![];
    for r in rels.iter().filter(|r| r.kind == "drawing") {
        let Some(x) = l.pack.xml(&r.target) else {
            continue;
        };
        let parts = l.pack.rels(&r.target);
        for a in x.elements().filter(|a| a.name.ends_with("Anchor")) {
            let place = |k: &str| {
                let n = a.child(k)?;
                let v = |k: &str| {
                    n.child(k)
                        .and_then(|x| x.text().trim().parse::<f64>().ok())
                        .unwrap_or(0.)
                        .max(0.)
                };
                Some((
                    cell(
                        (v("row") as u32).min(MAX_ROWS - 1),
                        (v("col") as u32).min(MAX_COLS - 1),
                    ),
                    (v("colOff") / EMU) as f32,
                    (v("rowOff") / EMU) as f32,
                ))
            };
            let s = b.sheets[i].clone();
            let (at, dx, dy) = place("from").unwrap_or_else(|| {
                let p = a.child("pos");
                let v = |k: &str| p.and_then(|p| p.num(k)).unwrap_or(0.) / EMU;
                let (x, y) = (v("x"), v("y"));
                let at = cell(s.heights.at(y), s.widths.at(x));
                (
                    at,
                    (x - s.widths.offset(at.c)) as f32,
                    (y - s.heights.offset(at.r)) as f32,
                )
            });
            let ext = a
                .child("ext")
                .and_then(|e| Some((e.num("cx")? / EMU, e.num("cy")? / EMU)));
            let (w, h) = ext
                .or_else(|| {
                    let (to, tx, ty) = place("to")?;
                    Some((
                        s.widths.offset(to.c) + tx as f64 - s.widths.offset(at.c) - dx as f64,
                        s.heights.offset(to.r) + ty as f64 - s.heights.offset(at.r) - dy as f64,
                    ))
                })
                .unwrap_or((360., 240.));
            let target = |id: Option<&str>| {
                parts
                    .iter()
                    .find(|p| Some(p.id.as_str()) == id && !p.external)
            };
            let kind = if let Some(f) = a.find("graphicFrame") {
                let theme = l.colors.theme;
                let color = |k: &str| {
                    let i = [
                        "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4",
                        "accent5", "accent6", "hlink", "folHlink",
                    ]
                    .iter()
                    .position(|n| *n == k)
                    .or(match k {
                        "bg1" => Some(0),
                        "tx1" => Some(1),
                        "bg2" => Some(2),
                        "tx2" => Some(3),
                        _ => None,
                    })?;
                    Some(rgb(theme[i]))
                };
                let c = f
                    .find("chart")
                    .and_then(|c| target(c.attr("r:id")))
                    .and_then(|p| l.pack.get(&p.target))
                    .and_then(|x| warraq_chart::read(x, &color));
                match c {
                    Some(c) => ObjectKind::Chart(Arc::new(c)),
                    None => {
                        l.lose(lost::SHAPES);
                        continue;
                    }
                }
            } else if let Some(p) = a.child("pic") {
                let Some(t) = p.find("blip").and_then(|n| target(n.attr("r:embed"))) else {
                    continue;
                };
                let Some(data) = l.pack.get(&t.target) else {
                    continue;
                };
                let ext = t
                    .target
                    .rsplit('.')
                    .next()
                    .unwrap_or("png")
                    .to_ascii_lowercase();
                ObjectKind::Image {
                    data: data.into(),
                    ext: ext.as_str().into(),
                    alt: p
                        .find("cNvPr")
                        .and_then(|n| n.attr("descr"))
                        .unwrap_or("")
                        .into(),
                }
            } else {
                l.lose(lost::SHAPES);
                continue;
            };
            out.push(Object {
                id: b.new_id(),
                at,
                dx,
                dy,
                w: w.clamp(8., 8000.) as f32,
                h: h.clamp(8., 8000.) as f32,
                kind,
            });
        }
    }
    out
}
