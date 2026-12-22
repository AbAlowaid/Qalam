//! The document model to `.docx`. An imported package keeps every part this module does not own.
use super::*;
use crate::model::*;
use std::{collections::HashMap, fmt::Write as _, sync::Arc};
use warraq_ooxml::{el, escape, parse, relative, rels_path, Content, Node, Package};
use warraq_ui::{
    text::{Align, Style},
    theme::*,
};
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS: [(&str, &str); 5] = [
    ("xmlns:w", W),
    ("xmlns:r", R),
    (
        "xmlns:wp",
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
    ),
    (
        "xmlns:a",
        "http://schemas.openxmlformats.org/drawingml/2006/main",
    ),
    (
        "xmlns:pic",
        "http://schemas.openxmlformats.org/drawingml/2006/picture",
    ),
];
// Child order the schema requires.
const PPR: &str = "pStyle keepNext keepLines pageBreakBefore framePr widowControl numPr suppressLineNumbers pBdr shd tabs suppressAutoHyphens kinsoku wordWrap overflowPunct topLinePunct autoSpaceDE autoSpaceDN bidi adjustRightInd snapToGrid spacing ind contextualSpacing mirrorIndents suppressOverlap jc textDirection textAlignment textboxTightWrap outlineLvl divId cnfStyle rPr sectPr pPrChange";
const RPR: &str = "rStyle rFonts b bCs i iCs caps smallCaps strike dstrike outline shadow emboss imprint noProof snapToGrid vanish webHidden color spacing w kern position sz szCs highlight u effect bdr shd fitText vertAlign rtl cs em lang eastAsianLayout specVanish oMath";
const TCPR: &str = "cnfStyle tcW gridSpan hMerge vMerge tcBorders shd noWrap tcMar textDirection tcFitText vAlign hideMark";
const TBLPR: &str = "tblStyle tblpPr tblOverlap bidiVisual tblStyleRowBandSize tblStyleColBandSize tblW jc tblCellSpacing tblInd tblBorders shd tblLayout tblCellMar tblLook tblCaption tblDescription";
const SECT: &str = "headerReference footerReference footnotePr endnotePr type pgSz pgMar paperSrc pgBorders lnNumType pgNumType cols formProt vAlign noEndnote titlePg textDirection bidi rtlGutter docGrid printerSettings sectPrChange";
const TRPR: &str = "cnfStyle divId gridBefore gridAfter wBefore wAfter cantSplit trHeight tblHeader tblCellSpacing jc hidden ins del trPrChange";
fn sort(n: &mut Node, order: &str) {
    let rank = |c: &Content| match c {
        Content::Node(n) => order
            .split(' ')
            .position(|k| k == n.local())
            .unwrap_or(usize::MAX),
        _ => usize::MAX,
    };
    n.children.sort_by_key(rank)
}
fn drop_child(n: &mut Node, names: &[&str]) {
    n.children
        .retain(|c| !matches!(c, Content::Node(n) if names.contains(&n.local())))
}
fn put(n: &mut Node, c: Node) {
    drop_child(n, &[c.name.clone().rsplit(':').next().unwrap_or("")]);
    n.push(c)
}
fn val(name: &str, v: impl std::fmt::Display) -> Node {
    el(name).with("w:val", v)
}
fn flag(name: &str, on: bool) -> Node {
    if on {
        el(name)
    } else {
        val(name, 0)
    }
}
fn twips(v: f32) -> i32 {
    (v / TW).round() as i32
}
fn emu(v: f32) -> i64 {
    (v / EMU).round() as i64
}
fn jc(a: Align) -> &'static str {
    match a {
        Align::Start | Align::Left => "left",
        Align::Center => "center",
        Align::End | Align::Right => "right",
        Align::Justify => "both",
    }
}
fn frag(xml: &str) -> Vec<Node> {
    // Fragments use the prefixes of the part they came from; the parser does not need declarations.
    parse(format!("<x>{xml}</x>").as_bytes())
        .map(|n| n.elements().cloned().collect())
        .unwrap_or_default()
}
fn first(xml: &str) -> Option<Node> {
    parse(xml.as_bytes()).ok()
}
fn write_edge(name: &str, e: &Edge) -> Node {
    if e.kind == LineKind::None {
        return val(name, "nil");
    }
    val(
        name,
        match e.kind {
            LineKind::Dashed => "dashed",
            LineKind::Dotted => "dotted",
            LineKind::Double => "double",
            _ => "single",
        },
    )
    .with("w:sz", (e.w / PT * 8.).round().clamp(2., 96.) as i32)
    .with("w:space", 0)
    .with(
        "w:color",
        if e.color == Color::BLACK {
            "auto".into()
        } else {
            e.color.hex()
        },
    )
}
fn shd(c: Option<Color>) -> Node {
    val("w:shd", "clear")
        .with("w:color", "auto")
        .with("w:fill", c.map_or("auto".into(), |c| c.hex()))
}
struct Out<'a> {
    d: &'a Doc,
    pkg: Package,
    /// Source markup can be reused.
    source: bool,
    part: Arc<str>,
    rels: Node,
    media: HashMap<usize, String>,
    shape: u32,
    note: bool,
}
pub fn write(d: &Doc) -> Result<Vec<u8>, String> {
    let source = d.pkg.is_some();
    let mut o = Out {
        d,
        pkg: d.pkg.as_deref().cloned().unwrap_or_default(),
        source,
        part: d.main.clone(),
        rels: el("Relationships"),
        media: HashMap::new(),
        shape: 4000,
        note: false,
    };
    if !source {
        o.scaffold()
    }
    o.enter(&d.main);
    if !source {
        for (k, t) in [("styles", "styles.xml"), ("settings", "settings.xml")] {
            o.rel(k, t, false);
        }
    }
    let ids = o.headers();
    // Headers used other relationships; come back to the main part.
    o.enter(&d.main);
    for (k, path) in &ids {
        if !o.has_rel(path) {
            let kind = if o.head_kind(*k) { "header" } else { "footer" };
            let t = relative(&d.main, path);
            o.rel(kind, &t, false);
        }
    }
    let refs: HashMap<u32, String> = ids
        .iter()
        .filter_map(|(k, p)| Some((*k, o.rel_id(p)?)))
        .collect();
    let mut x = String::new();
    let old = o.pkg.xml(&d.main);
    let (open, close) = o.root(old.as_ref(), "w:document");
    x.push_str(&open);
    if let Some(b) = old.as_ref().and_then(|r| r.child("background")) {
        b.write(&mut x)
    }
    x.push_str("<w:body>");
    o.blocks(&d.body, &refs, &mut x);
    o.section(&d.section, &refs).write(&mut x);
    x.push_str("</w:body>");
    x.push_str(&close);
    let main = d.main.to_string();
    o.numbering();
    o.styles();
    o.leave();
    o.footnotes();
    if d.even_odd {
        o.even_odd()
    }
    o.pkg.set(&main, balance(&x));
    o.pkg.write()
}
impl Out<'_> {
    fn scaffold(&mut self) {
        self.pkg.set("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#);
        self.pkg.set("_rels/.rels", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>"#));
        self.pkg.set("word/settings.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W}"><w:defaultTabStop w:val="720"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#));
    }
    // ---- relationships and content types ----
    fn enter(&mut self, part: &str) {
        self.leave();
        self.part = part.into();
        self.rels = self
            .pkg
            .xml(&rels_path(part))
            .unwrap_or_else(|| el("Relationships"));
        if self.rels.attr("xmlns").is_none() {
            self.rels.set(
                "xmlns",
                "http://schemas.openxmlformats.org/package/2006/relationships",
            )
        }
    }
    fn leave(&mut self) {
        if !self.rels.children.is_empty() {
            self.pkg.set(&rels_path(&self.part), self.rels.document())
        }
    }
    fn rel(&mut self, kind: &str, target: &str, external: bool) -> String {
        if let Some(n) = self.rels.elements().find(|n| {
            n.attr("Target") == Some(target)
                && n.attr("Type")
                    .is_some_and(|t| t.ends_with(&format!("/{kind}")))
        }) {
            return n.attr("Id").unwrap_or("").into();
        }
        let id = (1..)
            .map(|i| format!("rId{i}"))
            .find(|i| !self.rels.elements().any(|n| n.attr("Id") == Some(i)))
            .unwrap();
        let mut n = el("Relationship")
            .with("Id", &id)
            .with("Type", format!("{R}/{kind}"))
            .with("Target", target);
        if external {
            n.set("TargetMode", "External")
        }
        self.rels.push(n);
        id
    }
    fn rel_id(&self, path: &str) -> Option<String> {
        let dir = self.part.rsplit_once('/').map_or("", |p| p.0);
        self.rels
            .elements()
            .find(|n| {
                n.attr("TargetMode") != Some("External")
                    && warraq_ooxml::resolve(dir, n.attr("Target").unwrap_or("")) == path
            })
            .and_then(|n| n.attr("Id"))
            .map(Into::into)
    }
    fn has_rel(&self, path: &str) -> bool {
        self.rel_id(path).is_some()
    }
    fn content_type(&mut self, path: &str, kind: &str) {
        let Some(mut x) = self.pkg.xml("[Content_Types].xml") else {
            return;
        };
        let name = format!("/{path}");
        if !x.elements().any(|n| n.attr("PartName") == Some(&name)) {
            x.push(el("Override").with("PartName", name).with(
                "ContentType",
                format!(
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"
                ),
            ));
            self.pkg.set("[Content_Types].xml", x.document())
        }
    }
    fn free_part(&self, stem: &str, ext: &str) -> String {
        let dir = self.d.main.rsplit_once('/').map_or("word", |p| p.0);
        (1..)
            .map(|i| format!("{dir}/{stem}{i}.{ext}"))
            .find(|p| !self.pkg.parts.contains_key(p))
            .unwrap()
    }
    fn image(&mut self, p: &Picture) -> String {
        let key = Arc::as_ptr(&p.data) as usize;
        let path = match self.media.get(&key) {
            Some(p) => p.clone(),
            None => {
                let path = self.free_part("media/image", p.ext);
                self.pkg.set(&path, p.data.as_ref().clone());
                if let Some(mut x) = self.pkg.xml("[Content_Types].xml") {
                    let has = x.elements().any(|n| {
                        n.is("Default")
                            && n.attr("Extension")
                                .is_some_and(|e| e.eq_ignore_ascii_case(p.ext))
                    });
                    if !has {
                        let d = el("Default")
                            .with("Extension", p.ext)
                            .with("ContentType", format!("image/{}", p.ext));
                        x.children.insert(0, Content::Node(d));
                        self.pkg.set("[Content_Types].xml", x.document())
                    }
                }
                self.media.insert(key, path.clone());
                path
            }
        };
        let t = relative(&self.part, &path);
        self.rel("image", &t, false)
    }
    /// Opening and closing tags of a part, with every namespace of the original.
    fn root(&self, old: Option<&Node>, name: &str) -> (String, String) {
        let mut n = el(old.map_or(name, |o| &o.name));
        if let Some(o) = old {
            n.attrs = o.attrs.clone()
        }
        for (k, v) in NS {
            if n.attr(k).is_none() {
                n.set(k, v)
            }
        }
        let mut s =
            String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n");
        n.write(&mut s);
        s.truncate(s.len() - 2);
        s.push('>');
        (s, format!("</{}>", n.name))
    }
    // ---- blocks ----
    fn blocks(&mut self, b: &[Block], refs: &HashMap<u32, String>, x: &mut String) {
        let wrap = |b: &Block| {
            match b {
                Block::Para(p) => p.fmt.wrap.clone(),
                Block::Table(t) => t.wrap.clone(),
                Block::Raw(_) => None,
            }
            .filter(|_| self.source)
        };
        let wraps: Vec<_> = b.iter().map(wrap).collect();
        let mut open: Option<Arc<Wrap>> = None;
        for (b, w) in b.iter().zip(wraps) {
            let same = match (&open, &w) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if !same {
                if open.is_some() {
                    x.push_str("</w:sdtContent></w:sdt>")
                }
                if let Some(w) = &w {
                    let _ = write!(x, "<w:sdt>{}<w:sdtContent>", w.xml);
                }
                open = w
            }
            match b {
                Block::Para(p) => self.para(p, refs, x),
                Block::Table(t) => self.table(t, refs, x),
                Block::Raw(r) => {
                    if self.source {
                        x.push_str(&r.xml)
                    }
                }
            }
        }
        if open.is_some() {
            x.push_str("</w:sdtContent></w:sdt>")
        }
    }
    fn para(&mut self, p: &Para, refs: &HashMap<u32, String>, x: &mut String) {
        if let Some(s) = p.fmt.src.as_ref().filter(|_| self.source) {
            if para_hash(p) == s.hash {
                x.push_str(&s.xml);
                return;
            }
        }
        x.push_str("<w:p>");
        let ppr = self.ppr(p, refs);
        if !ppr.children.is_empty() {
            ppr.write(x)
        }
        let mut link: Option<Arc<str>> = None;
        for (r, s) in p.runs_in(0..p.len()) {
            let text = &p.text[r];
            let next = s.link.clone();
            if next != link {
                if link.is_some() {
                    x.push_str("</w:hyperlink>")
                }
                if let Some(l) = &next {
                    x.push_str("<w:hyperlink ");
                    if let Some(a) = l.strip_prefix('#') {
                        x.push_str("w:anchor=\"");
                        escape(a, x, true)
                    } else {
                        let id = self.rel("hyperlink", l, true);
                        let _ = write!(x, "r:id=\"{id}");
                    }
                    x.push_str("\" w:history=\"1\">")
                }
                link = next
            }
            self.run(p, s, text, x)
        }
        if link.is_some() {
            x.push_str("</w:hyperlink>")
        }
        x.push_str("</w:p>")
    }
    fn ppr(&mut self, p: &Para, refs: &HashMap<u32, String>) -> Node {
        let f = &p.fmt;
        let mut n = f
            .src
            .as_ref()
            .filter(|_| self.source)
            .and_then(|s| first(&s.xml))
            .and_then(|n| n.child("pPr").cloned())
            .unwrap_or_else(|| el("w:pPr"));
        drop_child(
            &mut n,
            &[
                "pStyle",
                "keepNext",
                "keepLines",
                "pageBreakBefore",
                "widowControl",
                "numPr",
                "shd",
                "tabs",
                "bidi",
                "spacing",
                "ind",
                "contextualSpacing",
                "jc",
                "outlineLvl",
                "sectPr",
                "rPr",
            ],
        );
        if f.borders.is_none() {
            drop_child(&mut n, &["pBdr"])
        }
        self.pfmt(f, &mut n);
        let rtl = self.d.rtl_of(p);
        let style = self.d.styles.get(f.style_id());
        if rtl != style.p.rtl.unwrap_or(false) {
            n.push(flag("w:bidi", rtl))
        }
        let mut last = p.runs.last().unwrap().1.clone();
        last.link = None;
        if !matches!(
            self.d.obj(last.object).map(|o| &**o),
            None | Some(Obj::Ext { .. })
        ) {
            last = self.d.styles.base(f.style_id(), rtl).clone()
        }
        let r = self.rpr(&last, f.style_id(), rtl, p.is_empty());
        if !r.children.is_empty() {
            n.push(r)
        }
        if let Some(s) = &f.section {
            n.push(self.section(s, refs))
        }
        sort(&mut n, PPR);
        n
    }
    fn pfmt(&self, f: &PFmt, n: &mut Node) {
        if let Some(s) = &f.style {
            n.push(val("w:pStyle", s))
        }
        for (k, v) in [
            ("w:keepNext", f.keep_next),
            ("w:keepLines", f.keep_lines),
            ("w:pageBreakBefore", f.break_before),
            ("w:widowControl", f.widow),
            ("w:contextualSpacing", f.contextual),
        ] {
            if let Some(v) = v {
                n.push(flag(k, v))
            }
        }
        if let Some(l) = f.list {
            n.push(
                el("w:numPr")
                    .nest(val("w:ilvl", l.lvl))
                    .nest(val("w:numId", l.num)),
            )
        }
        if let Some(c) = f.shade {
            n.push(shd(c))
        }
        if let Some(b) = f.borders.as_ref().filter(|_| n.child("pBdr").is_none()) {
            let mut x = el("w:pBdr");
            for (k, i) in [("w:top", 0), ("w:left", 3), ("w:bottom", 2), ("w:right", 1)] {
                if b[i].kind != LineKind::None {
                    x.push(write_edge(k, &b[i]))
                }
            }
            n.push(x)
        }
        if let Some(t) = f.tabs.as_ref().filter(|t| !t.is_empty()) {
            let mut x = el("w:tabs");
            for t in t.iter() {
                let mut e = val(
                    "w:tab",
                    match t.kind {
                        TabKind::Start => "left",
                        TabKind::Center => "center",
                        TabKind::End => "right",
                    },
                );
                match t.leader {
                    '.' => e.set("w:leader", "dot"),
                    '-' => e.set("w:leader", "hyphen"),
                    '_' => e.set("w:leader", "underscore"),
                    _ => {}
                }
                x.push(e.with("w:pos", twips(t.at)))
            }
            n.push(x)
        }
        let mut s = el("w:spacing");
        if let Some(v) = f.before {
            s.set("w:before", twips(v.max(0.)))
        }
        if let Some(v) = f.after {
            s.set("w:after", twips(v.max(0.)))
        }
        if let Some(l) = f.line {
            let (v, r) = match l {
                Spacing::Times(k) => ((k * 240.).round() as i32, "auto"),
                Spacing::Exact(h) => (twips(h), "exact"),
                Spacing::AtLeast(h) => (twips(h), "atLeast"),
            };
            s.set("w:line", v);
            s.set("w:lineRule", r)
        }
        if !s.attrs.is_empty() {
            n.push(s)
        }
        let mut i = el("w:ind");
        if let Some(v) = f.start {
            i.set("w:left", twips(v))
        }
        if let Some(v) = f.end {
            i.set("w:right", twips(v))
        }
        match f.first {
            Some(v) if v < 0. => i.set("w:hanging", twips(-v)),
            Some(v) => i.set("w:firstLine", twips(v)),
            None => {}
        }
        if !i.attrs.is_empty() {
            n.push(i)
        }
        if let Some(a) = f.align {
            n.push(val("w:jc", jc(a)))
        }
        if let Some(o) = f.outline {
            n.push(val("w:outlineLvl", o))
        }
    }
    /// Run properties that differ from the paragraph style.
    fn rpr(&self, s: &Style, style: &str, cs: bool, rtl: bool) -> Node {
        let mut n = el("w:rPr");
        let mut base = self.d.styles.base(style, cs).clone();
        if let Some(Obj::Ext { rpr, .. }) = self.d.obj(s.object).map(|o| &**o) {
            for c in frag(rpr) {
                if c.is("rStyle") {
                    let id = c.attr("val").unwrap_or("").to_owned();
                    if !self.d.styles.has(&id) {
                        continue;
                    }
                    base = self
                        .d
                        .styles
                        .get(&id)
                        .r
                        .over(&self.d.styles.get(style).r)
                        .style(cs)
                }
                n.push(c)
            }
        }
        if s.family != base.family {
            n.push(
                el("w:rFonts")
                    .with("w:ascii", &s.family)
                    .with("w:hAnsi", &s.family)
                    .with("w:cs", &s.family),
            )
        }
        let bold = s.weight >= 600;
        if bold != (base.weight >= 600) {
            n.push(flag("w:b", bold));
            n.push(flag("w:bCs", bold))
        }
        if s.italic != base.italic {
            n.push(flag("w:i", s.italic));
            n.push(flag("w:iCs", s.italic))
        }
        if s.strike != base.strike {
            n.push(flag("w:strike", s.strike))
        }
        if s.underline != base.underline && n.child("u").is_none() {
            n.push(val("w:u", if s.underline { "single" } else { "none" }))
        } else if !s.underline {
            drop_child(&mut n, &["u"])
        }
        if s.color != base.color {
            n.push(val("w:color", s.color.map_or("auto".into(), |c| c.hex())))
        }
        if (s.size - base.size).abs() > 0.01 {
            let v = (s.size / PT * 2.).round() as i32;
            n.push(val("w:sz", v));
            n.push(val("w:szCs", v))
        }
        if s.highlight != base.highlight {
            match s.highlight {
                None => n.push(val("w:highlight", "none")),
                Some(c) => match HIGHLIGHTS.iter().find(|h| h.1 == c.to_rgb()) {
                    Some(h) => n.push(val("w:highlight", h.0)),
                    None => n.push(shd(Some(c))),
                },
            }
        }
        if s.script != base.script {
            n.push(val(
                "w:vertAlign",
                match s.script {
                    0 => "baseline",
                    1.. => "superscript",
                    _ => "subscript",
                },
            ))
        }
        if (s.spacing - base.spacing).abs() > 0.01 {
            n.push(val("w:spacing", twips(s.spacing)))
        }
        if rtl && cs {
            n.push(el("w:rtl"))
        }
        sort(&mut n, RPR);
        n
    }
    fn run(&mut self, p: &Para, s: &Style, text: &str, x: &mut String) {
        let rtl = self.d.rtl_of(p);
        let style = p.fmt.style_id();
        let change = match self.d.obj(s.object).map(|o| &**o) {
            Some(Obj::Ext {
                change: Some((c, a)),
                ..
            }) => Some((c.clone(), a.clone())),
            _ => None,
        };
        let tag = match &change {
            Some((Change::Insert, _)) => "w:ins",
            _ => "w:del",
        };
        if let Some((_, a)) = &change {
            let _ = write!(x, "<{tag}{a}>");
        }
        let t = if matches!(change, Some((Change::Delete, _))) {
            "w:delText"
        } else {
            "w:t"
        };
        let mut at = 0;
        if text.starts_with(OBJ) {
            for _ in text.chars() {
                self.object(p, s, style, rtl, x)
            }
        } else {
            for (n, cs) in split_scripts(text, rtl) {
                let part = &text[at..at + n];
                at += n;
                x.push_str("<w:r>");
                let r = self.rpr(s, style, cs, true);
                if !r.children.is_empty() {
                    r.write(x)
                }
                let mut from = 0;
                let flush = |a: usize, b: usize, x: &mut String| {
                    if a < b {
                        let _ = write!(x, "<{t} xml:space=\"preserve\">");
                        escape(&part[a..b], x, false);
                        let _ = write!(x, "</{t}>");
                    }
                };
                for (i, c) in part.char_indices() {
                    let k = match c {
                        '\t' => "<w:tab/>",
                        PAGE_BREAK => "<w:br w:type=\"page\"/>",
                        LINE_BREAK => "<w:br/>",
                        '\u{2011}' => "<w:noBreakHyphen/>",
                        '\u{ad}' => "<w:softHyphen/>",
                        _ => continue,
                    };
                    flush(from, i, x);
                    x.push_str(k);
                    from = i + c.len_utf8()
                }
                flush(from, part.len(), x);
                x.push_str("</w:r>")
            }
        }
        if change.is_some() {
            let _ = write!(x, "</{tag}>");
        }
    }
    fn object(&mut self, p: &Para, s: &Style, style: &str, rtl: bool, x: &mut String) {
        let Some(o) = self.d.obj(s.object).cloned() else {
            return;
        };
        let mut plain = s.clone();
        plain.object = 0;
        let mut r = String::new();
        let rn = self.rpr(&plain, style, rtl, true);
        if !rn.children.is_empty() {
            rn.write(&mut r)
        }
        match &*o {
            Obj::Mark { xml, .. } => {
                if self.source || !xml.contains("r:id") {
                    x.push_str(xml)
                }
            }
            Obj::Raw {
                xml, part, text, ..
            } => {
                if self.source && *part == self.part {
                    x.push_str(xml)
                } else {
                    let _ = write!(x, "<w:r>{r}<w:t xml:space=\"preserve\">");
                    escape(&text.replace('\n', " "), x, false);
                    x.push_str("</w:t></w:r>")
                }
            }
            Obj::PageNumber | Obj::PageCount => {
                let k = if matches!(*o, Obj::PageNumber) {
                    "PAGE"
                } else {
                    "NUMPAGES"
                };
                let _ = write!(x, "<w:r>{r}<w:fldChar w:fldCharType=\"begin\"/></w:r><w:r>{r}<w:instrText xml:space=\"preserve\"> {k} </w:instrText></w:r><w:r>{r}<w:fldChar w:fldCharType=\"separate\"/></w:r><w:r>{r}<w:t>1</w:t></w:r><w:r>{r}<w:fldChar w:fldCharType=\"end\"/></w:r>");
            }
            Obj::Footnote(id) => {
                let up = if s.script == 0 {
                    r.replace("</w:rPr>", "<w:vertAlign w:val=\"superscript\"/></w:rPr>")
                } else {
                    r
                };
                let up = if up.is_empty() {
                    "<w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr>".into()
                } else if let Some(i) = up
                    .find("<w:rtl/><w:vertAlign")
                    .filter(|_| up.ends_with("</w:rPr>"))
                {
                    let mut u = up.clone();
                    u.replace_range(i..i + 8, "");
                    u
                } else {
                    up
                };
                let _ = if self.note {
                    write!(x, "<w:r>{up}<w:footnoteRef/></w:r>")
                } else {
                    write!(x, "<w:r>{up}<w:footnoteReference w:id=\"{id}\"/></w:r>")
                };
            }
            Obj::Picture(pic) => match &pic.xml {
                Some((xml, part)) if self.source && *part == self.part => x.push_str(xml),
                _ => {
                    let _ = write!(x, "<w:r>{r}");
                    self.picture(pic, x);
                    x.push_str("</w:r>")
                }
            },
            Obj::Ext { .. } => {
                let _ = p;
            }
        }
    }
    fn picture(&mut self, p: &Picture, x: &mut String) {
        let id = self.image(p);
        self.shape += 1;
        let n = self.shape;
        let (w, h) = (emu(p.w), emu(p.h));
        let mut alt = String::new();
        escape(&p.alt, &mut alt, true);
        let crop = if p.crop == [0.; 4] {
            String::new()
        } else {
            let c = p.crop.map(|v| (v * 1e5).round() as i32);
            format!(
                "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
                c[0], c[1], c[2], c[3]
            )
        };
        let rot = if p.rot == 0. {
            String::new()
        } else {
            format!(" rot=\"{}\"", (p.rot * 60000.) as i64)
        };
        let g = format!("<wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Picture {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{id}\"/>{crop}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm{rot}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>");
        if p.wrap == ImgWrap::Inline {
            let _ = write!(x, "<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/>{g}</wp:inline></w:drawing>");
            return;
        }
        let axis = |name: &str, a: (Anchor, Place), text: &str, ends: (&str, &str)| {
            let from = match a.0 {
                Anchor::Page => "page",
                Anchor::Margin => "margin",
                Anchor::Text => text,
            };
            let v = match a.1 {
                Place::At(v) => format!("<wp:posOffset>{}</wp:posOffset>", emu(v)),
                Place::Start => format!("<wp:align>{}</wp:align>", ends.0),
                Place::Center => "<wp:align>center</wp:align>".into(),
                Place::End => format!("<wp:align>{}</wp:align>", ends.1),
            };
            format!("<wp:{name} relativeFrom=\"{from}\">{v}</wp:{name}>")
        };
        let wrap = match p.wrap {
            ImgWrap::Square => "<wp:wrapSquare wrapText=\"bothSides\"/>",
            ImgWrap::TopBottom => "<wp:wrapTopAndBottom/>",
            _ => "<wp:wrapNone/>",
        };
        let _ = write!(
            x,
            "<w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{n}\" behindDoc=\"{}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>{}{}<wp:extent cx=\"{w}\" cy=\"{h}\"/>{wrap}{g}</wp:anchor></w:drawing>",
            (p.wrap == ImgWrap::Behind) as u8,
            axis("positionH", p.x, "column", ("left", "right")),
            axis("positionV", p.y, "paragraph", ("top", "bottom")),
        );
    }
    fn table(&mut self, t: &Table, refs: &HashMap<u32, String>, x: &mut String) {
        x.push_str("<w:tbl>");
        let total: f32 = t.cols.iter().sum();
        let old = t
            .src
            .as_ref()
            .filter(|_| self.source)
            .and_then(|s| first(s));
        let fresh = old.is_none();
        let mut n = old.unwrap_or_else(|| el("w:tblPr"));
        drop_child(&mut n, &["bidiVisual", "jc", "tblInd"]);
        if t.rtl {
            n.push(el("w:bidiVisual"))
        }
        if t.align != Align::Start {
            n.push(val("w:jc", jc(t.align)))
        }
        if t.indent != 0. {
            n.push(
                el("w:tblInd")
                    .with("w:w", twips(t.indent))
                    .with("w:type", "dxa"),
            )
        }
        let width = el("w:tblW").with("w:w", twips(total)).with("w:type", "dxa");
        if fresh || n.path(&["tblW"]).and_then(|w| w.attr("type")) == Some("dxa") {
            put(&mut n, width)
        }
        let pads = fresh || n.child("edited").is_some();
        drop_child(&mut n, &["edited"]);
        if fresh {
            n.push(val("w:tblLayout", "").with("w:type", "fixed"));
            if let Some(l) = n.child_mut("tblLayout") {
                l.attrs.retain(|a| a.0 != "w:val")
            }
            n.push(
                val("w:tblLook", "0000")
                    .with("w:firstRow", 0)
                    .with("w:lastRow", 0)
                    .with("w:firstColumn", 0)
                    .with("w:lastColumn", 0)
                    .with("w:noHBand", 1)
                    .with("w:noVBand", 1),
            )
        }
        if pads {
            let side = |k: &str, v: f32| el(k).with("w:w", twips(v)).with("w:type", "dxa");
            put(
                &mut n,
                el("w:tblCellMar")
                    .nest(side("w:top", t.pad[0]))
                    .nest(side("w:left", t.pad[3]))
                    .nest(side("w:bottom", t.pad[2]))
                    .nest(side("w:right", t.pad[1])),
            )
        }
        sort(&mut n, TBLPR);
        n.write(x);
        x.push_str("<w:tblGrid>");
        for c in &t.cols {
            let _ = write!(x, "<w:gridCol w:w=\"{}\"/>", twips(*c).max(1));
        }
        x.push_str("</w:tblGrid>");
        for row in &t.rows {
            x.push_str("<w:tr>");
            let mut tr = row
                .src
                .as_ref()
                .filter(|_| self.source)
                .and_then(|s| first(s))
                .unwrap_or_else(|| el("w:trPr"));
            drop_child(&mut tr, &["trHeight", "tblHeader", "gridBefore", "wBefore"]);
            let mut cells = &row.cells[..];
            if let Some(b) = cells.first().filter(|c| c.src.as_deref() == Some("before")) {
                tr.push(val("w:gridBefore", b.span));
                cells = &cells[1..]
            }
            if row.height > 0. {
                let mut h = val("w:trHeight", twips(row.height));
                if row.exact {
                    h.set("w:hRule", "exact")
                }
                tr.push(h)
            }
            if row.header {
                tr.push(el("w:tblHeader"))
            }
            if !tr.children.is_empty() {
                sort(&mut tr, TRPR);
                tr.write(x)
            }
            let mut g = if cells.len() < row.cells.len() {
                row.cells[0].span
            } else {
                0
            };
            for c in cells {
                let w: f32 = t.cols[g.min(t.cols.len())..(g + c.span).min(t.cols.len())]
                    .iter()
                    .sum();
                g += c.span;
                let kept = c
                    .src
                    .as_ref()
                    .filter(|_| self.source)
                    .and_then(|s| first(s));
                let known = kept.as_ref().is_some_and(|n| n.child("edited").is_none());
                let mut n = kept.unwrap_or_else(|| el("w:tcPr"));
                if !known {
                    drop_child(&mut n, &["edited", "tcBorders", "shd", "vAlign"])
                }
                drop_child(&mut n, &["gridSpan", "vMerge", "hMerge"]);
                put(
                    &mut n,
                    el("w:tcW").with("w:w", twips(w)).with("w:type", "dxa"),
                );
                if c.span > 1 {
                    n.push(val("w:gridSpan", c.span))
                }
                match c.merge {
                    VMerge::Start => n.push(val("w:vMerge", "restart")),
                    VMerge::Continue => n.push(el("w:vMerge")),
                    VMerge::None => {}
                }
                if !known {
                    let mut b = el("w:tcBorders");
                    // Cells of a mirrored table name their sides physically.
                    let (l, r) = (3, 1);
                    b.push(write_edge("w:top", &c.borders[0]));
                    b.push(write_edge("w:left", &c.borders[l]));
                    b.push(write_edge("w:bottom", &c.borders[2]));
                    b.push(write_edge("w:right", &c.borders[r]));
                    n.push(b);
                    if c.shade.is_some() || t.src.is_some() {
                        n.push(shd(c.shade))
                    }
                    if c.valign > 0 {
                        n.push(val(
                            "w:vAlign",
                            ["top", "center", "bottom"][c.valign as usize % 3],
                        ))
                    }
                }
                sort(&mut n, TCPR);
                x.push_str("<w:tc>");
                n.write(x);
                self.blocks(&c.blocks, refs, x);
                if !matches!(c.blocks.last(), Some(Block::Para(_))) {
                    x.push_str("<w:p/>")
                }
                x.push_str("</w:tc>")
            }
            x.push_str("</w:tr>")
        }
        x.push_str("</w:tbl>")
    }
    fn section(&self, s: &Section, refs: &HashMap<u32, String>) -> Node {
        let mut n = s
            .xml
            .as_ref()
            .filter(|_| self.source)
            .and_then(|x| first(x))
            .unwrap_or_else(|| el("w:sectPr"));
        let gutter = n
            .path(&["pgMar"])
            .and_then(|m| m.num("gutter"))
            .unwrap_or(0.)
            .max(0.) as f32
            / 15.;
        drop_child(
            &mut n,
            &[
                "headerReference",
                "footerReference",
                "type",
                "pgSz",
                "titlePg",
                "bidi",
                "pgNumType",
            ],
        );
        for (v, name) in [
            (s.header, "w:headerReference"),
            (s.footer, "w:footerReference"),
        ] {
            for (i, k) in ["default", "first", "even"].iter().enumerate() {
                if let Some(id) = v[i].and_then(|i| refs.get(&i)) {
                    n.push(el(name).with("w:type", k).with("r:id", id))
                }
            }
        }
        let kind = match s.kind {
            SectionBreak::NextPage => "nextPage",
            SectionBreak::Continuous => "continuous",
            SectionBreak::Even => "evenPage",
            SectionBreak::Odd => "oddPage",
        };
        n.push(val("w:type", kind));
        let mut sz = el("w:pgSz").with("w:w", twips(s.w)).with("w:h", twips(s.h));
        if s.w > s.h {
            sz.set("w:orient", "landscape")
        }
        n.push(sz);
        let m = el("w:pgMar")
            .with("w:top", twips(s.margin[0]))
            .with("w:right", twips(s.margin[1]))
            .with("w:bottom", twips(s.margin[2]))
            .with("w:left", twips((s.margin[3] - gutter).max(0.)))
            .with("w:header", twips(s.header_at))
            .with("w:footer", twips(s.footer_at))
            .with("w:gutter", twips(gutter));
        put(&mut n, m);
        if s.page_start.is_some() || s.page_fmt.is_some() {
            let mut p = el("w:pgNumType");
            if let Some(f) = &s.page_fmt {
                p.set("w:fmt", f)
            }
            if let Some(v) = s.page_start {
                p.set("w:start", v)
            }
            n.push(p)
        }
        let mut c = n.child("cols").cloned().unwrap_or_else(|| el("w:cols"));
        if s.cols > 1 || c.attr("num").is_some() {
            c.set("w:num", s.cols)
        }
        c.set("w:space", twips(s.gap));
        put(&mut n, c);
        if s.first {
            n.push(el("w:titlePg"))
        }
        if s.rtl {
            n.push(el("w:bidi"))
        }
        sort(&mut n, SECT);
        n
    }
    // ---- other parts ----
    fn head_kind(&self, id: u32) -> bool {
        self.d
            .sections()
            .iter()
            .any(|s| s.1.header.contains(&Some(id)))
    }
    /// Writes edited headers and footers and returns the package path of each one in use.
    fn headers(&mut self) -> HashMap<u32, String> {
        let mut out = HashMap::new();
        let secs = self.d.sections();
        for i in 0..self.d.hf.len() as u32 {
            let used = secs
                .iter()
                .any(|s| s.1.header.contains(&Some(i)) || s.1.footer.contains(&Some(i)));
            if !used {
                continue;
            }
            let h = self.d.hf[i as usize].clone();
            let head = self.head_kind(i);
            let path = match h.path.as_ref().filter(|_| self.source) {
                Some(p) => p.to_string(),
                None => self.free_part(if head { "header" } else { "footer" }, "xml"),
            };
            if h.edited || h.path.is_none() || !self.source {
                self.enter(&path);
                let old = self.pkg.xml(&path);
                let (open, close) = self.root(old.as_ref(), if head { "w:hdr" } else { "w:ftr" });
                let mut x = open;
                self.blocks(&h.blocks, &HashMap::new(), &mut x);
                x.push_str(&close);
                self.pkg.set(&path, balance(&x));
                self.content_type(&path, if head { "header" } else { "footer" })
            }
            out.insert(i, path);
        }
        out
    }
    fn footnotes(&mut self) {
        let d = self.d;
        if d.notes.is_empty() || (self.source && !d.notes_edited) {
            return;
        }
        self.enter(&d.main);
        let known = self
            .rels
            .elements()
            .find(|n| n.attr("Type").is_some_and(|t| t.ends_with("/footnotes")))
            .and_then(|n| n.attr("Target"))
            .map(|t| warraq_ooxml::resolve(d.main.rsplit_once('/').map_or("", |p| p.0), t));
        let path = known.unwrap_or_else(|| {
            let p = self.free_part("footnotes", "xml");
            let t = relative(&d.main, &p);
            self.rel("footnotes", &t, false);
            p
        });
        self.enter(&path);
        let old = self.pkg.xml(&path);
        let (open, close) = self.root(old.as_ref(), "w:footnotes");
        let mut x = open;
        match &old {
            Some(o) => {
                for n in o
                    .elements()
                    .filter(|n| n.attr("type").is_some_and(|t| t != "normal"))
                {
                    n.write(&mut x)
                }
            }
            None => x.push_str("<w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"),
        }
        self.note = true;
        for n in d.notes.iter() {
            let _ = write!(x, "<w:footnote w:id=\"{}\">", n.id);
            self.blocks(&n.blocks, &HashMap::new(), &mut x);
            x.push_str("</w:footnote>")
        }
        self.note = false;
        x.push_str(&close);
        self.leave();
        self.pkg.set(&path, balance(&x));
        self.content_type(&path, "footnotes")
    }
    fn part_of(&mut self, kind: &str) -> String {
        let main = self.d.main.clone();
        let known = self
            .rels
            .elements()
            .find(|n| {
                n.attr("Type")
                    .is_some_and(|t| t.ends_with(&format!("/{kind}")))
            })
            .and_then(|n| n.attr("Target"))
            .map(|t| warraq_ooxml::resolve(main.rsplit_once('/').map_or("", |p| p.0), t));
        known.unwrap_or_else(|| {
            let dir = main.rsplit_once('/').map_or("word", |p| p.0);
            let p = format!("{dir}/{kind}.xml");
            self.rel(kind, &format!("{kind}.xml"), false);
            p
        })
    }
    fn numbering(&mut self) {
        let new: Vec<&Num> = self
            .d
            .nums
            .iter()
            .filter(|n| !n.saved || !self.source)
            .collect();
        if new.is_empty() {
            return;
        }
        let path = self.part_of("numbering");
        let mut x = self
            .pkg
            .xml(&path)
            .unwrap_or_else(|| el("w:numbering").with("xmlns:w", W));
        let mut next = x
            .elements()
            .filter_map(|n| n.num("abstractNumId"))
            .fold(-1., f64::max) as i64
            + 1;
        for n in new {
            let mut a = el("w:abstractNum")
                .with("w:abstractNumId", next)
                .nest(val("w:multiLevelType", "hybridMultilevel"));
            for (i, l) in n.levels.iter().enumerate() {
                let mut e = el("w:lvl")
                    .with("w:ilvl", i)
                    .nest(val("w:start", l.start))
                    .nest(val("w:numFmt", &l.fmt))
                    .nest(val("w:lvlText", &l.text))
                    .nest(val("w:lvlJc", "left"))
                    .nest(
                        el("w:pPr").nest(
                            el("w:ind")
                                .with("w:left", twips(l.indent))
                                .with("w:hanging", twips(l.hang)),
                        ),
                    );
                if &*l.fmt == "bullet" {
                    e.push(
                        el("w:rPr").nest(
                            el("w:rFonts")
                                .with("w:ascii", "Arial")
                                .with("w:hAnsi", "Arial")
                                .with("w:cs", "Arial"),
                        ),
                    )
                }
                a.push(e)
            }
            // Definitions come before the lists that use them.
            let i = x
                .children
                .iter()
                .position(|c| matches!(c, Content::Node(n) if n.is("num")))
                .unwrap_or(x.children.len());
            x.children.insert(i, Content::Node(a));
            let num = el("w:num")
                .with("w:numId", n.id)
                .nest(val("w:abstractNumId", next));
            let end = x
                .children
                .iter()
                .rposition(|c| matches!(c, Content::Node(n) if n.is("num") || n.is("abstractNum")))
                .map_or(x.children.len(), |i| i + 1);
            x.children.insert(end, Content::Node(num));
            next += 1
        }
        self.pkg.set(&path, x.document());
        self.content_type(&path, "numbering")
    }
    fn style_node(&self, d: &StyleDef) -> Node {
        let mut n = el("w:style")
            .with(
                "w:type",
                match d.kind {
                    StyleKind::Para => "paragraph",
                    StyleKind::Char => "character",
                    StyleKind::Table => "table",
                },
            )
            .with("w:styleId", &d.id);
        if &*d.id == "Normal" {
            n.set("w:default", 1)
        }
        let name = if d.name.starts_with("Heading ") {
            d.name.to_lowercase()
        } else {
            d.name.clone()
        };
        n.push(val("w:name", name));
        if let Some(b) = &d.based {
            n.push(val("w:basedOn", b))
        }
        if let Some(b) = &d.next {
            n.push(val("w:next", b))
        }
        n.push(el("w:qFormat"));
        let mut p = el("w:pPr");
        self.pfmt(&d.p, &mut p);
        if !p.children.is_empty() {
            sort(&mut p, PPR);
            n.push(p)
        }
        let r = rprops(&d.r);
        if !r.children.is_empty() {
            n.push(r)
        }
        n
    }
    fn styles(&mut self) {
        let s = &self.d.styles;
        let path = self.part_of("styles");
        let old = self.pkg.xml(&path);
        let mut x = match old {
            Some(x) => x,
            None => {
                let mut x = el("w:styles").with("xmlns:w", W);
                let mut r = rprops(&s.r0);
                r.push(
                    el("w:lang")
                        .with("w:val", "en-US")
                        .with("w:eastAsia", "en-US")
                        .with("w:bidi", "ar-SA"),
                );
                let mut p = el("w:pPr");
                self.pfmt(&s.p0, &mut p);
                x.push(
                    el("w:docDefaults")
                        .nest(el("w:rPrDefault").nest(r))
                        .nest(el("w:pPrDefault").nest(p)),
                );
                x
            }
        };
        let have: Vec<String> = x
            .elements()
            .filter_map(|n| n.attr("styleId").map(Into::into))
            .collect();
        let mut touched = have.is_empty();
        for d in &s.defs {
            if !have.iter().any(|h| **h == *d.id) {
                // The alias made for a localized default style is not written.
                if &*d.id == "Normal" && self.source {
                    continue;
                }
                x.push(self.style_node(d));
                touched = true
            } else if s.changed.contains(&d.id) {
                let new = self.style_node(d);
                for c in &mut x.children {
                    if let Content::Node(n) = c {
                        if n.attr("styleId") == Some(&d.id) {
                            for (k, order) in [("pPr", PPR), ("rPr", RPR)] {
                                merge(n, new.child(k), k, order)
                            }
                        }
                    }
                }
                touched = true
            }
        }
        if touched {
            self.pkg.set(&path, x.document());
            self.content_type(&path, "styles")
        }
    }
    fn even_odd(&mut self) {
        self.enter(&self.d.main.clone());
        let path = self.part_of("settings");
        if let Some(mut x) = self.pkg.xml(&path) {
            if x.flag("evenAndOddHeaders").is_none() {
                x.children
                    .insert(0, Content::Node(el("w:evenAndOddHeaders")));
                self.pkg.set(&path, x.document())
            }
        }
    }
}
/// Replaces the properties a style definition sets and keeps the others.
fn merge(n: &mut Node, new: Option<&Node>, k: &str, order: &str) {
    let Some(new) = new else { return };
    if n.child(k).is_none() {
        // `tblPr` and later parts only occur in table styles, which are not edited.
        n.push(el(&format!("w:{k}")))
    }
    if let Some(o) = n.child_mut(k) {
        for c in new.elements() {
            put(o, c.clone())
        }
        sort(o, order)
    }
}
fn rprops(r: &RProps) -> Node {
    let mut n = el("w:rPr");
    if r.family.is_some() || r.family_cs.is_some() {
        let mut f = el("w:rFonts");
        if let Some(v) = &r.family {
            f.set("w:ascii", v);
            f.set("w:hAnsi", v)
        }
        if let Some(v) = &r.family_cs {
            f.set("w:cs", v)
        }
        n.push(f)
    }
    for (k, v) in [
        ("w:b", r.bold),
        ("w:bCs", r.bold_cs),
        ("w:i", r.italic),
        ("w:iCs", r.italic_cs),
        ("w:strike", r.strike),
    ] {
        if let Some(v) = v {
            n.push(flag(k, v))
        }
    }
    if let Some(c) = r.color {
        n.push(val("w:color", c.map_or("auto".into(), |c| c.hex())))
    }
    for (k, v) in [("w:sz", r.size), ("w:szCs", r.size_cs)] {
        if let Some(v) = v {
            n.push(val(k, (v / PT * 2.).round() as i32))
        }
    }
    if let Some(u) = r.underline {
        n.push(val("w:u", if u { "single" } else { "none" }))
    }
    sort(&mut n, RPR);
    n
}
/// Removes range markers and field characters whose partner was deleted.
fn balance(x: &str) -> String {
    let mut cut: Vec<(usize, usize)> = vec![];
    let find = |name: &str| -> Vec<(usize, usize, String)> {
        let open = format!("<w:{name} ");
        x.match_indices(&open)
            .filter_map(|(i, _)| {
                let e = i + x[i..].find('>')? + 1;
                let t = &x[i..e];
                let a = t.find("w:id=\"")? + 6;
                let id = t[a..].split('"').next()?.to_owned();
                t.ends_with("/>").then_some((i, e, id))
            })
            .collect()
    };
    for (a, b) in [
        ("bookmarkStart", "bookmarkEnd"),
        ("commentRangeStart", "commentRangeEnd"),
    ] {
        let (s, e) = (find(a), find(b));
        let has = |v: &[(usize, usize, String)], id: &str| v.iter().any(|x| x.2 == id);
        // Sets keep this linear for books with thousands of bookmarks.
        if s.len() == e.len() && s.len() > 2000 {
            continue;
        }
        cut.extend(s.iter().filter(|q| !has(&e, &q.2)).map(|q| (q.0, q.1)));
        cut.extend(e.iter().filter(|q| !has(&s, &q.2)).map(|q| (q.0, q.1)));
    }
    let mut stack: Vec<(usize, usize)> = vec![];
    for (i, _) in x.match_indices("<w:fldChar ") {
        let Some(e) = x[i..].find('>').map(|k| i + k + 1) else {
            break;
        };
        let t = &x[i..e];
        // An element with field data keeps its place; it is always a complete begin.
        if t.contains("\"begin\"") {
            stack.push((i, e))
        } else if t.contains("\"separate\"") {
            if stack.is_empty() {
                cut.push((i, e))
            }
        } else if stack.pop().is_none() {
            cut.push((i, e))
        }
    }
    cut.extend(stack);
    cut.retain(|c| x[c.0..c.1].ends_with("/>"));
    if cut.is_empty() {
        return x.to_owned();
    }
    cut.sort_unstable();
    let mut out = String::with_capacity(x.len());
    let mut at = 0;
    for (a, b) in cut {
        out.push_str(&x[at..a]);
        at = b
    }
    out.push_str(&x[at..]);
    out
}
