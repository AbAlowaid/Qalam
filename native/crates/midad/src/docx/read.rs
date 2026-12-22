//! `.docx` to the document model. Styles, themes and table styles are resolved to what the page shows.
use super::*;
use crate::{fonts, model::*, ops};
use std::{collections::HashMap, sync::Arc};
use warraq_ooxml::{Node, Package, Rel};
use warraq_ui::{
    text::{Align, Style},
    theme::*,
};
/// Deepest nesting of tables and wrappers that is still opened.
const DEEP: usize = 24;
#[derive(Clone, Default)]
struct TableStyle {
    base: Option<String>,
    borders: HashMap<String, Edge>,
    pad: [Option<f32>; 4],
    p: PFmt,
    r: RProps,
    parts: HashMap<String, Part>,
}
#[derive(Clone, Default)]
struct Part {
    p: PFmt,
    r: RProps,
    shade: Option<Color>,
    borders: HashMap<String, Edge>,
}
struct Reader {
    pkg: Arc<Package>,
    doc: Doc,
    part: Arc<str>,
    rels: HashMap<String, Rel>,
    theme_fonts: HashMap<&'static str, String>,
    theme_colors: HashMap<String, Color>,
    tables: HashMap<String, TableStyle>,
    exts: HashMap<String, u32>,
    images: HashMap<String, Option<(Arc<Vec<u8>>, &'static str)>>,
    hf: HashMap<String, u32>,
    fields: Vec<FieldState>,
    note: Option<i64>,
}
struct FieldState {
    instr: String,
    xml: String,
    separated: bool,
    /// The result is replaced by a live field.
    skip: bool,
    link: Option<Arc<str>>,
    marked: bool,
}
#[derive(Clone, Default)]
struct Run {
    link: Option<Arc<str>>,
    change: Option<(Change, String)>,
}
fn on(n: &Node) -> bool {
    !matches!(n.attr("val"), Some("0" | "false" | "off" | "none"))
}
fn tw(n: &Node, k: &str) -> Option<f32> {
    let v = n.attr(k)?;
    // Strict files may carry units.
    if let Some(p) = v.strip_suffix("pt") {
        return p.parse::<f32>().ok().map(|v| v * PT);
    }
    v.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(-31680., 31680.) / 15.)
}
fn xml(n: &Node) -> String {
    let mut s = String::new();
    n.write(&mut s);
    s
}
fn align(s: &str) -> Option<Align> {
    Some(match s {
        "left" | "start" => Align::Start,
        "center" => Align::Center,
        "right" | "end" => Align::End,
        "both" | "distribute" | "lowKashida" | "mediumKashida" | "highKashida"
        | "thaiDistribute" => Align::Justify,
        _ => return None,
    })
}
pub fn read(bytes: &[u8]) -> Result<Doc, String> {
    let pkg = Arc::new(Package::read(bytes)?);
    let main = pkg
        .main_part()
        .filter(|p| pkg.get(p).is_some())
        .or_else(|| {
            pkg.get("word/document.xml")
                .map(|_| "word/document.xml".to_owned())
        })
        .ok_or("no document part")?;
    let root = warraq_ooxml::parse(pkg.get(&main).ok_or("no document part")?)?;
    let body = root.child("body").ok_or("no document body")?;
    let mut doc = Doc::blank(false);
    doc.main = main.as_str().into();
    doc.pkg = Some(pkg.clone());
    let mut r = Reader {
        rels: pkg
            .rels(&main)
            .into_iter()
            .map(|r| (r.id.clone(), r))
            .collect(),
        part: main.as_str().into(),
        pkg,
        doc,
        theme_fonts: HashMap::new(),
        theme_colors: HashMap::new(),
        tables: HashMap::new(),
        exts: HashMap::new(),
        images: HashMap::new(),
        hf: HashMap::new(),
        fields: vec![],
        note: None,
    };
    let part = |r: &Reader, kind: &str| {
        r.rels
            .values()
            .find(|x| x.kind == kind && !x.external)
            .map(|x| x.target.clone())
    };
    if let Some(t) = part(&r, "theme").and_then(|p| r.pkg.xml(&p)) {
        r.theme(&t)
    }
    let numbering = part(&r, "numbering").and_then(|p| r.pkg.xml(&p));
    if let Some(n) = &numbering {
        r.numbering(n)
    }
    let styles = part(&r, "styles").and_then(|p| r.pkg.xml(&p));
    r.styles(styles.as_ref(), numbering.as_ref());
    if let Some(s) = part(&r, "settings").and_then(|p| r.pkg.xml(&p)) {
        r.doc.even_odd = s.flag("evenAndOddHeaders").unwrap_or(false)
    }
    // The direction most paragraphs use decides for the ones without letters.
    let (mut rtl, mut all) = (0, 0);
    direction(body, &mut rtl, &mut all, 0);
    let last = body.child("sectPr");
    r.doc.rtl = rtl * 2 > all || last.is_some_and(|s| s.flag("bidi").unwrap_or(false));
    r.doc.ar = r.doc.rtl;
    if let Some(c) = part(&r, "comments").and_then(|p| r.pkg.xml(&p)) {
        let v = c
            .elements()
            .filter(|n| n.is("comment"))
            .map(|n| Comment {
                id: n.num("id").unwrap_or(-1.) as i64,
                author: n.attr("author").unwrap_or("").into(),
                date: n.attr("date").unwrap_or("").into(),
                text: n
                    .elements()
                    .map(|p| p.text())
                    .collect::<Vec<_>>()
                    .join("\n"),
            })
            .collect();
        r.doc.comments = Arc::new(v)
    }
    if let Some(p) = part(&r, "footnotes") {
        r.notes(&p)
    }
    if let Some(s) = last {
        r.doc.section = Arc::new(r.section(s))
    }
    let mut v = r.blocks(body, None, 0);
    let st = r.doc.styles.fallback.latin.clone();
    ops::tidy(&mut v, Some(new_para(st, PFmt::default())));
    r.doc.body = Arc::new(v);
    Ok(r.doc)
}
fn direction(n: &Node, rtl: &mut usize, all: &mut usize, deep: usize) {
    if deep > 60 {
        return;
    }
    for c in n.elements() {
        if c.is("p") {
            let text = c.text();
            if let Some(strong) = warraq_ui::text::first_strong(&text) {
                *all += 1;
                let flag = c.child("pPr").and_then(|p| p.flag("bidi"));
                *rtl += flag.unwrap_or(strong && c.path(&["pPr", "pStyle"]).is_some()) as usize
            }
        } else {
            direction(c, rtl, all, deep + 1)
        }
    }
}
impl Reader {
    fn theme(&mut self, t: &Node) {
        let Some(e) = t.child("themeElements") else {
            return;
        };
        for (key, group) in [("major", "majorFont"), ("minor", "minorFont")] {
            if let Some(f) = e.path(&["fontScheme", group]) {
                for (kind, name) in [("latin", ""), ("cs", "cs")] {
                    let mut face = f
                        .child(kind)
                        .and_then(|n| n.attr("typeface"))
                        .unwrap_or("")
                        .to_owned();
                    if face.is_empty() && kind == "cs" {
                        face = f
                            .elements()
                            .find(|n| n.is("font") && n.attr("script") == Some("Arab"))
                            .and_then(|n| n.attr("typeface"))
                            .unwrap_or("")
                            .to_owned()
                    }
                    let k = match (key, name) {
                        ("major", "") => "major",
                        ("major", _) => "majorcs",
                        (_, "") => "minor",
                        _ => "minorcs",
                    };
                    if !face.is_empty() {
                        self.theme_fonts.insert(k, face);
                    }
                }
            }
        }
        if let Some(c) = e.child("clrScheme") {
            for n in c.elements() {
                let v = n
                    .elements()
                    .next()
                    .and_then(|x| x.attr("lastClr").or(x.attr("val")))
                    .and_then(Color::parse);
                if let Some(v) = v {
                    self.theme_colors.insert(n.local().into(), v);
                }
            }
        }
    }
    fn color(&self, n: &Node, val: &str, theme: &str) -> Option<Color> {
        if let Some(t) = n.attr(theme) {
            let k = match t {
                "text1" | "dark1" => "dk1",
                "text2" | "dark2" => "dk2",
                "background1" | "light1" => "lt1",
                "background2" | "light2" => "lt2",
                "hyperlink" => "hlink",
                "followedHyperlink" => "folHlink",
                t => t,
            };
            if let Some(c) = self.theme_colors.get(k) {
                let part = |k: &str| {
                    n.attr(k)
                        .and_then(|v| u8::from_str_radix(v, 16).ok())
                        .map(|v| v as f32 / 255.)
                };
                let (tint, shade) = if theme == "themeFill" {
                    ("themeFillTint", "themeFillShade")
                } else {
                    ("themeTint", "themeShade")
                };
                let mut c = *c;
                if let Some(t) = part(tint) {
                    c = Color::WHITE.mix(c, t)
                }
                if let Some(s) = part(shade) {
                    c = Color::BLACK.mix(c, s)
                }
                return Some(c);
            }
        }
        n.attr(val).filter(|v| *v != "auto").and_then(Color::parse)
    }
    fn shade(&self, p: &Node) -> Option<Option<Color>> {
        let s = p.child("shd")?;
        if s.attr("val") == Some("solid") {
            return Some(self.color(s, "color", "themeColor"));
        }
        Some(self.color(s, "fill", "themeFill"))
    }
    fn rpr(&self, n: &Node) -> RProps {
        let mut r = RProps::default();
        for c in n.elements() {
            match c.local() {
                "rFonts" => {
                    let pick = |theme: &str, plain: &[&str]| {
                        c.attr(theme)
                            .and_then(|t| {
                                let k = match (t.starts_with("major"), t.ends_with("Bidi")) {
                                    (true, false) => "major",
                                    (true, true) => "majorcs",
                                    (false, false) => "minor",
                                    (false, true) => "minorcs",
                                };
                                self.theme_fonts.get(k).map(|s| s.as_str())
                            })
                            .or_else(|| plain.iter().find_map(|k| c.attr(k)))
                            .and_then(fonts::clean)
                    };
                    r.family = pick("asciiTheme", &["ascii", "hAnsi"]);
                    r.family_cs = pick("cstheme", &["cs"])
                }
                "b" => r.bold = Some(on(c)),
                "bCs" => r.bold_cs = Some(on(c)),
                "i" => r.italic = Some(on(c)),
                "iCs" => r.italic_cs = Some(on(c)),
                "strike" => r.strike = Some(on(c)),
                "dstrike" if on(c) => r.strike = Some(true),
                "u" => r.underline = Some(on(c)),
                "color" => r.color = Some(self.color(c, "val", "themeColor")),
                "sz" => r.size = c.num("val").map(|v| (v as f32 / 2.).clamp(1., 1638.) * PT),
                "szCs" => r.size_cs = c.num("val").map(|v| (v as f32 / 2.).clamp(1., 1638.) * PT),
                "highlight" => {
                    r.highlight = Some(
                        HIGHLIGHTS
                            .iter()
                            .find(|h| Some(h.0) == c.attr("val"))
                            .map(|h| rgb(h.1)),
                    )
                }
                "shd" if r.highlight.is_none() => {
                    r.highlight = Some(self.color(c, "fill", "themeFill"))
                }
                "vertAlign" => {
                    r.script = Some(match c.attr("val") {
                        Some("superscript") => 1,
                        Some("subscript") => -1,
                        _ => 0,
                    })
                }
                "spacing" => r.spacing = tw(c, "val"),
                _ => {}
            }
        }
        r
    }
    fn edges(&self, n: &Node) -> HashMap<String, Edge> {
        n.elements()
            .map(|e| {
                let k = match e.local() {
                    "left" => "start",
                    "right" => "end",
                    k => k,
                };
                (k.to_owned(), self.edge(e))
            })
            .collect()
    }
    fn edge(&self, e: &Node) -> Edge {
        let kind = match e.attr("val").unwrap_or("none") {
            "none" | "nil" => LineKind::None,
            "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => LineKind::Dashed,
            "dotted" => LineKind::Dotted,
            "double" | "triple" => LineKind::Double,
            _ => LineKind::Solid,
        };
        Edge {
            kind,
            w: (e.num("sz").unwrap_or(4.) as f32 / 8.).clamp(0.25, 12.) * PT,
            color: self.color(e, "color", "themeColor").unwrap_or(Color::BLACK),
        }
    }
    fn ppr(&mut self, n: &Node) -> PFmt {
        let mut f = PFmt::default();
        for c in n.elements() {
            match c.local() {
                "pStyle" => f.style = c.attr("val").filter(|v| *v != "Normal").map(Into::into),
                "jc" => f.align = c.attr("val").and_then(align),
                "bidi" => f.rtl = Some(on(c)),
                "keepNext" => f.keep_next = Some(on(c)),
                "keepLines" => f.keep_lines = Some(on(c)),
                "pageBreakBefore" => f.break_before = Some(on(c)),
                "widowControl" => f.widow = Some(on(c)),
                "contextualSpacing" => f.contextual = Some(on(c)),
                "outlineLvl" => f.outline = c.num("val").map(|v| v as u8).filter(|v| *v < 9),
                "numPr" => {
                    f.list = Some(ListRef {
                        num: c
                            .val("numId")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(u32::MAX),
                        lvl: c
                            .val("ilvl")
                            .and_then(|v| v.parse::<u8>().ok())
                            .unwrap_or(0)
                            .min(8),
                    })
                }
                "ind" => {
                    f.start = tw(c, "start").or_else(|| tw(c, "left"));
                    f.end = tw(c, "end").or_else(|| tw(c, "right"));
                    f.first = tw(c, "hanging").map(|v| -v).or_else(|| tw(c, "firstLine"))
                }
                "spacing" => {
                    let auto = |k: &str| matches!(c.attr(k), Some("1" | "true" | "on"));
                    f.before = if auto("beforeAutospacing") {
                        Some(14. * PT)
                    } else {
                        tw(c, "before")
                    };
                    f.after = if auto("afterAutospacing") {
                        Some(14. * PT)
                    } else {
                        tw(c, "after")
                    };
                    f.line = c
                        .num("line")
                        .filter(|v| *v > 0.)
                        .map(|v| match c.attr("lineRule") {
                            Some("exact") => Spacing::Exact(v as f32 / 15.),
                            Some("atLeast") => Spacing::AtLeast(v as f32 / 15.),
                            _ => Spacing::Times((v as f32 / 240.).clamp(0.1, 20.)),
                        })
                }
                "shd" => f.shade = self.shade(n),
                "pBdr" => {
                    let e = self.edges(c);
                    let g = |k: &str| e.get(k).copied().unwrap_or(NO_EDGE);
                    f.borders = Some(Arc::new([g("top"), g("end"), g("bottom"), g("start")]))
                }
                "tabs" => {
                    let mut v: Vec<Tab> = c
                        .elements()
                        .filter(|t| !matches!(t.attr("val"), Some("clear" | "bar")))
                        .filter_map(|t| {
                            Some(Tab {
                                at: tw(t, "pos")?,
                                kind: match t.attr("val") {
                                    Some("center") => TabKind::Center,
                                    Some("right" | "end" | "decimal") => TabKind::End,
                                    _ => TabKind::Start,
                                },
                                leader: match t.attr("leader") {
                                    Some("dot" | "middleDot") => '.',
                                    Some("hyphen") => '-',
                                    Some("underscore" | "heavy") => '_',
                                    _ => ' ',
                                },
                            })
                        })
                        .take(100)
                        .collect();
                    v.sort_by(|a, b| a.at.total_cmp(&b.at));
                    f.tabs = Some(v.into())
                }
                _ => {}
            }
        }
        f
    }
    fn styles(&mut self, x: Option<&Node>, numbering: Option<&Node>) {
        let Some(x) = x else { return };
        let mut r0 = x
            .path(&["docDefaults", "rPrDefault", "rPr"])
            .map(|n| self.rpr(n))
            .unwrap_or_default();
        r0 = r0.over(&RProps {
            size: Some(10. * PT),
            size_cs: Some(10. * PT),
            ..Default::default()
        });
        let p0 = x
            .path(&["docDefaults", "pPrDefault", "pPr"])
            .map(|n| self.ppr(n))
            .unwrap_or_default();
        // Levels name the heading styles that use them.
        let mut linked: HashMap<String, u8> = HashMap::new();
        for a in numbering.iter().flat_map(|n| n.elements()) {
            for l in a.elements().filter(|l| l.is("lvl")) {
                if let (Some(s), Some(i)) = (l.val("pStyle"), l.num("ilvl")) {
                    linked.insert(s.into(), (i as u8).min(8));
                }
            }
        }
        let mut defs = vec![];
        for s in x.elements().filter(|n| n.is("style")) {
            let Some(id) = s.attr("styleId") else {
                continue;
            };
            let kind = match s.attr("type") {
                Some("character") => StyleKind::Char,
                Some("table") => StyleKind::Table,
                Some("numbering") => continue,
                _ => StyleKind::Para,
            };
            let mut p = s.child("pPr").map(|n| self.ppr(n)).unwrap_or_default();
            p.style = None;
            if let Some(l) = &mut p.list {
                if let Some(i) = linked.get(id) {
                    l.lvl = *i
                }
            }
            let r = s.child("rPr").map(|n| self.rpr(n)).unwrap_or_default();
            if kind == StyleKind::Table {
                let mut t = TableStyle {
                    base: s.val("basedOn").map(Into::into),
                    p: p.clone(),
                    r: r.clone(),
                    ..Default::default()
                };
                if let Some(q) = s.child("tblPr") {
                    t.borders = q
                        .child("tblBorders")
                        .map(|b| self.edges(b))
                        .unwrap_or_default();
                    t.pad = pad(q.child("tblCellMar"))
                }
                if let Some(q) = s.child("tcPr") {
                    t.parts.insert(
                        "wholeTable".into(),
                        Part {
                            shade: self.shade(q).flatten(),
                            borders: q
                                .child("tcBorders")
                                .map(|b| self.edges(b))
                                .unwrap_or_default(),
                            ..Default::default()
                        },
                    );
                }
                for c in s.elements().filter(|c| c.is("tblStylePr")) {
                    let tc = c.child("tcPr");
                    let part = Part {
                        p: c.child("pPr").map(|n| self.ppr(n)).unwrap_or_default(),
                        r: c.child("rPr").map(|n| self.rpr(n)).unwrap_or_default(),
                        shade: tc.and_then(|n| self.shade(n)).flatten(),
                        borders: tc
                            .and_then(|n| n.child("tcBorders"))
                            .map(|n| self.edges(n))
                            .unwrap_or_default(),
                    };
                    t.parts.insert(c.attr("type").unwrap_or("").into(), part);
                }
                self.tables.insert(id.into(), t);
            }
            // The default paragraph style may have a localized id.
            let default = matches!(s.attr("default"), Some("1" | "true"));
            if default && kind == StyleKind::Para && id != "Normal" {
                defs.push(StyleDef {
                    id: "Normal".into(),
                    name: "Normal".into(),
                    kind,
                    based: None,
                    next: None,
                    p: p.clone(),
                    r: r.clone(),
                })
            }
            defs.push(StyleDef {
                id: id.into(),
                name: s.val("name").unwrap_or(id).into(),
                kind,
                based: s.val("basedOn").map(Into::into),
                next: s.val("next").map(Into::into),
                p,
                r,
            })
        }
        if !defs.iter().any(|d| &*d.id == "Normal") {
            defs.push(StyleDef {
                id: "Normal".into(),
                name: "Normal".into(),
                kind: StyleKind::Para,
                based: None,
                next: None,
                p: PFmt::default(),
                r: RProps::default(),
            })
        }
        self.doc.styles = Arc::new(Styles::new(defs, p0, r0))
    }
    fn numbering(&mut self, x: &Node) {
        let mut abs: HashMap<&str, &Node> = HashMap::new();
        let mut links: HashMap<&str, &str> = HashMap::new();
        for a in x.elements().filter(|n| n.is("abstractNum")) {
            if let Some(id) = a.attr("abstractNumId") {
                abs.insert(id, a);
                if let Some(s) = a.val("styleLink") {
                    links.insert(s, id);
                }
            }
        }
        let mut nums = vec![];
        for n in x.elements().filter(|n| n.is("num")) {
            let (Some(id), Some(mut a)) = (
                n.attr("numId").and_then(|v| v.parse::<u32>().ok()),
                n.val("abstractNumId"),
            ) else {
                continue;
            };
            if let Some(l) = abs
                .get(a)
                .and_then(|x| x.val("numStyleLink"))
                .and_then(|s| links.get(s))
            {
                a = l
            }
            let mut levels: Vec<Level> = (0..9)
                .map(|i| Level {
                    fmt: "decimal".into(),
                    text: format!("%{}.", i + 1),
                    start: 1,
                    indent: (i + 1) as f32 * 48.,
                    hang: 24.,
                    font: None,
                })
                .collect();
            let mut put = |l: &Node, r: &mut Reader| {
                let i = l.num("ilvl").unwrap_or(0.) as usize;
                let Some(x) = levels.get_mut(i) else { return };
                let p = l.child("pPr").map(|p| r.ppr(p)).unwrap_or_default();
                *x = Level {
                    fmt: l.val("numFmt").unwrap_or("decimal").into(),
                    text: l.val("lvlText").unwrap_or("").chars().take(60).collect(),
                    start: l.val("start").and_then(|v| v.parse().ok()).unwrap_or(1),
                    indent: p.start.unwrap_or(0.),
                    hang: -p.first.unwrap_or(0.),
                    font: l
                        .path(&["rPr", "rFonts"])
                        .and_then(|f| f.attr("ascii"))
                        .map(Into::into),
                }
            };
            for l in abs.get(a).iter().flat_map(|a| a.elements()) {
                if l.is("lvl") {
                    put(l, self)
                }
            }
            let mut restarts = false;
            let mut starts = vec![];
            for o in n.elements().filter(|o| o.is("lvlOverride")) {
                if let Some(l) = o.child("lvl") {
                    put(l, self)
                }
                if let Some(s) = o.val("startOverride").and_then(|v| v.parse::<u32>().ok()) {
                    restarts = true;
                    starts.push((o.num("ilvl").unwrap_or(0.) as usize, s))
                }
            }
            for (i, s) in starts {
                if let Some(l) = levels.get_mut(i) {
                    l.start = s
                }
            }
            nums.push(Num {
                id,
                levels,
                saved: true,
                group: if restarts {
                    id | 0x8000_0000
                } else {
                    a.parse().unwrap_or(0)
                },
            })
        }
        self.doc.nums = Arc::new(nums)
    }
    fn with_part<R>(&mut self, path: &str, f: impl FnOnce(&mut Reader) -> R) -> R {
        let rels = self
            .pkg
            .rels(path)
            .into_iter()
            .map(|r| (r.id.clone(), r))
            .collect();
        let old = (
            std::mem::replace(&mut self.rels, rels),
            std::mem::replace(&mut self.part, path.into()),
            std::mem::take(&mut self.fields),
        );
        let r = f(self);
        (self.rels, self.part, self.fields) = old;
        r
    }
    fn notes(&mut self, path: &str) {
        let Some(x) = self.pkg.xml(path) else { return };
        let v = self.with_part(path, |r| {
            let mut v = vec![];
            for n in x.elements().filter(|n| n.is("footnote")) {
                if n.attr("type").is_some_and(|t| t != "normal") {
                    continue;
                }
                let id = n.num("id").unwrap_or(0.) as i64;
                r.note = Some(id);
                let mut blocks = r.blocks(n, None, 0);
                ops::tidy(&mut blocks, None);
                v.push(Arc::new(Note { id, blocks }))
            }
            r.note = None;
            v
        });
        self.doc.notes = Arc::new(v)
    }
    fn hf_part(&mut self, id: &str) -> Option<u32> {
        let path = self.rels.get(id)?.target.clone();
        if let Some(i) = self.hf.get(&path) {
            return Some(*i);
        }
        let x = self.pkg.xml(&path)?;
        let mut blocks = self.with_part(&path, |r| r.blocks(&x, None, 0));
        ops::tidy(&mut blocks, None);
        let v = Arc::make_mut(&mut self.doc.hf);
        v.push(Arc::new(HfPart {
            blocks,
            path: Some(path.as_str().into()),
            edited: false,
        }));
        let i = v.len() as u32 - 1;
        self.hf.insert(path, i);
        Some(i)
    }
    fn section(&mut self, n: &Node) -> Section {
        let mut s = Section {
            xml: Some(xml(n).into()),
            ..Default::default()
        };
        if let Some(p) = n.child("pgSz") {
            s.w = tw(p, "w").unwrap_or(s.w).clamp(48., 2200.);
            s.h = tw(p, "h").unwrap_or(s.h).clamp(48., 2200.)
        }
        if let Some(p) = n.child("pgMar") {
            let g = |k: &str, d: f32| tw(p, k).unwrap_or(d);
            s.margin = [
                g("top", 96.).abs(),
                g("right", 96.).max(0.),
                g("bottom", 96.).abs(),
                g("left", 96.).max(0.) + g("gutter", 0.).max(0.),
            ];
            s.header_at = g("header", 48.).max(0.);
            s.footer_at = g("footer", 48.).max(0.)
        }
        if s.margin[1] + s.margin[3] > s.w - 40. {
            s.margin[1] = s.w * 0.1;
            s.margin[3] = s.w * 0.1
        }
        if s.margin[0] + s.margin[2] > s.h - 60. {
            s.margin[0] = s.h * 0.1;
            s.margin[2] = s.h * 0.1
        }
        if let Some(c) = n.child("cols") {
            s.cols = c.num("num").unwrap_or(1.).clamp(1., 12.) as u32;
            s.gap = tw(c, "space").unwrap_or(48.).max(0.)
        }
        s.kind = match n.val("type") {
            Some("continuous") => SectionBreak::Continuous,
            Some("evenPage") => SectionBreak::Even,
            Some("oddPage") => SectionBreak::Odd,
            _ => SectionBreak::NextPage,
        };
        s.first = n.flag("titlePg").unwrap_or(false);
        s.rtl = n.flag("bidi").unwrap_or(false);
        if let Some(p) = n.child("pgNumType") {
            s.page_start = p.num("start").map(|v| v.max(0.) as u32);
            s.page_fmt = p.attr("fmt").map(Into::into)
        }
        for c in n.elements() {
            let head = c.is("headerReference");
            if head || c.is("footerReference") {
                let k = match c.attr("type") {
                    Some("first") => 1,
                    Some("even") => 2,
                    _ => 0,
                };
                let i = c
                    .attr("r:id")
                    .or(c.attr("id"))
                    .map(str::to_owned)
                    .and_then(|id| self.hf_part(&id));
                if head {
                    s.header[k] = i
                } else {
                    s.footer[k] = i
                }
            }
        }
        s
    }
    fn blocks(&mut self, n: &Node, tbl: Option<&Part>, deep: usize) -> Vec<Block> {
        let mut v = vec![];
        self.add_blocks(n, tbl, deep, None, &mut v);
        v
    }
    fn add_blocks(
        &mut self,
        n: &Node,
        tbl: Option<&Part>,
        deep: usize,
        wrap: Option<&Arc<Wrap>>,
        out: &mut Vec<Block>,
    ) {
        for c in n.elements() {
            match c.local() {
                "p" => out.push(self.para(c, tbl, wrap)),
                "tbl" if deep < DEEP => {
                    if let Some(t) = self.table(c, deep, wrap) {
                        out.push(Block::Table(Arc::new(t)))
                    }
                }
                "sdt" if deep < DEEP => {
                    let w = match wrap {
                        Some(w) => w.clone(),
                        None => Arc::new(Wrap {
                            xml: c
                                .elements()
                                .filter(|x| !x.is("sdtContent"))
                                .map(xml)
                                .collect(),
                        }),
                    };
                    if let Some(x) = c.child("sdtContent") {
                        self.add_blocks(x, tbl, deep + 1, Some(&w), out)
                    }
                }
                "customXml" | "ins" | "moveTo" | "smartTag" if deep < DEEP => {
                    self.add_blocks(c, tbl, deep + 1, wrap, out)
                }
                "sectPr" | "tcPr" | "proofErr" => {}
                _ => out.push(Block::Raw(Arc::new(RawBlock {
                    text: if matches!(c.local(), "altChunk" | "oMathPara" | "oMath") {
                        let t = c.text();
                        if t.is_empty() {
                            c.local().to_owned()
                        } else {
                            t.chars().take(200).collect()
                        }
                    } else {
                        String::new()
                    },
                    xml: xml(c),
                }))),
            }
        }
    }
    fn para(&mut self, n: &Node, tbl: Option<&Part>, wrap: Option<&Arc<Wrap>>) -> Block {
        let mut f = n.child("pPr").map(|p| self.ppr(p)).unwrap_or_default();
        let st = self.doc.styles.get(f.style_id()).clone();
        if let Some(l) = &mut f.list {
            // A level without a list continues the one from the style.
            if l.num == u32::MAX {
                match st.p.list {
                    Some(s) => l.num = s.num,
                    None => f.list = None,
                }
            }
        }
        let flag = f.rtl.or(st.p.rtl).unwrap_or(false);
        let mut base = st.r.clone();
        if let Some(t) = tbl {
            if f.style.is_none() || st.r == self.doc.styles.fallback.r {
                base = t.r.over(&base)
            }
            let p0 = &self.doc.styles.p0;
            macro_rules! from_table {
                ($($k:ident),*) => {{ $(if f.$k.is_none() && st.p.$k == p0.$k { f.$k = t.p.$k.clone() })* }};
            }
            from_table!(before, after, line, align, start, end)
        }
        let mark = n
            .path(&["pPr", "rPr"])
            .map(|r| self.rpr(r))
            .unwrap_or_default();
        let mut p = Para::new("", mark.over(&base).style(flag), PFmt::default());
        self.inline(n, &base, flag, &Run::default(), &mut p, 0);
        if let Some(st) = self.fields.last_mut() {
            // A field that starts here and ends in a later paragraph.
            if !st.marked && !st.skip && st.link.is_none() && !st.xml.is_empty() {
                let (instr, x) = (st.instr.clone(), std::mem::take(&mut st.xml));
                st.marked = true;
                self.mark(&mut p, MarkKind::FieldBegin(instr), x)
            }
        }
        if let Some(s) = n.path(&["pPr", "sectPr"]) {
            f.section = Some(Arc::new(self.section(s)))
        }
        f.rtl = Some(flag);
        let auto = warraq_ui::text::first_strong(&p.text).unwrap_or(self.doc.rtl);
        if auto == flag {
            f.rtl = None
        }
        f.wrap = wrap.cloned();
        p.fmt = f;
        let hash = para_hash(&p);
        p.fmt.src = Some(Arc::new(Src {
            xml: xml(n).into(),
            hash,
        }));
        Block::Para(Arc::new(p))
    }
    fn object(&mut self, p: &mut Para, o: Obj, st: Style) {
        let object = self.doc.intern(o);
        p.push("\u{fffc}", Style { object, ..st })
    }
    fn mark(&mut self, p: &mut Para, kind: MarkKind, xml: String) {
        let st = ops::clean(&p.runs.last().unwrap().1);
        self.object(p, Obj::Mark { kind, xml }, st)
    }
    fn inline(&mut self, n: &Node, base: &RProps, rtl: bool, run: &Run, p: &mut Para, deep: usize) {
        if deep > DEEP {
            return;
        }
        for c in n.elements() {
            match c.local() {
                "pPr" | "proofErr" | "sdtPr" | "sdtEndPr" | "smartTagPr" | "customXmlPr" => {}
                "r" => self.run(c, base, rtl, run, p),
                "hyperlink" => {
                    let id = c.attr("r:id").or(c.attr("id"));
                    let to = id
                        .and_then(|i| self.rels.get(i))
                        .map(|r| r.target.clone())
                        .or_else(|| c.attr("anchor").map(|a| format!("#{a}")));
                    let run = Run {
                        link: to.and_then(|t| safe_href(&t)).map(Into::into),
                        ..run.clone()
                    };
                    self.inline(c, base, rtl, &run, p, deep + 1)
                }
                k @ ("ins" | "del" | "moveFrom" | "moveTo") => {
                    let mut a = String::new();
                    for (k, v) in &c.attrs {
                        a.push_str(&format!(" {k}=\""));
                        warraq_ooxml::escape(v, &mut a, true);
                        a.push('"')
                    }
                    let kind = if matches!(k, "ins" | "moveTo") {
                        Change::Insert
                    } else {
                        Change::Delete
                    };
                    let run = Run {
                        change: Some((kind, a)),
                        ..run.clone()
                    };
                    self.inline(c, base, rtl, &run, p, deep + 1)
                }
                "sdt" => {
                    if let Some(x) = c.child("sdtContent") {
                        self.inline(x, base, rtl, run, p, deep + 1)
                    }
                }
                "smartTag" | "customXml" | "dir" | "bdo" => {
                    self.inline(c, base, rtl, run, p, deep + 1)
                }
                "fldSimple" => {
                    let instr = c.attr("instr").unwrap_or("").trim().to_owned();
                    if let Some(o) = live_field(&instr) {
                        let st = c
                            .path(&["r", "rPr"])
                            .map(|r| self.rpr(r))
                            .unwrap_or_default()
                            .over(base)
                            .style(rtl);
                        self.object(p, o, st)
                    } else {
                        let mut x = String::from("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> ");
                        warraq_ooxml::escape(&instr, &mut x, false);
                        x.push_str(" </w:instrText></w:r>");
                        self.mark(p, MarkKind::FieldBegin(instr), x);
                        self.mark(p, MarkKind::FieldSep, FLD_SEP.into());
                        self.inline(c, base, rtl, run, p, deep + 1);
                        self.mark(p, MarkKind::FieldEnd, FLD_END.into())
                    }
                }
                "oMath" | "oMathPara" => {
                    let t: String = c.text().chars().take(300).collect();
                    let st = base.style(false);
                    let w = (t.chars().count() as f32 * st.size * 0.55).clamp(12., 600.);
                    let h = st.size
                        * if c.find("f").is_some() || c.find("nary").is_some() {
                            1.8
                        } else {
                            1.
                        };
                    let o = Obj::Raw {
                        xml: xml(c),
                        part: self.part.clone(),
                        w,
                        h,
                        text: t,
                    };
                    self.object(p, o, st)
                }
                k => {
                    let id = c.num("id").unwrap_or(-1.) as i64;
                    let kind = match k {
                        "bookmarkStart" => MarkKind::Bookmark(c.attr("name").unwrap_or("").into()),
                        "commentRangeStart" => MarkKind::CommentStart(id),
                        "commentRangeEnd" => MarkKind::CommentEnd(id),
                        _ => MarkKind::Other,
                    };
                    self.mark(p, kind, xml(c))
                }
            }
        }
    }
    fn run(&mut self, n: &Node, base: &RProps, rtl: bool, ctx: &Run, p: &mut Para) {
        let rp = n.child("rPr");
        let direct = rp.map(|r| self.rpr(r)).unwrap_or_default();
        let chr = rp
            .and_then(|r| r.val("rStyle"))
            .filter(|s| self.doc.styles.has(s))
            .map(|s| self.doc.styles.get(s).r.clone())
            .unwrap_or_default();
        let eff = direct.over(&chr).over(base);
        let forced = rp.is_some_and(|r| r.flag("rtl") == Some(true) || r.flag("cs") == Some(true));
        let link = ctx
            .link
            .clone()
            .or_else(|| self.fields.iter().rev().find_map(|f| f.link.clone()));
        let ext = self.ext(rp, ctx.change.clone());
        let mut st = eff.style(rtl);
        st.link = link;
        let wrap = |inner: &Node| {
            let mut r = warraq_ooxml::el(&n.name);
            if let Some(p) = rp {
                r.push(p.clone())
            }
            r.push(inner.clone());
            xml(&r)
        };
        for c in n.elements() {
            let k = c.local();
            if matches!(k, "fldChar" | "instrText") {
                self.field(c, n, st.clone(), p);
                continue;
            }
            if self.fields.iter().any(|f| f.skip || !f.separated) {
                continue;
            }
            match k {
                "t" | "delText" => self.text(&c.text(), &eff, forced, rtl, &st, ext, p),
                "tab" | "ptab" => self.text("\t", &eff, forced, rtl, &st, ext, p),
                "br" => match c.attr("type") {
                    Some("page") => self.text("\u{c}", &eff, forced, rtl, &st, ext, p),
                    Some("column") => self.mark(p, MarkKind::Other, wrap(c)),
                    _ => self.text("\u{2028}", &eff, forced, rtl, &st, ext, p),
                },
                "cr" => self.text("\u{2028}", &eff, forced, rtl, &st, ext, p),
                "noBreakHyphen" => self.text("\u{2011}", &eff, forced, rtl, &st, ext, p),
                "softHyphen" => self.text("\u{ad}", &eff, forced, rtl, &st, ext, p),
                "sym" => {
                    let ch = c
                        .attr("char")
                        .and_then(|v| u32::from_str_radix(v, 16).ok())
                        .and_then(char::from_u32);
                    if let Some(ch) = ch {
                        let mut s = st.clone();
                        if let Some(f) = c.attr("font").and_then(fonts::clean) {
                            s.family = f
                        }
                        s.object = ext;
                        p.push(&ch.to_string(), s)
                    }
                }
                "footnoteReference" => {
                    let id = c.num("id").unwrap_or(0.) as i64;
                    if self.doc.notes.iter().any(|n| n.id == id) {
                        self.object(p, Obj::Footnote(id), st.clone())
                    } else {
                        self.mark(p, MarkKind::Other, wrap(c))
                    }
                }
                "footnoteRef" => {
                    if let Some(id) = self.note {
                        self.object(p, Obj::Footnote(id), st.clone())
                    }
                }
                "endnoteReference" => {
                    let t = format_number("lowerRoman", c.num("id").unwrap_or(1.).max(1.) as u32);
                    let o = Obj::Raw {
                        xml: wrap(c),
                        part: self.part.clone(),
                        w: t.len() as f32 * 5. + 2.,
                        h: 8.,
                        text: t,
                    };
                    self.object(p, o, st.clone())
                }
                "commentReference" => {
                    let id = c.num("id").unwrap_or(-1.) as i64;
                    self.mark(p, MarkKind::CommentRef(id), wrap(c))
                }
                "drawing" | "pict" | "object" | "AlternateContent" => {
                    let o = self.drawing(c, wrap(c));
                    self.object(p, o, st.clone())
                }
                "rPr" | "lastRenderedPageBreak" | "annotationRef" => {}
                _ => self.mark(p, MarkKind::Other, wrap(c)),
            }
        }
    }
    fn text(
        &mut self,
        s: &str,
        eff: &RProps,
        forced: bool,
        rtl: bool,
        st: &Style,
        ext: u32,
        p: &mut Para,
    ) {
        let mut at = 0;
        let s = s.replace(['\n', '\r', OBJ], " ");
        for (n, cs) in split_scripts(&s, rtl) {
            p.push(
                &s[at..at + n],
                Style {
                    link: st.link.clone(),
                    object: ext,
                    ..eff.style(cs || forced)
                },
            );
            at += n
        }
    }
    /// Interns run properties the model has no field for.
    fn ext(&mut self, rp: Option<&Node>, change: Option<(Change, String)>) -> u32 {
        let mut x = String::new();
        let (mut caps, mut hidden) = (false, false);
        for c in rp.iter().flat_map(|r| r.elements()) {
            match c.local() {
                "rFonts" | "b" | "bCs" | "i" | "iCs" | "strike" | "color" | "sz" | "szCs"
                | "highlight" | "vertAlign" | "spacing" | "rtl" | "cs" | "shd" => continue,
                "u" if matches!(c.attr("val"), None | Some("single" | "none")) => continue,
                "caps" | "smallCaps" => caps |= on(c),
                "vanish" => hidden |= on(c),
                _ => {}
            }
            c.write(&mut x)
        }
        if x.is_empty() && change.is_none() {
            return 0;
        }
        let key = format!("{x}|{change:?}");
        if let Some(i) = self.exts.get(&key) {
            return *i;
        }
        let i = self.doc.intern(Obj::Ext {
            rpr: x,
            caps,
            hidden,
            change,
        });
        self.exts.insert(key, i);
        i
    }
    fn field(&mut self, c: &Node, run: &Node, st: Style, p: &mut Para) {
        let whole = {
            let mut r = warraq_ooxml::el(&run.name);
            if let Some(q) = run.child("rPr") {
                r.push(q.clone())
            }
            r.push(c.clone());
            xml(&r)
        };
        if c.is("instrText") {
            if let Some(f) = self.fields.last_mut() {
                if !f.separated {
                    f.instr.push_str(&c.text());
                    f.xml.push_str(&whole)
                }
            }
            return;
        }
        match c.attr("fldCharType") {
            Some("begin") => self.fields.push(FieldState {
                instr: String::new(),
                xml: whole,
                separated: false,
                skip: false,
                link: None,
                marked: false,
            }),
            Some(k @ ("separate" | "end")) => {
                let outer = self
                    .fields
                    .iter()
                    .rev()
                    .skip(1)
                    .any(|f| f.skip || !f.separated);
                let Some(f) = self.fields.last_mut() else {
                    return;
                };
                let mut live = None;
                let mut begin = None;
                if !f.separated {
                    f.separated = true;
                    let i = f.instr.trim().to_owned();
                    live = live_field(&i);
                    f.skip = live.is_some() || outer;
                    if i.starts_with("HYPERLINK") {
                        f.link = hyperlink(&i)
                    }
                    if !f.skip && f.link.is_none() && !f.marked {
                        f.marked = true;
                        begin = Some((i, std::mem::take(&mut f.xml)))
                    }
                }
                let marked = f.marked;
                if k == "end" {
                    self.fields.pop();
                }
                if let Some(o) = live.filter(|_| !outer) {
                    self.object(p, o, st)
                }
                if let Some((i, x)) = begin {
                    self.mark(p, MarkKind::FieldBegin(i), x)
                }
                if marked {
                    let kind = if k == "end" {
                        MarkKind::FieldEnd
                    } else {
                        MarkKind::FieldSep
                    };
                    self.mark(p, kind, whole)
                }
            }
            _ => {}
        }
    }
    fn image(&mut self, id: &str) -> Option<(Arc<Vec<u8>>, &'static str)> {
        let r = self.rels.get(id)?;
        if r.external {
            return None;
        }
        let path = r.target.clone();
        if let Some(v) = self.images.get(&path) {
            return v.clone();
        }
        let v = self
            .pkg
            .get(&path)
            .and_then(|b| Some((Arc::new(b.to_vec()), sniff(b)?)));
        self.images.insert(path, v.clone());
        v
    }
    fn drawing(&mut self, c: &Node, whole: String) -> Obj {
        let part = self.part.clone();
        let d = if c.is("drawing") {
            Some(c)
        } else {
            c.find("drawing")
        };
        let (mut w, mut h) = (0f32, 0f32);
        if let Some(b) = d.and_then(|d| d.elements().next()) {
            if let Some(e) = b.child("extent") {
                w = e.num("cx").unwrap_or(0.) as f32 * EMU;
                h = e.num("cy").unwrap_or(0.) as f32 * EMU
            }
            let gd = b.path(&["graphic", "graphicData"]);
            let pic = gd.and_then(|g| g.child("pic"));
            let blip = pic.and_then(|p| p.path(&["blipFill", "blip"]));
            let img = blip
                .and_then(|x| x.attr("r:embed").or(x.attr("embed")))
                .map(str::to_owned)
                .and_then(|id| self.image(&id));
            if let (Some((data, ext)), Some(pic)) = (img, pic) {
                let crop = pic.path(&["blipFill", "srcRect"]);
                let k = |a: &str| {
                    (crop.and_then(|c| c.num(a)).unwrap_or(0.) as f32 / 1e5).clamp(0., 0.95)
                };
                let axis = |name: &str| {
                    let Some(p) = b.child(name) else {
                        return (Anchor::Text, Place::At(0.));
                    };
                    let from = match p.attr("relativeFrom") {
                        Some("page" | "leftMargin" | "topMargin") => Anchor::Page,
                        Some(
                            "margin" | "rightMargin" | "bottomMargin" | "insideMargin"
                            | "outsideMargin",
                        ) => Anchor::Margin,
                        _ => Anchor::Text,
                    };
                    let at = if let Some(o) = p.child("posOffset") {
                        Place::At(o.text().trim().parse::<f32>().unwrap_or(0.) * EMU)
                    } else {
                        match p.child("align").map(|a| a.text()).as_deref() {
                            Some("center") => Place::Center,
                            Some("right" | "bottom" | "outside") => Place::End,
                            _ => Place::Start,
                        }
                    };
                    (from, at)
                };
                let wrap = if b.is("inline") {
                    ImgWrap::Inline
                } else if b
                    .elements()
                    .any(|x| matches!(x.local(), "wrapSquare" | "wrapTight" | "wrapThrough"))
                {
                    ImgWrap::Square
                } else if b.child("wrapTopAndBottom").is_some() {
                    ImgWrap::TopBottom
                } else if matches!(b.attr("behindDoc"), Some("1" | "true")) {
                    ImgWrap::Behind
                } else {
                    ImgWrap::Front
                };
                return Obj::Picture(Picture {
                    data,
                    ext,
                    w: w.clamp(1., 4000.),
                    h: h.clamp(1., 4000.),
                    crop: [k("l"), k("t"), k("r"), k("b")],
                    wrap,
                    x: axis("positionH"),
                    y: axis("positionV"),
                    rot: pic
                        .path(&["spPr", "xfrm"])
                        .and_then(|x| x.num("rot"))
                        .unwrap_or(0.) as f32
                        / 60000.,
                    alt: b
                        .child("docPr")
                        .and_then(|d| d.attr("descr"))
                        .unwrap_or("")
                        .into(),
                    xml: Some((whole.into(), part)),
                });
            }
        }
        if w == 0. {
            // Older drawings give their size as CSS.
            let style = c
                .find("shape")
                .and_then(|s| s.attr("style"))
                .unwrap_or("")
                .to_owned();
            let css = |k: &str| {
                style.split(';').find_map(|p| {
                    let (a, v) = p.split_once(':')?;
                    (a.trim() == k)
                        .then(|| crate::html::length(v.trim()))
                        .flatten()
                })
            };
            w = css("width").unwrap_or(120.);
            h = css("height").unwrap_or(30.);
            let id = c
                .find("imagedata")
                .and_then(|i| i.attr("r:id").or(i.attr("id")))
                .map(str::to_owned);
            if let Some((data, ext)) = id.and_then(|i| self.image(&i)) {
                return Obj::Picture(Picture {
                    data,
                    ext,
                    w: w.clamp(1., 4000.),
                    h: h.clamp(1., 4000.),
                    crop: [0.; 4],
                    wrap: ImgWrap::Inline,
                    x: (Anchor::Text, Place::At(0.)),
                    y: (Anchor::Text, Place::At(0.)),
                    rot: 0.,
                    alt: String::new(),
                    xml: Some((whole.into(), part)),
                });
            }
        }
        let mut text = c
            .find("txbxContent")
            .map(|t| {
                t.elements()
                    .map(|p| p.text())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        if text.trim().is_empty() {
            text = if c.find("chart").is_some() {
                "Chart"
            } else if c.is("object") {
                "Object"
            } else if c.find("imagedata").is_some() || c.find("pic").is_some() {
                "Picture"
            } else {
                "Shape"
            }
            .into()
        }
        Obj::Raw {
            xml: whole,
            part,
            w: w.clamp(8., 1200.),
            h: h.clamp(8., 1200.),
            text: text.chars().take(2000).collect(),
        }
    }
    fn style_of(&self, id: &str) -> TableStyle {
        let mut out = TableStyle::default();
        let mut chain = vec![];
        let mut at = Some(id.to_owned());
        while let Some(s) = at.as_ref().and_then(|i| self.tables.get(i)) {
            chain.push(s);
            at = s.base.clone();
            if chain.len() > 16 {
                break;
            }
        }
        for s in chain.into_iter().rev() {
            out.borders.extend(s.borders.clone());
            for i in 0..4 {
                out.pad[i] = s.pad[i].or(out.pad[i])
            }
            out.p = s.p.over(&out.p);
            out.r = s.r.over(&out.r);
            for (k, v) in &s.parts {
                let e = out.parts.entry(k.clone()).or_default();
                e.p = v.p.over(&e.p);
                e.r = v.r.over(&e.r);
                e.shade = v.shade.or(e.shade);
                e.borders.extend(v.borders.clone())
            }
        }
        out
    }
    fn table(&mut self, n: &Node, deep: usize, wrap: Option<&Arc<Wrap>>) -> Option<Table> {
        let empty = warraq_ooxml::el("w:tblPr");
        let pr = n.child("tblPr").unwrap_or(&empty);
        let style = pr
            .val("tblStyle")
            .map(|s| self.style_of(s))
            .unwrap_or_default();
        let mut borders = style.borders.clone();
        if let Some(b) = pr.child("tblBorders") {
            borders.extend(self.edges(b))
        }
        let own = pad(pr.child("tblCellMar"));
        let pick = |i: usize, d: f32| own[i].or(style.pad[i]).unwrap_or(d);
        let look = pr.child("tblLook");
        let bits = look
            .and_then(|l| l.attr("val"))
            .and_then(|v| u32::from_str_radix(v, 16).ok())
            .unwrap_or(0x04a0);
        let has = |k: &str, bit: u32| {
            look.and_then(|l| l.attr(k))
                .map_or(bits & bit != 0, |v| matches!(v, "1" | "true"))
        };
        let (first_row, last_row, first_col, last_col) = (
            has("firstRow", 0x20),
            has("lastRow", 0x40),
            has("firstColumn", 0x80),
            has("lastColumn", 0x100),
        );
        let (hband, vband) = (!has("noHBand", 0x200), !has("noVBand", 0x400));
        let mut cols: Vec<f32> = n
            .child("tblGrid")
            .iter()
            .flat_map(|g| g.elements())
            .filter(|c| c.is("gridCol"))
            .map(|c| tw(c, "w").unwrap_or(0.).max(0.))
            .take(500)
            .collect();
        let rows: Vec<&Node> = table_rows(n);
        let mut t = Table {
            cols: vec![],
            rows: vec![],
            rtl: pr.flag("bidiVisual").unwrap_or(false),
            align: pr.val("jc").and_then(align).unwrap_or_default(),
            indent: pr.child("tblInd").and_then(|i| tw(i, "w")).unwrap_or(0.),
            pad: [pick(0, 0.), pick(1, 7.2), pick(2, 0.), pick(3, 7.2)],
            src: Some(xml(pr).into()),
            wrap: wrap.cloned(),
        };
        let count = rows.len();
        let mut widths: Vec<Vec<(usize, f32)>> = vec![];
        for (ri, row) in rows.into_iter().enumerate() {
            let trp = row.child("trPr");
            let mut cells = vec![];
            let mut wide = vec![];
            let skip = trp
                .and_then(|t| t.val("gridBefore"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(60);
            if skip > 0 {
                wide.push((skip, 0.));
                cells.push(Cell {
                    span: skip,
                    merge: VMerge::None,
                    blocks: vec![new_para(
                        self.doc.styles.fallback.latin.clone(),
                        PFmt::default(),
                    )],
                    shade: None,
                    borders: [NO_EDGE; 4],
                    valign: 0,
                    src: Some("before".into()),
                })
            }
            let tcs = row_cells(row);
            let nc = tcs.len();
            for (ci, tc) in tcs.into_iter().enumerate() {
                let tp = tc.child("tcPr").unwrap_or(&empty);
                let span = tp
                    .val("gridSpan")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 200);
                wide.push((span, tp.child("tcW").and_then(|w| tw(w, "w")).unwrap_or(0.)));
                let merge = match tp.child("vMerge").map(|v| v.attr("val")) {
                    None => VMerge::None,
                    Some(Some("restart")) => VMerge::Start,
                    _ => VMerge::Continue,
                };
                // Table style parts from the general to the specific.
                let mut part = Part {
                    p: style.p.clone(),
                    r: style.r.clone(),
                    ..Default::default()
                };
                let band_r = ri.wrapping_sub(first_row as usize) % 2;
                let band_c = ci.wrapping_sub(first_col as usize) % 2;
                let (fr, lr) = (
                    first_row && ri == 0,
                    last_row && ri + 1 == count && count > 1,
                );
                let (fc, lc) = (first_col && ci == 0, last_col && ci + 1 == nc && nc > 1);
                let which = [
                    ("wholeTable", true),
                    (["band1Vert", "band2Vert"][band_c], vband && !fc && !lc),
                    (["band1Horz", "band2Horz"][band_r], hband && !fr && !lr),
                    ("firstCol", fc),
                    ("lastCol", lc),
                    ("firstRow", fr),
                    ("lastRow", lr),
                    ("nwCell", fr && fc),
                    ("neCell", fr && lc),
                ];
                let mut b = [
                    borders.get(if ri == 0 { "top" } else { "insideH" }),
                    borders.get(if ci + 1 == nc { "end" } else { "insideV" }),
                    borders.get(if ri + 1 == count { "bottom" } else { "insideH" }),
                    borders.get(if ci == 0 { "start" } else { "insideV" }),
                ]
                .map(|e| e.copied().unwrap_or(NO_EDGE));
                let put = |b: &mut [Edge; 4], m: &HashMap<String, Edge>| {
                    for (i, k) in ["top", "end", "bottom", "start"].iter().enumerate() {
                        if let Some(e) = m.get(*k) {
                            b[i] = *e
                        }
                    }
                };
                for (k, yes) in which {
                    if let Some(x) = style.parts.get(k).filter(|_| yes) {
                        part.p = x.p.over(&part.p);
                        part.r = x.r.over(&part.r);
                        part.shade = x.shade.or(part.shade);
                        put(&mut b, &x.borders)
                    }
                }
                if let Some(x) = tp.child("tcBorders") {
                    put(&mut b, &self.edges(x))
                }
                let mut blocks = self.blocks(tc, Some(&part), deep + 1);
                let st = part.r.over(&self.doc.styles.fallback.r).style(false);
                ops::tidy(
                    &mut blocks,
                    Some(new_para(
                        st,
                        PFmt {
                            after: Some(0.),
                            ..Default::default()
                        },
                    )),
                );
                cells.push(Cell {
                    span,
                    merge,
                    blocks,
                    shade: self.shade(tp).unwrap_or(part.shade),
                    borders: b,
                    valign: match tp.val("vAlign") {
                        Some("center") => 1,
                        Some("bottom") => 2,
                        _ => 0,
                    },
                    src: (!tp.children.is_empty()).then(|| xml(tp).into()),
                })
            }
            if cells.is_empty() {
                continue;
            }
            let height = trp.and_then(|t| t.child("trHeight"));
            t.rows.push(Row {
                cells,
                height: height.and_then(|h| tw(h, "val")).unwrap_or(0.).max(0.),
                exact: height.and_then(|h| h.attr("hRule")) == Some("exact"),
                header: trp.and_then(|t| t.flag("tblHeader")).unwrap_or(false),
                src: trp.map(|t| xml(t).into()),
            });
            widths.push(wide)
        }
        if t.rows.is_empty() {
            return None;
        }
        // Every row must fill the same grid.
        let n = t
            .rows
            .iter()
            .map(|r| r.cells.iter().map(|c| c.span).sum::<usize>())
            .max()
            .unwrap_or(1)
            .max(cols.len());
        cols.resize(n, 0.);
        for w in &widths {
            let mut g = 0;
            for (s, v) in w {
                let have: f32 = cols[g..g + s].iter().sum();
                if have < 1. && *v > 0. {
                    cols[g..g + s].fill(v / *s as f32)
                }
                g += s
            }
        }
        if cols.iter().sum::<f32>() < 10. {
            cols.fill(600. / n as f32)
        }
        cols.iter_mut().for_each(|c| *c = c.max(4.));
        for r in &mut t.rows {
            let have: usize = r.cells.iter().map(|c| c.span).sum();
            if have < n {
                if let Some(c) = r.cells.last_mut() {
                    c.span += n - have
                }
            }
        }
        t.cols = cols;
        ops::normalize(&mut t);
        Some(t)
    }
}
fn table_rows(n: &Node) -> Vec<&Node> {
    n.elements()
        .flat_map(|c| match c.local() {
            "tr" => vec![c],
            "sdt" => c.child("sdtContent").map(table_rows).unwrap_or_default(),
            "ins" | "customXml" => table_rows(c),
            _ => vec![],
        })
        .collect()
}
fn row_cells(n: &Node) -> Vec<&Node> {
    n.elements()
        .flat_map(|c| match c.local() {
            "tc" => vec![c],
            "sdt" => c.child("sdtContent").map(row_cells).unwrap_or_default(),
            "customXml" => row_cells(c),
            _ => vec![],
        })
        .collect()
}
fn pad(n: Option<&Node>) -> [Option<f32>; 4] {
    let g = |a: &str, b: &str| {
        n.and_then(|n| n.child(a).or(n.child(b)))
            .and_then(|x| tw(x, "w"))
            .map(|v| v.clamp(0., 200.))
    };
    [
        g("top", "top"),
        g("end", "right"),
        g("bottom", "bottom"),
        g("start", "left"),
    ]
}
fn live_field(i: &str) -> Option<Obj> {
    match i.split_whitespace().next()? {
        "PAGE" => Some(Obj::PageNumber),
        "NUMPAGES" => Some(Obj::PageCount),
        _ => None,
    }
}
fn hyperlink(i: &str) -> Option<Arc<str>> {
    let q: Vec<&str> = i.split('"').collect();
    let t = q.get(1)?;
    let local = q[0].contains("\\l");
    safe_href(&if local { format!("#{t}") } else { (*t).into() }).map(Into::into)
}
pub const FLD_SEP: &str = "<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>";
pub const FLD_END: &str = "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
