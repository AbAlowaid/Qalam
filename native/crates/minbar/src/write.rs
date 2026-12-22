//! Saves a deck as .pptx. Parts that did not change are copied byte for byte. A changed object keeps
//! its source markup and only the changed properties are replaced.
use crate::body::para_rtl;
use crate::model::*;
use crate::read::{notes_body, EMU};
use crate::render;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use warraq_ooxml::{el, parse, relative, rels_path, Content, Node, Package};
use warraq_ui::gfx::Dash;
use warraq_ui::text::{Align, Style};
use warraq_ui::theme::{Color, Rect};
use warraq_ui::ui::digits;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const PML: &str = "application/vnd.openxmlformats-officedocument.presentationml.";
const DML: &str = "application/vnd.openxmlformats-officedocument.";
type Res<T> = Result<T, String>;

fn emu(v: f32) -> i64 {
    (v as f64 * EMU).round() as i64
}
fn k100(v: f32) -> i64 {
    (v as f64 * 100_000.).round() as i64
}
fn x(s: &str) -> Node {
    // Static fragments of this file always parse.
    parse(s.as_bytes()).unwrap_or_default()
}
fn nodes(n: &Node) -> impl Iterator<Item = &Node> {
    n.elements()
}
fn remove(n: &mut Node, names: &[&str]) {
    n.children
        .retain(|c| !matches!(c, Content::Node(n) if names.contains(&n.local())))
}
/// Puts a child where the schema wants it: after the last present element listed before it.
fn place(n: &mut Node, child: Node, before: &[&str]) {
    let at = n
        .children
        .iter()
        .rposition(|c| matches!(c, Content::Node(n) if before.contains(&n.local())))
        .map_or(0, |i| i + 1);
    n.children.insert(at, Content::Node(child))
}
fn drop_attr(n: &mut Node, k: &str) {
    n.attrs.retain(|a| a.0 != k)
}
fn flag(n: &mut Node, k: &str, v: bool) {
    if v {
        n.set(k, 1)
    } else {
        drop_attr(n, k)
    }
}
fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{600}'..='\u{8ff}').contains(&c))
}

// ---- package bookkeeping ----
struct Rels {
    part: String,
    v: Vec<(String, String, String, bool)>,
    dirty: bool,
}
impl Rels {
    fn load(pkg: &Package, part: &str) -> Rels {
        Rels {
            part: part.into(),
            v: pkg
                .rels(part)
                .into_iter()
                .map(|r| (r.id, r.full_kind, r.target, r.external))
                .collect(),
            dirty: false,
        }
    }
    fn add(&mut self, kind: &str, target: &str, external: bool) -> String {
        if let Some(r) = self
            .v
            .iter()
            .find(|r| r.1 == kind && r.2 == target && r.3 == external)
        {
            return r.0.clone();
        }
        let n = self
            .v
            .iter()
            .filter_map(|r| r.0.strip_prefix("rId")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        let id = format!("rId{}", n.saturating_add(1));
        self.v
            .push((id.clone(), kind.into(), target.into(), external));
        self.dirty = true;
        id
    }
    fn drop_kind(&mut self, kind: &str) {
        let n = self.v.len();
        self.v.retain(|r| !r.1.ends_with(&format!("/{kind}")));
        self.dirty |= n != self.v.len()
    }
    fn save(self, pkg: &mut Package) {
        if !self.dirty {
            return;
        }
        let mut n = el("Relationships").with(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/relationships",
        );
        for (id, kind, target, external) in &self.v {
            let t = if *external {
                target.clone()
            } else {
                relative(&self.part, target)
            };
            let mut r = el("Relationship")
                .with("Id", id)
                .with("Type", kind)
                .with("Target", t);
            if *external {
                r.set("TargetMode", "External")
            }
            n.push(r)
        }
        pkg.set(&rels_path(&self.part), n.document())
    }
}
struct W<'a> {
    deck: &'a Deck,
    pkg: Package,
    /// The opened file, for relationships of markup that moves between parts.
    src: Option<&'a Package>,
    types: Node,
    media: HashMap<usize, String>,
    used: HashSet<String>,
}
/// The part being written.
struct Out<'w, 'a> {
    w: &'w mut W<'a>,
    rels: Rels,
    pal: Palette,
}
impl W<'_> {
    fn free(&mut self, dir: &str, stem: &str, ext: &str) -> String {
        let mut i = 1;
        loop {
            let s = format!("{dir}/{stem}{i}.{ext}");
            if !self.pkg.parts.contains_key(&s) && self.used.insert(s.clone()) {
                return s;
            }
            i += 1
        }
    }
    fn kind(&mut self, part: &str, ct: &str) {
        let name = format!("/{part}");
        for c in &mut self.types.children {
            if let Content::Node(n) = c {
                if n.is("Override") && n.attr("PartName") == Some(&name) {
                    return n.set("ContentType", ct);
                }
            }
        }
        self.types.push(
            el("Override")
                .with("PartName", name)
                .with("ContentType", ct),
        )
    }
    fn default_kind(&mut self, ext: &str, ct: &str) {
        let known = nodes(&self.types).any(|n| {
            n.is("Default")
                && n.attr("Extension")
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        });
        if !known {
            let d = el("Default").with("Extension", ext).with("ContentType", ct);
            self.types.children.insert(0, Content::Node(d))
        }
    }
    fn media(&mut self, m: &Arc<Media>) -> String {
        if let Some(p) = m
            .part
            .as_ref()
            .filter(|p| self.src.is_some() && self.pkg.parts.get(*p).is_some_and(|b| *b == m.bytes))
        {
            return p.clone();
        }
        let key = Arc::as_ptr(m) as usize;
        if let Some(p) = self.media.get(&key) {
            return p.clone();
        }
        let ext = match m.ext.as_str() {
            "jpg" | "jpeg" => "jpeg",
            "" => "png",
            e => e,
        };
        let ct = match ext {
            "svg" => "image/svg+xml".into(),
            "tif" => "image/tiff".into(),
            "emf" => "image/x-emf".into(),
            "wmf" => "image/x-wmf".into(),
            e => format!("image/{e}"),
        };
        self.default_kind(ext, &ct);
        let p = self.free("ppt/media", "image", ext);
        self.pkg.set(&p, m.bytes.clone());
        self.media.insert(key, p.clone());
        p
    }
}

// ---- properties ----
fn color_node(c: Color, opacity: f32) -> Node {
    let a = c.a.abs() * opacity;
    let mut n = match as_slot(c) {
        Some(i) => {
            let mut n = el("a:schemeClr").with("val", SLOTS[i as usize]);
            if c.g != 1. {
                n.push(el("a:lumMod").with("val", k100(c.g)))
            }
            if c.b != 0. {
                n.push(el("a:lumOff").with("val", k100(c.b)))
            }
            n
        }
        None => el("a:srgbClr").with("val", c.hex().to_uppercase()),
    };
    if a < 0.999 {
        n.push(el("a:alpha").with("val", k100(a)))
    }
    n
}
fn solid(c: Color, opacity: f32) -> Node {
    el("a:solidFill").nest(color_node(c, opacity))
}
const FILLS: [&str; 6] = [
    "noFill",
    "solidFill",
    "gradFill",
    "blipFill",
    "pattFill",
    "grpFill",
];
const GEOMS: [&str; 2] = ["custGeom", "prstGeom"];
fn dash_name(d: Dash) -> &'static str {
    match d {
        Dash::Solid => "solid",
        Dash::Dash => "dash",
        Dash::Dot => "sysDot",
        Dash::DashDot => "dashDot",
        Dash::LongDash => "lgDash",
    }
}
fn shadow() -> Node {
    x(r#"<a:effectLst xmlns:a="a"><a:outerShdw blurRad="127000" dist="50800" dir="5400000" algn="t" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="30000"/></a:srgbClr></a:outerShdw></a:effectLst>"#)
        .bare()
}
trait Bare {
    fn bare(self) -> Self;
}
impl Bare for Node {
    /// Drops the namespace declarations needed only to parse a fragment.
    fn bare(mut self) -> Node {
        self.attrs.retain(|a| !a.0.starts_with("xmlns"));
        self
    }
}
fn set_line(sp: &mut Node, l: Option<Stroke>, opacity: f32, tips: Option<(Tip, Tip)>) {
    let mut n = sp.child("ln").cloned().unwrap_or_else(|| el("a:ln"));
    remove(&mut n, &FILLS);
    match l {
        None => {
            n = el("a:ln").nest(el("a:noFill"));
        }
        Some(l) => {
            n.set("w", emu(l.width));
            n.children.insert(0, Content::Node(solid(l.color, opacity)));
            remove(&mut n, &["prstDash", "custDash"]);
            place(
                &mut n,
                el("a:prstDash").with("val", dash_name(l.dash)),
                &FILLS,
            )
        }
    }
    if let Some((a, b)) = tips {
        remove(&mut n, &["headEnd", "tailEnd"]);
        let before = [
            &FILLS[..],
            &["prstDash", "custDash", "round", "bevel", "miter"],
        ]
        .concat();
        for (k, t) in [("a:tailEnd", b), ("a:headEnd", a)] {
            let v = match t {
                Tip::None => continue,
                Tip::Arrow => "triangle",
                Tip::Dot => "oval",
            };
            place(&mut n, el(k).with("type", v), &before)
        }
    }
    remove(sp, &["ln"]);
    place(sp, n, &[&["xfrm"][..], &GEOMS, &FILLS].concat())
}
fn set_shadow(sp: &mut Node, on: bool) {
    remove(sp, &["effectLst", "effectDag"]);
    let n = if on { shadow() } else { el("a:effectLst") };
    place(sp, n, &[&["xfrm"][..], &GEOMS, &FILLS, &["ln"]].concat())
}
fn xfrm(name: &str, r: Rect, o: &Obj, group: bool) -> Node {
    let mut n = el(name);
    if o.rot != 0. {
        n.set("rot", (o.rot as f64 * 60_000.).round() as i64)
    }
    flag(&mut n, "flipH", o.flip_h);
    flag(&mut n, "flipV", o.flip_v);
    let off = |k: &str| el(k).with("x", emu(r.x)).with("y", emu(r.y));
    let ext = |k: &str| {
        el(k)
            .with("cx", emu(r.w).max(0))
            .with("cy", emu(r.h).max(0))
    };
    n.push(off("a:off"));
    n.push(ext("a:ext"));
    if group {
        n.push(off("a:chOff"));
        n.push(ext("a:chExt"))
    }
    n
}
fn prst(name: &str, adj: Option<f32>) -> Node {
    let mut av = el("a:avLst");
    if let Some(a) = adj {
        av.push(
            el("a:gd")
                .with("name", "adj")
                .with("fmla", format!("val {}", k100(a))),
        )
    }
    el("a:prstGeom").with("prst", name).nest(av)
}
fn freeform(f: &Freeform) -> Node {
    let k = |v: f32| (v as f64).round() as i64;
    // Freeforms from files use large units. Small ones are scaled so rounding stays invisible.
    let z = if f.w.max(f.h) < 2000. { 1000. } else { 1. };
    let pt = |a: f32, b: f32| el("a:pt").with("x", k(a * z)).with("y", k(b * z));
    let mut p = el("a:path").with("w", k(f.w * z)).with("h", k(f.h * z));
    for s in &f.segs {
        p.push(match s {
            Pen::Move(a, b) => el("a:moveTo").nest(pt(*a, *b)),
            Pen::Line(a, b) => el("a:lnTo").nest(pt(*a, *b)),
            Pen::Cubic(c) => el("a:cubicBezTo")
                .nest(pt(c[0], c[1]))
                .nest(pt(c[2], c[3]))
                .nest(pt(c[4], c[5])),
            Pen::Close => el("a:close"),
        })
    }
    let mut n = el("a:custGeom");
    for e in ["avLst", "gdLst", "ahLst", "cxnLst"] {
        n.push(el(&format!("a:{e}")))
    }
    n.nest(
        el("a:rect")
            .with("l", 0)
            .with("t", 0)
            .with("r", "r")
            .with("b", "b"),
    )
    .nest(el("a:pathLst").nest(p))
}
fn typeface(f: &str, cs: bool) -> String {
    match f {
        HEAD_FONT | BODY_FONT => format!("{f}-{}", if cs { "cs" } else { "lt" }),
        f => f.into(),
    }
}
fn body_pr(n: &mut Node, b: &Body, all: Option<&Body>) {
    let new = all.is_none();
    let d = |f: &dyn Fn(&Body) -> bool| all.is_none_or(|o| !f(o));
    if d(&|o| o.vert == b.vert) {
        match b.vert {
            90 => n.set("vert", "vert"),
            270 => n.set("vert", "vert270"),
            _ => drop_attr(n, "vert"),
        }
    }
    if d(&|o| o.wrap == b.wrap) {
        n.set("wrap", if b.wrap { "square" } else { "none" })
    }
    if d(&|o| o.inset == b.inset) {
        for (k, v) in ["lIns", "tIns", "rIns", "bIns"].iter().zip(b.inset) {
            n.set(k, emu(v))
        }
    }
    if new {
        n.set("rtlCol", 0)
    }
    if d(&|o| o.anchor == b.anchor) {
        n.set("anchor", anchor(b.anchor))
    }
    // The stored scale belongs to the old text. PowerPoint computes it again.
    let shrink =
        b.fit == Fit::Shrink && n.child("normAutofit").is_some_and(|f| !f.attrs.is_empty());
    if d(&|o| o.fit == b.fit) || shrink {
        remove(n, &["normAutofit", "spAutoFit", "noAutofit"]);
        let f = el(match b.fit {
            Fit::None => "a:noAutofit",
            Fit::Shrink => "a:normAutofit",
            Fit::Grow => "a:spAutoFit",
        });
        place(n, f, &["prstTxWarp"])
    }
}
fn anchor(a: Anchor) -> &'static str {
    match a {
        Anchor::Top => "t",
        Anchor::Middle => "ctr",
        Anchor::Bottom => "b",
    }
}
impl Out<'_, '_> {
    /// Run properties that differ from the inherited look.
    fn run_pr(&mut self, name: &str, s: &Style, base: Option<&Style>, text: &str, op: f32) -> Node {
        let mut n = el(name).with("lang", if has_arabic(text) { "ar-SA" } else { "en-US" });
        let d = |f: &dyn Fn(&Style) -> bool| base.is_none_or(|b| !f(b));
        if d(&|b| b.size == s.size) {
            n.set("sz", (s.size * 100.).round() as i64)
        }
        if d(&|b| (b.weight > 500) == (s.weight > 500)) {
            n.set("b", (s.weight > 500) as u8)
        }
        if d(&|b| b.italic == s.italic) {
            n.set("i", s.italic as u8)
        }
        let plain = Style::default();
        let b = base.unwrap_or(&plain);
        if b.underline != s.underline {
            n.set("u", if s.underline { "sng" } else { "none" })
        }
        if b.strike != s.strike {
            n.set("strike", if s.strike { "sngStrike" } else { "noStrike" })
        }
        if b.spacing != s.spacing {
            n.set("spc", (s.spacing * 100.).round() as i64)
        }
        if b.script != s.script {
            let v = [-25_000, 0, 30_000][(s.script.clamp(-1, 1) + 1) as usize];
            n.set("baseline", v)
        }
        if d(&|b| b.color == s.color) || op < 0.999 {
            n.push(solid(s.color.unwrap_or(slot(INK)), op))
        }
        if let Some(h) = s.highlight {
            n.push(el("a:highlight").nest(color_node(h, 1.)))
        }
        if d(&|b| b.family == s.family) {
            n.push(el("a:latin").with("typeface", typeface(&s.family, false)));
            n.push(el("a:cs").with("typeface", typeface(&s.family, true)))
        }
        if let Some(u) = &s.link {
            let id = self.rels.add(&format!("{REL}hyperlink"), u, true);
            n.push(el("a:hlinkClick").with("r:id", id))
        }
        n
    }
    /// `full` writes values that equal the defaults too, for list styles.
    fn para_pr(&self, p: &Par, base: Option<&ParaFmt>, full: bool) -> Node {
        let f = &p.fmt;
        let rtl = para_rtl(f, &p.text, self.w.deck.rtl);
        let mut n = el("a:pPr");
        let zero = ParaFmt {
            level: f.level,
            ..Default::default()
        };
        let b = base.unwrap_or(&zero);
        let marks = b.bullet != f.bullet || base.is_none();
        if full || b.indents() != f.indents() || (marks && f.bullet != Bullet::None) {
            let (m, i) = f.indents();
            n.set("marL", emu(m));
            n.set("indent", emu(i - m))
        }
        if f.level > 0 {
            n.set("lvl", f.level)
        }
        let a = match f.align {
            Align::Center => "ctr",
            Align::Justify => "just",
            Align::End if rtl => "l",
            Align::End => "r",
            _ if rtl => "r",
            _ => "l",
        };
        n.set("algn", a);
        n.set("rtl", rtl as u8);
        if full || (b.line, b.exact) != (f.line, f.exact) {
            n.push(el("a:lnSpc").nest(if f.exact > 0. {
                el("a:spcPts").with("val", (f.exact * 100.).round() as i64)
            } else {
                el("a:spcPct").with("val", k100(if f.line > 0. { f.line } else { 1. }))
            }))
        }
        for (k, v, old) in [
            ("a:spcBef", f.before, b.before),
            ("a:spcAft", f.after, b.after),
        ] {
            if full || v != old {
                n.push(el(k).nest(el("a:spcPts").with("val", (v * 100.).round() as i64)))
            }
        }
        if marks {
            let auto = |t: &str| el("a:buAutoNum").with("type", t);
            match f.bullet {
                Bullet::None => {}
                Bullet::Char(_) => n.push(el("a:buFont").with("typeface", "Arial")),
                _ => n.push(el("a:buFont").with("typeface", "+mj-lt")),
            }
            n.push(match f.bullet {
                Bullet::None => el("a:buNone"),
                Bullet::Char(c) => el("a:buChar").with("char", c),
                Bullet::Num => auto("arabicPeriod"),
                Bullet::NumAr => auto("arabicIndicPeriod"),
                Bullet::Abjad => auto("arabic1Minus"),
                Bullet::Alpha => auto("alphaLcPeriod"),
                Bullet::Roman => auto("romanLcPeriod"),
            })
        }
        n
    }
    fn para(&mut self, p: &Par, levels: Option<&Levels>, op: f32) -> Node {
        let base = levels.and_then(|l| l.get(p.fmt.level as usize).or(l.first()));
        let mut n = el("a:p").nest(self.para_pr(p, base.map(|b| &b.1), false));
        let base = base.map(|b| &b.0);
        for (r, s) in p.runs_in(0..p.len()) {
            let t = &p.text[r];
            for (i, piece) in t.split(BREAK).enumerate() {
                if i > 0 {
                    let pr = self.run_pr("a:rPr", s, base, piece, op);
                    n.push(el("a:br").nest(pr))
                }
                if piece.is_empty() {
                    continue;
                }
                let pr = self.run_pr("a:rPr", s, base, piece, op);
                let t = el("a:t").nest_text(piece);
                n.push(if s.object == FIELD_NUM {
                    el("a:fld")
                        .with("id", "{5B0C1E0A-6B1D-4F0B-9B3C-2D3C6A1F0E11}")
                        .with("type", "slidenum")
                        .nest(pr)
                        .nest(t)
                } else {
                    el("a:r").nest(pr).nest(t)
                })
            }
        }
        if p.is_empty() {
            let mut s = p.runs[0].1.clone();
            s.link = None;
            let pr = self.run_pr("a:endParaRPr", &s, base, "", 1.);
            n.push(pr)
        }
        n
    }
    /// Text body. Paragraphs equal to the source keep their markup.
    fn text(
        &mut self,
        name: &str,
        b: &Body,
        old: Option<(&Node, &Body)>,
        op: f32,
        fresh: bool,
    ) -> Node {
        let mut n = old.map_or_else(
            || el(name).nest(el("a:bodyPr")).nest(el("a:lstStyle")),
            |o| o.0.clone(),
        );
        if n.child("bodyPr").is_none() {
            n.children.insert(0, Content::Node(el("a:bodyPr")))
        }
        if let Some(pr) = n.child_mut("bodyPr") {
            if !fresh {
                body_pr(pr, b, old.map(|o| o.1))
            }
        }
        let source: Vec<Node> = n.elements().filter(|c| c.is("p")).cloned().collect();
        let inherit = old.is_some_and(|o| o.1.levels == b.levels) && op >= 0.999;
        let was = old.map_or(&[][..], |o| &o.1.flow.paras[..]);
        let now = &b.flow.paras;
        let reuse = inherit && was.len() == source.len();
        let limit = was.len().min(now.len());
        let same = |a: &Par, b: &Par| a.text == b.text && a.fmt == b.fmt && a.runs == b.runs;
        let head = if reuse {
            (0..limit).take_while(|i| same(&was[*i], &now[*i])).count()
        } else {
            0
        };
        let tail = if reuse {
            (0..limit - head)
                .take_while(|i| same(&was[was.len() - 1 - i], &now[now.len() - 1 - i]))
                .count()
        } else {
            0
        };
        remove(&mut n, &["p"]);
        for (i, p) in now.iter().enumerate() {
            let node = if i < head {
                source[i].clone()
            } else if i >= now.len() - tail {
                source[source.len() - (now.len() - i)].clone()
            } else {
                self.para(p, b.levels.as_deref(), op)
            };
            n.push(node)
        }
        n
    }
    fn fill(&mut self, f: &Fill, op: f32) -> Node {
        match f {
            Fill::None => el("a:noFill"),
            Fill::Solid(c) => solid(*c, op),
            Fill::Gradient(g) => {
                let mut l = el("a:gsLst");
                for (p, c) in &g.stops {
                    l.push(el("a:gs").with("pos", k100(*p)).nest(color_node(*c, op)))
                }
                let a = (g.angle.rem_euclid(360.) as f64 * 60_000.).round() as i64;
                el("a:gradFill")
                    .with("rotWithShape", 1)
                    .nest(l)
                    .nest(el("a:lin").with("ang", a).with("scaled", 0))
            }
            Fill::Picture(m) => {
                let p = self.w.media(m);
                let id = self.rels.add(&format!("{REL}image"), &p, false);
                el("a:blipFill")
                    .with("rotWithShape", 1)
                    .nest(el("a:blip").with("r:embed", id))
                    .nest(el("a:stretch").nest(el("a:fillRect")))
            }
        }
    }
    fn set_fill(&mut self, sp: &mut Node, f: &Fill, op: f32) {
        remove(sp, &FILLS);
        let n = self.fill(f, op);
        place(sp, n, &[&["xfrm"][..], &GEOMS].concat())
    }
    /// Relationship ids point into the part the markup came from. Copies them when it moved.
    fn remap(&mut self, n: &mut Node, part: &str) {
        if part == self.rels.part {
            return;
        }
        let Some(src) = self.w.src else { return };
        let old = src.rels(part);
        self.remap_with(n, &old)
    }
    fn remap_with(&mut self, n: &mut Node, old: &[warraq_ooxml::Rel]) {
        for a in &mut n.attrs {
            if a.0.starts_with("r:") {
                if let Some(r) = old.iter().find(|r| r.id == a.1) {
                    a.1 = self.rels.add(&r.full_kind, &r.target, r.external)
                }
            }
        }
        for c in &mut n.children {
            if let Content::Node(c) = c {
                self.remap_with(c, old)
            }
        }
    }

    // ---- objects ----
    fn object(&mut self, o: &Obj, force: bool) -> Res<Node> {
        if let Some(raw) = &o.raw {
            let same = !force && *o == raw.orig;
            let mut n = raw.node.clone();
            self.remap(&mut n, &raw.part);
            if same {
                return Ok(n);
            }
            if std::mem::discriminant(&o.kind) == std::mem::discriminant(&raw.orig.kind) {
                return self.patch(n, o, &raw.orig, force);
            }
        }
        self.fresh(o)
    }
    fn names(&mut self, nv: &mut Node, o: &Obj, old: Option<&Obj>) {
        let link = old.is_none_or(|p| p.link != o.link);
        let lock = old.is_none_or(|p| p.lock != o.lock);
        if let Some(c) = nv.child_mut("cNvPr") {
            c.set("id", o.id);
            if old.is_none() && o.hidden {
                c.set("hidden", 1)
            }
            if old.is_none_or(|p| p.name != o.name) {
                c.set("name", &o.name)
            }
            if old.is_none_or(|p| p.alt != o.alt) {
                if o.alt.is_empty() {
                    drop_attr(c, "descr")
                } else {
                    c.set("descr", &o.alt)
                }
            }
            if link {
                remove(c, &["hlinkClick"]);
                if let Some(u) = &o.link {
                    let id = self.rels.add(&format!("{REL}hyperlink"), u, true);
                    c.children
                        .insert(0, Content::Node(el("a:hlinkClick").with("r:id", id)))
                }
            }
        }
        if lock {
            for c in &mut nv.children {
                let Content::Node(c) = c else { continue };
                let tag = match c.local() {
                    "cNvSpPr" => "spLocks",
                    "cNvPicPr" => "picLocks",
                    "cNvCxnSpPr" => "cxnSpLocks",
                    "cNvGrpSpPr" => "grpSpLocks",
                    "cNvGraphicFramePr" => "graphicFrameLocks",
                    _ => continue,
                };
                if c.child(tag).is_none() {
                    if !o.lock {
                        continue;
                    }
                    c.children.insert(0, Content::Node(el(&format!("a:{tag}"))))
                }
                if let Some(l) = c.child_mut(tag) {
                    for k in ["noMove", "noResize"] {
                        flag(l, k, o.lock)
                    }
                }
            }
        }
    }
    fn patch(&mut self, mut n: Node, o: &Obj, old: &Obj, force: bool) -> Res<Node> {
        if n.is("AlternateContent") {
            // Only the frame of kept content can change. It is written to every version.
            if (o.r, o.rot, o.id) != (old.r, old.rot, old.id) || force {
                for c in &mut n.children {
                    let Content::Node(c) = c else { continue };
                    for s in &mut c.children {
                        let Content::Node(s) = s else { continue };
                        self.frame(s, o);
                        let nv = s.children.iter_mut().find_map(|c| match c {
                            Content::Node(n) if n.local().starts_with("nv") => Some(n),
                            _ => None,
                        });
                        if let Some(c) = nv.and_then(|n| n.child_mut("cNvPr")) {
                            c.set("id", o.id)
                        }
                    }
                }
            }
            return Ok(n);
        }
        let nv = n.children.iter_mut().find_map(|c| match c {
            Content::Node(n) if n.local().starts_with("nv") => Some(n),
            _ => None,
        });
        if let Some(nv) = nv {
            self.names(nv, o, Some(old))
        }
        if force || (o.r, o.rot, o.flip_h, o.flip_v) != (old.r, old.rot, old.flip_h, old.flip_v) {
            self.frame(&mut n, o)
        }
        if n.child("spPr").is_none() && !matches!(o.kind, Kind::Group(_)) && !n.is("graphicFrame") {
            place(
                &mut n,
                el("p:spPr"),
                &["nvSpPr", "nvPicPr", "nvCxnSpPr", "blipFill"],
            )
        }
        let dim = o.opacity != old.opacity;
        match (&o.kind, &old.kind) {
            (Kind::Shape(a), Kind::Shape(b)) => {
                let mut sp = n.child("spPr").cloned().unwrap_or_default();
                if a.geom != b.geom || a.adj != b.adj || a.path != b.path {
                    remove(&mut sp, &GEOMS);
                    let g = geometry(a);
                    place(&mut sp, g, &["xfrm"])
                }
                if a.fill != b.fill || dim {
                    self.set_fill(&mut sp, &a.fill, o.opacity)
                }
                if a.line != b.line || (dim && a.line.is_some()) {
                    set_line(&mut sp, a.line, o.opacity, None)
                }
                if o.shadow != old.shadow {
                    set_shadow(&mut sp, o.shadow)
                }
                if let Some(s) = n.child_mut("spPr") {
                    *s = sp
                }
                if a.body != b.body || dim {
                    let tx = n.child("txBody").cloned();
                    let t = self.text(
                        "p:txBody",
                        &a.body,
                        tx.as_ref().map(|t| (t, &b.body)),
                        o.opacity,
                        false,
                    );
                    remove(&mut n, &["txBody"]);
                    place(&mut n, t, &["nvSpPr", "spPr", "style"])
                }
            }
            (Kind::Picture(a), Kind::Picture(b)) => {
                let mut f = n
                    .child("blipFill")
                    .cloned()
                    .unwrap_or_else(|| el("p:blipFill"));
                if a.media != b.media || dim {
                    self.blip(&mut f, a, o.opacity, a.media != b.media)
                }
                if a.crop != b.crop {
                    crop(&mut f, &a.crop)
                }
                remove(&mut n, &["blipFill"]);
                place(&mut n, f, &["nvPicPr"]);
                if let Some(sp) = n.child_mut("spPr") {
                    if a.mask != b.mask {
                        remove(sp, &GEOMS);
                        place(sp, prst(mask(a.mask), None), &["xfrm"])
                    }
                    if a.line != b.line {
                        set_line(sp, a.line, 1., None)
                    }
                    if o.shadow != old.shadow {
                        set_shadow(sp, o.shadow)
                    }
                }
            }
            (Kind::Wire(a), Kind::Wire(b)) => {
                if let Some(sp) = n.child_mut("spPr") {
                    if a.route != b.route {
                        remove(sp, &GEOMS);
                        place(sp, prst(route(a.route), None), &["xfrm"])
                    }
                    if a.line != b.line || (a.start, a.end) != (b.start, b.end) || dim {
                        let t = ((a.start, a.end) != (b.start, b.end)).then_some((a.start, a.end));
                        set_line(sp, Some(a.line), o.opacity, t)
                    }
                    if o.shadow != old.shadow {
                        set_shadow(sp, o.shadow)
                    }
                }
                let moved = old.ends() != o.ends();
                if (a.from, a.to) != (b.from, b.to) || moved {
                    if let Some(c) = n
                        .child_mut("nvCxnSpPr")
                        .and_then(|c| c.child_mut("cNvCxnSpPr"))
                    {
                        joints(c, a)
                    }
                }
            }
            (Kind::Table(a), Kind::Table(b)) => {
                if a != b {
                    let t = n.path(&["graphic", "graphicData", "tbl"]).cloned();
                    let t = self.table(a, t.as_ref().map(|t| (t, b)));
                    if let Some(d) = n
                        .child_mut("graphic")
                        .and_then(|g| g.child_mut("graphicData"))
                    {
                        remove(d, &["tbl"]);
                        d.push(t)
                    }
                }
            }
            (Kind::Chart(a), Kind::Chart(b)) => {
                if a != b {
                    let id = self.chart(
                        a,
                        n.find("chart").and_then(|c| c.attr("r:id")).map(Into::into),
                    )?;
                    if let Some(c) = n
                        .child_mut("graphic")
                        .and_then(|g| g.child_mut("graphicData"))
                        .and_then(|g| g.child_mut("chart"))
                    {
                        c.set("r:id", id)
                    }
                }
            }
            (Kind::Group(a), Kind::Group(_)) => {
                n.children
                    .retain(|c| !matches!(c, Content::Node(c) if is_object(c)));
                let at = n
                    .children
                    .iter()
                    .rposition(|c| matches!(c, Content::Node(c) if c.is("grpSpPr")))
                    .map_or(0, |i| i + 1);
                let mut v = vec![];
                for c in a {
                    // Child coordinates are rewritten in slide units together with the frame.
                    v.push(Content::Node(self.object(c, true)?))
                }
                self.frame(&mut n, o);
                n.children.splice(at..at, v);
            }
            _ => {}
        }
        Ok(n)
    }
    fn frame(&self, n: &mut Node, o: &Obj) {
        if n.is("graphicFrame") {
            remove(n, &["xfrm"]);
            let x = xfrm("p:xfrm", o.r, o, false);
            return place(n, x, &["nvGraphicFramePr"]);
        }
        let group = n.is("grpSp");
        let k = if group { "grpSpPr" } else { "spPr" };
        if let Some(sp) = n.child_mut(k) {
            remove(sp, &["xfrm"]);
            sp.children
                .insert(0, Content::Node(xfrm("a:xfrm", o.r, o, group)))
        }
    }
    fn blip(&mut self, f: &mut Node, p: &Picture, op: f32, new: bool) {
        let mut b = if new {
            el("a:blip")
        } else {
            f.child("blip").cloned().unwrap_or_else(|| el("a:blip"))
        };
        if let (true, Some(m)) = (new, &p.media) {
            let part = self.w.media(m);
            let id = self.rels.add(&format!("{REL}image"), &part, false);
            b.set("r:embed", id)
        }
        remove(&mut b, &["alphaModFix"]);
        if op < 0.999 {
            b.children
                .insert(0, Content::Node(el("a:alphaModFix").with("amt", k100(op))))
        }
        remove(f, &["blip"]);
        f.children.insert(0, Content::Node(b))
    }
    fn chart(&mut self, c: &Arc<warraq_chart::Chart>, old: Option<String>) -> Res<String> {
        let c = if c.source.is_none() {
            render::themed(c, &self.pal)
        } else {
            (**c).clone()
        };
        let part = self.w.free("ppt/charts", "chart", "xml");
        self.w.pkg.set(&part, warraq_chart::write(&c));
        self.w.kind(&part, &format!("{DML}drawingml.chart+xml"));
        // Styles and colours of the old chart stay. Its data is replaced.
        let mut rels = Rels {
            part: part.clone(),
            v: vec![],
            dirty: true,
        };
        if let Some(t) = old.and_then(|id| self.rels.v.iter().find(|r| r.0 == id).cloned()) {
            let was = Rels::load(&self.w.pkg, &t.2);
            rels.v = was.v
        }
        let book = self
            .w
            .free("ppt/embeddings", "Microsoft_Excel_Sheet", "xlsx");
        self.w.pkg.set(&book, warraq_chart::workbook(&c)?);
        self.w
            .default_kind("xlsx", &format!("{DML}spreadsheetml.sheet"));
        let xml = self.w.pkg.xml(&part);
        let kept = xml
            .as_ref()
            .and_then(|x| x.child("externalData"))
            .and_then(|e| e.attr("r:id"))
            .map(str::to_owned);
        rels.v
            .retain(|r| !r.1.ends_with("/package") && !r.1.ends_with("/oleObject"));
        let kind = format!("{REL}package");
        match kept {
            Some(id) if !rels.v.iter().any(|r| r.0 == id) => {
                rels.v.push((id, kind, book, false));
            }
            _ => {
                let id = rels.add(&kind, &book, false);
                if let Some(mut x) = xml {
                    remove(&mut x, &["externalData"]);
                    if !x.attrs.iter().any(|a| a.0 == "xmlns:r") {
                        x.set("xmlns:r", NS_R)
                    }
                    let e = el("c:externalData")
                        .with("r:id", id)
                        .nest(el("c:autoUpdate").with("val", 0));
                    place(
                        &mut x,
                        e,
                        &[
                            "date1904",
                            "lang",
                            "roundedCorners",
                            "AlternateContent",
                            "style",
                            "clrMapOvr",
                            "pivotSource",
                            "protection",
                            "chart",
                            "spPr",
                            "txPr",
                        ],
                    );
                    self.w.pkg.set(&part, x.document())
                }
            }
        }
        rels.save(&mut self.w.pkg);
        Ok(self.rels.add(&format!("{REL}chart"), &part, false))
    }
    fn table(&mut self, t: &Table, old: Option<(&Node, &Table)>) -> Node {
        let mut pr = old
            .and_then(|o| o.0.child("tblPr").cloned())
            .unwrap_or_else(|| el("a:tblPr"));
        flag(&mut pr, "firstRow", t.header);
        flag(&mut pr, "bandRow", t.band);
        flag(&mut pr, "rtl", t.rtl);
        if pr.child("tableStyleId").is_none() && !t.look.id.is_empty() {
            pr.push(el("a:tableStyleId").nest_text(&*t.look.id))
        }
        let mut grid = el("a:tblGrid");
        let same = old.filter(|o| o.1.cols.len() == t.cols.len() && o.1.rows.len() == t.rows.len());
        for (j, w) in t.cols.iter().enumerate() {
            let mut c = same
                .and_then(|o| o.0.child("tblGrid")?.elements().nth(j).cloned())
                .unwrap_or_else(|| el("a:gridCol"));
            c.set("w", emu(*w));
            grid.push(c)
        }
        let mut n = el("a:tbl").nest(pr).nest(grid);
        for (i, r) in t.rows.iter().enumerate() {
            let source = same.and_then(|o| {
                Some((
                    o.0.elements().filter(|r| r.is("tr")).nth(i)?.clone(),
                    &o.1.rows[i],
                ))
            });
            let mut tr = source.as_ref().map_or_else(|| el("a:tr"), |s| s.0.clone());
            remove(&mut tr, &["tc"]);
            tr.set("h", emu(r.h));
            let rest = std::mem::take(&mut tr.children);
            for (j, c) in r.cells.iter().enumerate() {
                let from = source.as_ref().and_then(|s| {
                    Some((s.0.elements().filter(|c| c.is("tc")).nth(j)?, &s.1.cells[j]))
                });
                let mut tc = match from {
                    Some((n, o)) if o == c => n.clone(),
                    from => self.cell(c, from),
                };
                // Spans of covered cells depend on their neighbours.
                for k in ["gridSpan", "rowSpan", "hMerge", "vMerge"] {
                    drop_attr(&mut tc, k)
                }
                if c.merged {
                    let (across, down) = cover(t, i, j);
                    flag(&mut tc, "hMerge", across);
                    flag(&mut tc, "vMerge", down)
                } else {
                    if c.cols > 1 {
                        tc.set("gridSpan", c.cols)
                    }
                    if c.rows > 1 {
                        tc.set("rowSpan", c.rows)
                    }
                }
                tr.push(tc)
            }
            tr.children.extend(rest);
            n.push(tr)
        }
        n
    }
    fn cell(&mut self, c: &Cell, old: Option<(&Node, &Cell)>) -> Node {
        let mut n = old.map_or_else(|| el("a:tc"), |o| o.0.clone());
        let tx = n.child("txBody").cloned();
        // Insets and anchor of cells live on `tcPr`, so the body only carries text.
        let t = self.text(
            "a:txBody",
            &c.body,
            tx.as_ref().and_then(|t| Some((t, &old?.1.body))),
            1.,
            true,
        );
        remove(&mut n, &["txBody"]);
        n.children.insert(0, Content::Node(t));
        let mut p = n.child("tcPr").cloned().unwrap_or_else(|| el("a:tcPr"));
        let b = &c.body;
        for (k, v) in ["marL", "marT", "marR", "marB"].iter().zip(b.inset) {
            p.set(k, emu(v))
        }
        p.set("anchor", anchor(b.anchor));
        match b.vert {
            90 => p.set("vert", "vert"),
            270 => p.set("vert", "vert270"),
            _ => drop_attr(&mut p, "vert"),
        }
        const E: [&str; 4] = ["lnL", "lnR", "lnT", "lnB"];
        for (i, k) in [(0, "lnL"), (2, "lnR"), (1, "lnT"), (3, "lnB")] {
            if old.is_some_and(|o| o.1.edges[i] == c.edges[i]) {
                continue;
            }
            remove(&mut p, &[k]);
            if let Some(e) = &c.edges[i] {
                let l = match e {
                    Some(s) => el(&format!("a:{k}"))
                        .with("w", emu(s.width))
                        .nest(solid(s.color, 1.))
                        .nest(el("a:prstDash").with("val", dash_name(s.dash))),
                    None => el(&format!("a:{k}")).nest(el("a:noFill")),
                };
                let at = E.iter().position(|e| *e == k).unwrap_or(0);
                place(&mut p, l, &E[..at])
            }
        }
        if old.is_none_or(|o| o.1.fill != c.fill) {
            remove(&mut p, &FILLS);
            if let Some(f) = &c.fill {
                let f = self.fill(f, 1.);
                place(
                    &mut p,
                    f,
                    &["lnL", "lnR", "lnT", "lnB", "lnTlToBr", "lnBlToTr", "cell3D"],
                )
            }
        }
        remove(&mut n, &["tcPr"]);
        place(&mut n, p, &["txBody"]);
        n
    }
    /// Complete markup for an object made in this editor.
    fn fresh(&mut self, o: &Obj) -> Res<Node> {
        let (tag, nv, extra) = match &o.kind {
            Kind::Shape(_) => ("p:sp", "p:nvSpPr", "p:cNvSpPr"),
            Kind::Picture(_) => ("p:pic", "p:nvPicPr", "p:cNvPicPr"),
            Kind::Wire(_) => ("p:cxnSp", "p:nvCxnSpPr", "p:cNvCxnSpPr"),
            Kind::Group(_) => ("p:grpSp", "p:nvGrpSpPr", "p:cNvGrpSpPr"),
            _ => (
                "p:graphicFrame",
                "p:nvGraphicFramePr",
                "p:cNvGraphicFramePr",
            ),
        };
        let mut pr = el("p:nvPr");
        if let Some(h) = &o.ph {
            let mut n = el("p:ph");
            if let Some(k) = &h.kind {
                n.set("type", k)
            }
            if h.idx > 0 {
                n.set("idx", h.idx)
            }
            pr.push(n)
        }
        let mut c = el(extra);
        match &o.kind {
            Kind::Shape(s) if o.ph.is_some() => {
                let _ = s;
                c.push(el("a:spLocks").with("noGrp", 1))
            }
            Kind::Shape(s) if s.text_box => c.set("txBox", 1),
            Kind::Picture(_) => c.push(el("a:picLocks").with("noChangeAspect", 1)),
            Kind::Table(_) => c.push(el("a:graphicFrameLocks").with("noGrp", 1)),
            Kind::Wire(w) => joints(&mut c, w),
            _ => {}
        }
        let mut nv = el(nv).nest(el("p:cNvPr")).nest(c).nest(pr);
        self.names(&mut nv, o, None);
        let mut n = el(tag).nest(nv);
        let mut sp = el("p:spPr").nest(xfrm("a:xfrm", o.r, o, false));
        let frame = |g: Node, uri: &str| {
            [
                xfrm("p:xfrm", o.r, o, false),
                el("a:graphic").nest(el("a:graphicData").with("uri", uri).nest(g)),
            ]
        };
        match &o.kind {
            Kind::Shape(s) => {
                sp.push(geometry(s));
                sp.push(self.fill(&s.fill, o.opacity));
                if s.line.is_some() || o.ph.is_none() {
                    set_line(&mut sp, s.line, o.opacity, None)
                }
                if o.shadow {
                    set_shadow(&mut sp, true)
                }
                n.push(sp);
                let t = self.text("p:txBody", &s.body, None, o.opacity, false);
                n.push(t)
            }
            Kind::Picture(p) => {
                let mut f = el("p:blipFill").nest(el("a:stretch").nest(el("a:fillRect")));
                crop(&mut f, &p.crop);
                self.blip(&mut f, p, o.opacity, true);
                n.push(f);
                sp.push(prst(mask(p.mask), None));
                if p.line.is_some() {
                    set_line(&mut sp, p.line, 1., None)
                }
                if o.shadow {
                    set_shadow(&mut sp, true)
                }
                n.push(sp)
            }
            Kind::Wire(w) => {
                sp.push(prst(route(w.route), None));
                set_line(&mut sp, Some(w.line), o.opacity, Some((w.start, w.end)));
                if o.shadow {
                    set_shadow(&mut sp, true)
                }
                n.push(sp)
            }
            Kind::Table(t) => {
                let t = self.table(t, None);
                for c in frame(t, "http://schemas.openxmlformats.org/drawingml/2006/table") {
                    n.push(c)
                }
            }
            Kind::Chart(c) => {
                let id = self.chart(c, None)?;
                let c = el("c:chart").with("xmlns:c", NS_C).with("r:id", id);
                for c in frame(c, NS_C) {
                    n.push(c)
                }
            }
            Kind::Group(v) => {
                n.push(el("p:grpSpPr").nest(xfrm("a:xfrm", o.r, o, true)));
                for c in v {
                    n.push(self.object(c, true)?)
                }
            }
            Kind::Other { .. } => return Err("An unsupported object lost its source.".into()),
        }
        Ok(n)
    }
    /// Replaces the objects of a shape tree. Everything else in it stays.
    fn tree(
        &mut self,
        root: &mut Node,
        objs: &[Arc<Obj>],
        own: Vec<Node>,
        keep: &HashSet<u32>,
    ) -> Res<()> {
        let mut new = vec![];
        for o in objs {
            new.push(Content::Node(self.object(o, false)?))
        }
        let tree = root
            .child_mut("cSld")
            .and_then(|c| c.child_mut("spTree"))
            .ok_or("A slide has no content tree.")?;
        tree.children.retain(|c| match c {
            Content::Node(n) if is_object(n) => {
                let id = n
                    .elements()
                    .find(|c| c.local().starts_with("nv"))
                    .and_then(|v| v.child("cNvPr"))
                    .and_then(|c| c.num("id"));
                id.is_some_and(|i| keep.contains(&(i as u32)))
            }
            Content::Node(_) => true,
            Content::Text(_) => false,
        });
        let at = tree
            .children
            .iter()
            .rposition(|c| !matches!(c, Content::Node(c) if c.is("extLst")))
            .map_or(0, |i| i + 1);
        let v = own.into_iter().map(Content::Node).chain(new);
        tree.children.splice(at..at, v);
        Ok(())
    }
    fn set_bg(&mut self, root: &mut Node, bg: Option<&Fill>) {
        let f = bg
            .map(|f| el("p:bg").nest(el("p:bgPr").nest(self.fill(f, 1.)).nest(el("a:effectLst"))));
        if let Some(c) = root.child_mut("cSld") {
            remove(c, &["bg"]);
            if let Some(f) = f {
                c.children.insert(0, Content::Node(f))
            }
        }
    }
}
fn is_object(n: &Node) -> bool {
    matches!(
        n.local(),
        "sp" | "cxnSp" | "pic" | "graphicFrame" | "grpSp" | "AlternateContent"
    )
}
fn geometry(s: &Shape) -> Node {
    match &s.path {
        Some(f) => freeform(f),
        None => prst(&s.geom, s.adj),
    }
}
fn mask(m: Mask) -> &'static str {
    match m {
        Mask::Rect => "rect",
        Mask::Round => "roundRect",
        Mask::Ellipse => "ellipse",
    }
}
fn route(r: Route) -> &'static str {
    match r {
        Route::Straight => "straightConnector1",
        Route::Elbow => "bentConnector3",
        Route::Curve => "curvedConnector3",
    }
}
fn crop(f: &mut Node, c: &[f32; 4]) {
    remove(f, &["srcRect"]);
    if *c != [0.; 4] {
        let mut n = el("a:srcRect");
        for (k, v) in ["l", "t", "r", "b"].iter().zip(c) {
            if *v != 0. {
                n.set(k, k100(*v))
            }
        }
        place(f, n, &["blip"])
    }
}
fn joints(c: &mut Node, w: &Wire) {
    remove(c, &["stCxn", "endCxn"]);
    for (k, j) in [("a:endCxn", w.to), ("a:stCxn", w.from)] {
        if let Some(j) = j {
            place(
                c,
                el(k).with("id", j.obj).with("idx", j.site),
                &["cxnSpLocks"],
            )
        }
    }
}
/// Direction in which a merged cell is covered: across, down.
fn cover(t: &Table, i: usize, j: usize) -> (bool, bool) {
    for a in (0..=i).rev() {
        for b in (0..=j).rev() {
            let c = &t.rows[a].cells[b];
            if !c.merged && a + c.rows as usize > i && b + c.cols as usize > j {
                return (b < j, a < i);
            }
        }
    }
    (false, false)
}
fn namespaces(root: &mut Node) {
    for (k, v) in [("xmlns:a", NS_A), ("xmlns:r", NS_R), ("xmlns:p", NS_P)] {
        if !root.attrs.iter().any(|a| a.0 == k) {
            root.set(k, v)
        }
    }
}
fn blank_tree() -> Node {
    x(r#"<p:spTree xmlns:p="p" xmlns:a="a"><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree>"#).bare()
}
fn blank_root(tag: &str) -> Node {
    let mut n = el(tag);
    namespaces(&mut n);
    n.nest(el("p:cSld").nest(blank_tree()))
}
fn inherit_colors() -> Node {
    el("p:clrMapOvr").nest(el("a:masterClrMapping"))
}
fn deco_node(deck: &Deck, d: Deco, id: u32) -> Option<Node> {
    let r = deck.deco_rect(d)?;
    let mut o = shape("rect", r);
    o.id = id;
    o.name = "mb:deco".into();
    let nv = el("p:nvSpPr")
        .nest(el("p:cNvPr").with("id", id).with("name", "mb:deco"))
        .nest(el("p:cNvSpPr"))
        .nest(el("p:nvPr").with("userDrawn", 1));
    Some(
        el("p:sp")
            .nest(nv)
            .nest(
                el("p:spPr")
                    .nest(xfrm("a:xfrm", r, &o, false))
                    .nest(prst("rect", None))
                    .nest(solid(slot(ACCENT), 1.))
                    .nest(el("a:ln").nest(el("a:noFill"))),
            )
            .nest(
                el("p:txBody")
                    .nest(el("a:bodyPr"))
                    .nest(el("a:lstStyle"))
                    .nest(el("a:p").nest(el("a:endParaRPr").with("lang", "en-US"))),
            ),
    )
}
fn footer_nodes(out: &mut Out, index: usize, next: &mut u32) -> Vec<Node> {
    let deck = out.w.deck;
    let f = &deck.footer;
    // A single slide keeps the settings in hidden shapes when it does not show them.
    let hide = index == 0 && !f.first;
    if hide && deck.slides.len() > 1 {
        return vec![];
    }
    let (a, b) = render::footer_rects(deck);
    let mut v = vec![];
    let mut st = style(12.);
    st.color = Some(slot(MUTED));
    let mut put = |out: &mut Out, name: &str, r: Rect, text: &str, num: bool| {
        let mut s = st.clone();
        if num {
            s.object = FIELD_NUM
        }
        let mut o = text_box(r, "", 12.);
        o.name = name.into();
        o.id = *next;
        *next += 1;
        if let Some(b) = o.body_mut() {
            let f = ParaFmt {
                align: if num { Align::End } else { Align::Start },
                rtl: num.then_some(deck.rtl),
                ..Default::default()
            };
            *b = Body::new(text, s, f);
            b.anchor = Anchor::Middle;
            b.inset = [7.2, 0., 7.2, 0.]
        }
        if let Ok(mut n) = out.fresh(&o) {
            let c = n.child_mut("nvSpPr").and_then(|n| n.child_mut("cNvPr"));
            if let Some(c) = c.filter(|_| hide) {
                c.set("hidden", 1)
            }
            v.push(n)
        }
    };
    if !f.text.is_empty() {
        put(out, "mb:footer", a, &f.text, false)
    }
    if f.numbers {
        put(out, "mb:num", b, &digits(index + 1, deck.rtl), true)
    }
    v
}
fn transition(t: Trans, rtl: bool) -> Option<Node> {
    let dir = if rtl { "r" } else { "l" };
    let c = match t {
        Trans::None => return None,
        Trans::Fade => el("p:fade"),
        Trans::Push => el("p:push").with("dir", dir),
        Trans::Wipe => el("p:wipe").with("dir", dir),
        Trans::Zoom => el("p:zoom").with("dir", "in"),
        Trans::Cover => el("p:cover").with("dir", dir),
    };
    Some(el("p:transition").with("spd", "med").nest(c))
}
fn ids_in(objs: &[Arc<Obj>], out: &mut HashSet<u32>) {
    for o in objs {
        out.insert(o.id);
        if let Kind::Group(v) = &o.kind {
            ids_in(v, out)
        }
    }
}
/// Animation targets that no longer exist make PowerPoint repair the file.
fn check_timing(root: &mut Node, ids: &HashSet<u32>) {
    fn lost(n: &Node, ids: &HashSet<u32>) -> bool {
        n.attr("spid")
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|i| !ids.contains(&i))
            || n.elements().any(|c| lost(c, ids))
    }
    if root.child("timing").is_some_and(|t| lost(t, ids)) {
        remove(root, &["timing"])
    }
}

// ---- masters and layouts ----
fn theme_xml(p: &Palette, name: &str) -> Node {
    let mut c = el("a:clrScheme").with("name", "Minbar");
    for (k, i) in [
        ("dk1", 1),
        ("lt1", 0),
        ("dk2", 3),
        ("lt2", 2),
        ("accent1", 4),
        ("accent2", 5),
        ("accent3", 6),
        ("accent4", 7),
        ("accent5", 8),
        ("accent6", 9),
        ("hlink", 10),
        ("folHlink", 11),
    ] {
        c.push(el(&format!("a:{k}")).nest(color_node(p.colors[i], 1.)))
    }
    let font = |k: &str, f: &str| {
        el(k)
            .nest(el("a:latin").with("typeface", f))
            .nest(el("a:ea").with("typeface", ""))
            .nest(el("a:cs").with("typeface", f))
    };
    let ph = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let ln = |w: u32| {
        format!(
            r#"<a:ln w="{w}" cap="flat" cmpd="sng" algn="ctr">{ph}<a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>"#
        )
    };
    let ef = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    let fmt = x(&format!(
        r#"<a:fmtScheme xmlns:a="a" name="Minbar"><a:fillStyleLst>{ph}{ph}{ph}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{ef}{ef}{ef}</a:effectStyleLst><a:bgFillStyleLst>{ph}{ph}{ph}</a:bgFillStyleLst></a:fmtScheme>"#,
        ln(6350),
        ln(12700),
        ln(19050)
    ))
    .bare();
    el("a:theme").with("xmlns:a", NS_A).with("name", name).nest(
        el("a:themeElements")
            .nest(c)
            .nest(
                el("a:fontScheme")
                    .with("name", "Minbar")
                    .nest(font("a:majorFont", &p.head))
                    .nest(font("a:minorFont", &p.body)),
            )
            .nest(fmt),
    )
}
fn patch_theme(w: &mut W, m: &Master, old: &Master) {
    let (Some(part), Some(src)) = (&m.theme_part, &m.src) else {
        return;
    };
    let Some(mut t) = w.pkg.xml(part) else { return };
    let Some(e) = t.child_mut("themeElements") else {
        return;
    };
    if let Some(s) = e.child_mut("clrScheme") {
        for i in 0..12 {
            if m.pal.colors[i] == old.pal.colors[i] {
                continue;
            }
            let d = ["lt1", "dk1", "lt2", "dk2"].get(i).unwrap_or(&SLOTS[i]);
            let name = src
                .root
                .child("clrMap")
                .and_then(|c| c.attr(SLOTS[i]))
                .unwrap_or(d);
            if let Some(c) = s.child_mut(name) {
                c.children = vec![Content::Node(color_node(m.pal.colors[i], 1.))]
            }
        }
    }
    for (k, f, was) in [
        ("majorFont", &m.pal.head, &old.pal.head),
        ("minorFont", &m.pal.body, &old.pal.body),
    ] {
        if f == was {
            continue;
        }
        if let Some(n) = e.child_mut("fontScheme").and_then(|s| s.child_mut(k)) {
            for k in ["latin", "cs"] {
                if let Some(c) = n.child_mut(k) {
                    c.attrs = vec![("typeface".into(), f.to_string())]
                }
            }
        }
    }
    w.pkg.set(part, t.document())
}
/// Placeholder markup for a layout, with the inherited look in its list style.
fn layout_ph(out: &mut Out, o: &Obj) -> Res<Node> {
    let mut n = out.fresh(o)?;
    let Some(b) = o.body() else { return Ok(n) };
    let mut list = el("a:lstStyle");
    if let Some(l) = &b.levels {
        for (i, (s, f)) in l.iter().enumerate() {
            let p = Par {
                text: String::new(),
                runs: vec![(0, s.clone())],
                fmt: *f,
            };
            let mut pr = out.para_pr(&p, None, true);
            pr.name = format!("a:lvl{}pPr", i + 1);
            drop_attr(&mut pr, "lvl");
            let mut d = out.run_pr("a:defRPr", s, None, "", 1.);
            drop_attr(&mut d, "lang");
            pr.push(d);
            list.push(pr)
        }
    }
    let hint = match o.ph.as_ref().map(|p| p.role) {
        Some(PhRole::Title) => "Title",
        Some(PhRole::Picture) => "Picture",
        _ => "Text",
    };
    if let Some(t) = n.child_mut("txBody") {
        remove(t, &["lstStyle", "p"]);
        t.push(list);
        t.push(
            el("a:p").nest(
                el("a:r")
                    .nest(el("a:rPr").with("lang", "en-US"))
                    .nest(el("a:t").nest_text(hint)),
            ),
        )
    }
    Ok(n)
}
fn new_master(deck: &Deck, m: &Master, layouts: usize) -> Node {
    let (w, h) = (deck.w, deck.h);
    let mg = (w * 0.0667).round();
    let th = (h * 0.19).round();
    let ph = |id: u32, name: &str, kind: &str, idx: &str, y: f32, h: f32| {
        x(&format!(
            r#"<p:sp xmlns:p="p" xmlns:a="a"><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="{kind}"{idx}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
            emu(mg),
            emu(y),
            emu(w - 2. * mg),
            emu(h)
        ))
        .bare()
    };
    let mut n = blank_root("p:sldMaster");
    let _ = m;
    if let Some(t) = n.child_mut("cSld").and_then(|c| c.child_mut("spTree")) {
        t.push(ph(2, "Title Placeholder 1", "title", "", 36., th));
        t.push(ph(
            3,
            "Text Placeholder 2",
            "body",
            r#" idx="1""#,
            50. + th,
            h - 98. - th,
        ))
    }
    let mut map = el("p:clrMap");
    for (i, s) in SLOTS.iter().enumerate() {
        map.set(s, ["lt1", "dk1", "lt2", "dk2"].get(i).unwrap_or(s))
    }
    n.push(map);
    let mut l = el("p:sldLayoutIdLst");
    for i in 0..layouts {
        l.push(
            el("p:sldLayoutId")
                .with("id", 2_147_483_649u64 + i as u64)
                .with("r:id", format!("rId{}", i + 1)),
        )
    }
    n.push(l);
    let (algn, rtl) = if deck.rtl { ("r", 1) } else { ("l", 0) };
    let list = |tag: &str, sizes: &[u32], bullets: bool| {
        let mut s = format!(r#"<p:{tag} xmlns:p="p" xmlns:a="a">"#);
        for (i, z) in sizes.iter().enumerate() {
            let (m, ind, bu, bef, f) = if bullets {
                (
                    355_600 * (i + 1),
                    -355_600,
                    r#"<a:buFont typeface="Arial"/><a:buChar char="•"/>"#,
                    600,
                    "+mn",
                )
            } else {
                (
                    0,
                    0,
                    "<a:buNone/>",
                    0,
                    if tag == "titleStyle" { "+mj" } else { "+mn" },
                )
            };
            let i = i + 1;
            s += &format!(
                r#"<a:lvl{i}pPr marL="{m}" indent="{ind}" algn="{algn}" defTabSz="914400" rtl="{rtl}" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:lnSpc><a:spcPct val="100000"/></a:lnSpc><a:spcBef><a:spcPts val="{bef}"/></a:spcBef>{bu}<a:defRPr sz="{}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="{f}-lt"/><a:ea typeface="{f}-ea"/><a:cs typeface="{f}-cs"/></a:defRPr></a:lvl{i}pPr>"#,
                z * 100
            )
        }
        x(&(s + &format!("</p:{tag}>"))).bare()
    };
    n.nest(
        el("p:txStyles")
            .nest(list("titleStyle", &[38], false))
            .nest(list(
                "bodyStyle",
                &[26, 22, 20, 18, 16, 16, 16, 16, 16],
                true,
            ))
            .nest(list("otherStyle", &[18; 9], false)),
    )
}
/// Package for a deck that did not come from a file.
fn skeleton(w: &mut W) -> Res<()> {
    let deck = w.deck;
    w.default_kind("xml", "application/xml");
    w.default_kind(
        "rels",
        "application/vnd.openxmlformats-package.relationships+xml",
    );
    let mut root = Rels::load(&w.pkg, "");
    root.add(
        &format!("{REL}officeDocument"),
        "ppt/presentation.xml",
        false,
    );
    root.add(
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
        "docProps/core.xml",
        false,
    );
    root.add(
        &format!("{REL}extended-properties"),
        "docProps/app.xml",
        false,
    );
    root.save(&mut w.pkg);
    let title: String = deck.slides.first().map(|s| s.title()).unwrap_or_default();
    let core = el("cp:coreProperties")
        .with(
            "xmlns:cp",
            "http://schemas.openxmlformats.org/package/2006/metadata/core-properties",
        )
        .with("xmlns:dc", "http://purl.org/dc/elements/1.1/")
        .with("xmlns:dcterms", "http://purl.org/dc/terms/")
        .with("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance")
        .nest(el("dc:title").nest_text(title));
    w.pkg.set("docProps/core.xml", core.document());
    w.kind(
        "docProps/core.xml",
        "application/vnd.openxmlformats-package.core-properties+xml",
    );
    let app = el("Properties")
        .with(
            "xmlns",
            "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties",
        )
        .nest(el("Application").nest_text("Warraq Minbar"));
    w.pkg.set("docProps/app.xml", app.document());
    w.kind("docProps/app.xml", &format!("{DML}extended-properties+xml"));
    let mut pres = el("p:presentation");
    namespaces(&mut pres);
    pres.push(el("p:sldMasterIdLst"));
    pres.push(el("p:sldIdLst"));
    pres.push(el("p:sldSz"));
    pres.push(el("p:notesSz").with("cx", 6_858_000).with("cy", 9_144_000));
    let (algn, rtl) = if deck.rtl { ("r", 1) } else { ("l", 0) };
    pres.push(x(&format!(
        r#"<p:defaultTextStyle xmlns:p="p" xmlns:a="a"><a:defPPr><a:defRPr lang="en-US"/></a:defPPr><a:lvl1pPr marL="0" algn="{algn}" defTabSz="914400" rtl="{rtl}" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:defaultTextStyle>"#
    )).bare());
    let mut rels = Rels::load(&w.pkg, "ppt/presentation.xml");
    for (i, m) in deck.masters.iter().enumerate() {
        let part = format!("ppt/slideMasters/slideMaster{}.xml", i + 1);
        let theme = format!("ppt/theme/theme{}.xml", i + 1);
        let mine: Vec<_> = deck.layouts.iter().filter(|l| l.master == i).collect();
        let mut out = Out {
            rels: Rels::load(&w.pkg, &part),
            pal: m.pal.clone(),
            w: &mut *w,
        };
        let mut lay = vec![];
        for _ in &mine {
            let p = out.w.free("ppt/slideLayouts", "slideLayout", "xml");
            out.rels.add(&format!("{REL}slideLayout"), &p, false);
            lay.push(p)
        }
        out.rels.add(&format!("{REL}theme"), &theme, false);
        let mut n = new_master(deck, m, mine.len());
        out.set_bg(&mut n, Some(&m.bg));
        let mut own = vec![];
        own.extend(deco_node(deck, m.deco, 4));
        out.tree(&mut n, &m.objs, own, &HashSet::from([2, 3]))?;
        out.rels.save(&mut out.w.pkg);
        w.pkg.set(&part, n.document());
        w.kind(&part, &format!("{PML}slideMaster+xml"));
        w.pkg.set(&theme, theme_xml(&m.pal, "Minbar").document());
        w.kind(&theme, &format!("{DML}theme+xml"));
        for (l, p) in mine.iter().zip(&lay) {
            let mut out = Out {
                rels: Rels::load(&w.pkg, p),
                pal: m.pal.clone(),
                w: &mut *w,
            };
            out.rels.add(&format!("{REL}slideMaster"), &part, false);
            let mut n = blank_root("p:sldLayout");
            n.set(
                "type",
                match l.key {
                    "title" => "title",
                    "titleContent" => "obj",
                    "section" => "secHead",
                    "twoContent" => "twoObj",
                    "compare" => "twoTxTwoObj",
                    "titleOnly" => "titleOnly",
                    "blank" => "blank",
                    "picture" => "picTx",
                    _ => "cust",
                },
            );
            n.set("preserve", 1);
            let mut v = vec![];
            for o in &l.objs {
                v.push(if o.ph.is_some() {
                    layout_ph(&mut out, o)?
                } else {
                    out.fresh(o)?
                })
            }
            if let Some(c) = n.child_mut("cSld") {
                c.set("name", &l.name);
                if let Some(t) = c.child_mut("spTree") {
                    t.children.extend(v.into_iter().map(Content::Node))
                }
            }
            if l.bg.is_some() {
                out.set_bg(&mut n, l.bg.as_ref())
            }
            n.push(inherit_colors());
            out.rels.save(&mut out.w.pkg);
            w.pkg.set(p, n.document());
            w.kind(p, &format!("{PML}slideLayout+xml"))
        }
        let id = rels.add(&format!("{REL}slideMaster"), &part, false);
        if let Some(l) = pres.child_mut("sldMasterIdLst") {
            // Master and layout ids share one number space.
            let n = 2_147_483_648u64 + if i == 0 { 0 } else { 1000 * i as u64 };
            l.push(el("p:sldMasterId").with("id", n).with("r:id", id))
        }
    }
    let empty = |tag: &str| {
        let mut n = el(tag);
        namespaces(&mut n);
        n
    };
    for (name, root) in [
        ("presProps", empty("p:presentationPr")),
        ("viewProps", empty("p:viewPr")),
    ] {
        let p = format!("ppt/{name}.xml");
        w.pkg.set(&p, root.document());
        w.kind(&p, &format!("{PML}{name}+xml"));
        rels.add(&format!("{REL}{name}"), &p, false);
    }
    rels.add(&format!("{REL}theme"), "ppt/theme/theme1.xml", false);
    rels.save(&mut w.pkg);
    w.pkg.set("ppt/presentation.xml", pres.document());
    w.kind(
        "ppt/presentation.xml",
        &format!("{PML}presentation.main+xml"),
    );
    Ok(())
}
fn patch_frames(w: &mut W) -> Res<()> {
    let deck = w.deck;
    for m in &deck.masters {
        let (Some(src), Some(old)) = (&m.src, &m.orig) else {
            continue;
        };
        if **m == **old {
            continue;
        }
        if m.pal != old.pal {
            patch_theme(w, m, old)
        }
        if (&m.bg, m.deco) == (&old.bg, old.deco) && m.objs == old.objs {
            continue;
        }
        let mut root = src.root.clone();
        namespaces(&mut root);
        let mut out = Out {
            rels: Rels::load(&w.pkg, &src.part),
            pal: m.pal.clone(),
            w: &mut *w,
        };
        if m.bg != old.bg {
            out.set_bg(&mut root, Some(&m.bg))
        }
        let mut ids = HashSet::new();
        ids_in(&m.objs, &mut ids);
        let id = ids.iter().max().copied().unwrap_or(1) + 1;
        let own = deco_node(deck, m.deco, id).into_iter().collect();
        out.tree(&mut root, &m.objs, own, &HashSet::new())?;
        out.rels.save(&mut out.w.pkg);
        w.pkg.set(&src.part, root.document())
    }
    for l in &deck.layouts {
        let (Some(src), Some(old)) = (&l.src, &l.orig) else {
            continue;
        };
        if **l == **old {
            continue;
        }
        let mut root = src.root.clone();
        namespaces(&mut root);
        let mut out = Out {
            rels: Rels::load(&w.pkg, &src.part),
            pal: deck.masters[l.master].pal.clone(),
            w: &mut *w,
        };
        if l.bg != old.bg {
            out.set_bg(&mut root, l.bg.as_ref())
        }
        out.tree(&mut root, &l.objs, vec![], &HashSet::new())?;
        out.rels.save(&mut out.w.pkg);
        w.pkg.set(&src.part, root.document())
    }
    Ok(())
}
/// Style for tables made here, so other programs draw them the same way.
fn table_style(w: &mut W, rels: &mut Rels) {
    fn uses(v: &[Arc<Obj>]) -> bool {
        v.iter().any(|o| match &o.kind {
            Kind::Table(t) => t.look.id == LOOK_ID,
            Kind::Group(v) => uses(v),
            _ => false,
        })
    }
    let part = rels
        .v
        .iter()
        .find(|r| r.1.ends_with("/tableStyles"))
        .map(|r| r.2.clone());
    let need = w.deck.slides.iter().any(|s| uses(&s.objs));
    let mut root = part.as_ref().and_then(|p| w.pkg.xml(p)).unwrap_or_else(|| {
        el("a:tblStyleLst")
            .with("xmlns:a", NS_A)
            .with("def", "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}")
    });
    let have = root.elements().any(|s| s.attr("styleId") == Some(LOOK_ID));
    if part.is_some() && (!need || have) {
        return;
    }
    if need && !have {
        let l = own_look();
        let line = |k: &str| {
            let s = l.line.unwrap_or(Stroke {
                color: faint(),
                width: 1.,
                dash: Dash::Solid,
            });
            el(k).nest(
                el("a:ln")
                    .with("w", emu(s.width))
                    .with("cmpd", "sng")
                    .nest(solid(s.color, 1.)),
            )
        };
        let mut borders = el("a:tcBdr");
        for k in ["left", "right", "top", "bottom", "insideH", "insideV"] {
            borders.push(line(&format!("a:{k}")))
        }
        let fill = |c: Option<Color>| {
            el("a:fill").nest(c.map_or_else(|| el("a:noFill"), |c| solid(c, 1.)))
        };
        let ink = |c: Color| {
            el("a:tcTxStyle")
                .nest(
                    el("a:fontRef")
                        .with("idx", "minor")
                        .nest(el("a:prstClr").with("val", "black")),
                )
                .nest(color_node(c, 1.))
        };
        root.push(
            el("a:tblStyle")
                .with("styleId", LOOK_ID)
                .with("styleName", "Minbar")
                .nest(
                    el("a:wholeTbl")
                        .nest(ink(slot(INK)))
                        .nest(el("a:tcStyle").nest(borders).nest(fill(l.fill))),
                )
                .nest(el("a:band1H").nest(el("a:tcStyle").nest(el("a:tcBdr")).nest(fill(l.band))))
                .nest(
                    el("a:firstRow")
                        .nest(ink(l.header_ink.unwrap_or(Color::WHITE)).with("b", "on"))
                        .nest(el("a:tcStyle").nest(el("a:tcBdr")).nest(fill(l.header))),
                ),
        )
    }
    let p = part.unwrap_or_else(|| "ppt/tableStyles.xml".into());
    w.pkg.set(&p, root.document());
    w.kind(&p, &format!("{PML}tableStyles+xml"));
    rels.add(&format!("{REL}tableStyles"), &p, false);
}
fn note_lines(t: &str) -> Vec<Node> {
    t.split('\n')
        .map(|l| {
            let ar = has_arabic(l);
            let lang = if ar { "ar-SA" } else { "en-US" };
            let mut p = el("a:p");
            if ar {
                p.push(el("a:pPr").with("algn", "r").with("rtl", 1))
            }
            if l.is_empty() {
                p.nest(el("a:endParaRPr").with("lang", lang))
            } else {
                p.nest(
                    el("a:r")
                        .nest(el("a:rPr").with("lang", lang))
                        .nest(el("a:t").nest_text(l)),
                )
            }
        })
        .collect()
}
fn put_notes(root: &mut Node, text: &str) -> bool {
    let Some(id) = notes_body(root)
        .and_then(|b| b.path(&["nvSpPr", "cNvPr"]))
        .and_then(|c| c.attr("id"))
        .map(str::to_owned)
    else {
        return false;
    };
    let tree = root.child_mut("cSld").and_then(|c| c.child_mut("spTree"));
    for c in tree.into_iter().flat_map(|t| &mut t.children) {
        let Content::Node(n) = c else { continue };
        let hit = n.path(&["nvSpPr", "cNvPr"]).and_then(|c| c.attr("id")) == Some(&id);
        if hit {
            if n.child("txBody").is_none() {
                n.push(el("p:txBody").nest(el("a:bodyPr")).nest(el("a:lstStyle")))
            }
            if let Some(t) = n.child_mut("txBody") {
                remove(t, &["p"]);
                note_lines(text).into_iter().for_each(|l| t.push(l))
            }
            return true;
        }
    }
    false
}
fn notes_master(w: &mut W, pres: &mut Node, rels: &mut Rels) -> String {
    if let Some(r) = rels.v.iter().find(|r| r.1.ends_with("/notesMaster")) {
        return r.2.clone();
    }
    let part = w.free("ppt/notesMasters", "notesMaster", "xml");
    let theme = w.free("ppt/theme", "theme", "xml");
    let mut n = blank_root("p:notesMaster");
    let ph = |id: u32, name: &str, attrs: &str, y: i64, h: i64, extra: &str| {
        x(&format!(
            r#"<p:sp xmlns:p="p" xmlns:a="a"><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {attrs}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="{y}"/><a:ext cx="5486400" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>{extra}</p:sp>"#
        ))
        .bare()
    };
    if let Some(t) = n.child_mut("cSld").and_then(|c| c.child_mut("spTree")) {
        t.push(ph(
            2,
            "Slide Image Placeholder 1",
            r#"type="sldImg" idx="2""#,
            1_143_000,
            3_086_100,
            "",
        ));
        t.push(ph(
            3,
            "Notes Placeholder 2",
            r#"type="body" sz="quarter" idx="3""#,
            4_400_550,
            3_600_450,
            r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody>"#,
        ))
    }
    let mut map = el("p:clrMap");
    for (i, s) in SLOTS.iter().enumerate() {
        map.set(s, ["lt1", "dk1", "lt2", "dk2"].get(i).unwrap_or(s))
    }
    n.push(map);
    w.pkg.set(&part, n.document());
    w.kind(&part, &format!("{PML}notesMaster+xml"));
    let mut pal = PRESETS[0].palette();
    pal.colors[0] = Color::WHITE;
    pal.colors[1] = Color::BLACK;
    w.pkg.set(&theme, theme_xml(&pal, "Notes").document());
    w.kind(&theme, &format!("{DML}theme+xml"));
    let mut r = Rels::load(&w.pkg, &part);
    r.add(&format!("{REL}theme"), &theme, false);
    r.save(&mut w.pkg);
    let id = rels.add(&format!("{REL}notesMaster"), &part, false);
    let l = el("p:notesMasterIdLst").nest(el("p:notesMasterId").with("r:id", id));
    place(pres, l, &["sldMasterIdLst"]);
    part
}
fn slide(
    w: &mut W,
    i: usize,
    part: &str,
    first_use: bool,
    lay: &str,
    pres: &mut Node,
    prels: &mut Rels,
) -> Res<()> {
    let deck = w.deck;
    let s = &deck.slides[i];
    let marks = s.src.as_ref().is_some_and(|x| {
        x.root
            .path(&["cSld", "spTree"])
            .is_some_and(|t| t.elements().any(own_name))
    });
    let foot = !deck.footer.text.is_empty() || deck.footer.numbers;
    if let (true, Some(o)) = (first_use && !marks && !foot, &s.orig) {
        if **s == **o {
            return Ok(());
        }
    }
    let mut root = match &s.src {
        Some(x) => x.root.clone(),
        None => blank_root("p:sld").nest(inherit_colors()),
    };
    namespaces(&mut root);
    let mut rels = Rels::load(&w.pkg, part);
    if let (false, Some(x), Some(src)) = (first_use, &s.src, w.src) {
        rels.v = Rels::load(src, &x.part).v;
        rels.drop_kind("notesSlide");
        rels.dirty = true
    }
    let old = s.orig.as_deref();
    if old.is_none_or(|o| o.layout != s.layout) || rels.v.is_empty() {
        rels.drop_kind("slideLayout");
        rels.add(&format!("{REL}slideLayout"), lay, false);
    }
    let mut out = Out {
        rels,
        pal: deck.pal(s).clone(),
        w: &mut *w,
    };
    if old.is_none_or(|o| o.bg != s.bg) {
        out.set_bg(&mut root, s.bg.as_ref())
    }
    let mut next = s.next_id();
    let feet = footer_nodes(&mut out, i, &mut next);
    out.tree(&mut root, &s.objs, vec![], &HashSet::new())?;
    if let Some(t) = root.child_mut("cSld").and_then(|c| c.child_mut("spTree")) {
        let at = t
            .children
            .iter()
            .rposition(|c| !matches!(c, Content::Node(c) if c.is("extLst")))
            .map_or(0, |i| i + 1);
        t.children
            .splice(at..at, feet.into_iter().map(Content::Node));
    }
    if old.is_none_or(|o| o.trans != s.trans) {
        remove(&mut root, &["transition"]);
        root.children.retain(|c| {
            !matches!(c, Content::Node(n) if n.is("AlternateContent") && n.find("transition").is_some())
        });
        if let Some(t) = transition(s.trans, deck.rtl) {
            place(&mut root, t, &["cSld", "clrMapOvr"])
        }
    }
    if s.hide {
        root.set("show", 0)
    } else {
        drop_attr(&mut root, "show")
    }
    let mut ids = HashSet::new();
    ids_in(&s.objs, &mut ids);
    check_timing(&mut root, &ids);
    // ---- notes
    let had = out
        .rels
        .v
        .iter()
        .find(|r| r.1.ends_with("/notesSlide"))
        .map(|r| r.2.clone());
    let changed = !first_use || old.is_none_or(|o| o.notes != s.notes);
    if changed && (had.is_some() || !s.notes.is_empty()) {
        let done = had.as_ref().is_some_and(|p| {
            out.w.pkg.xml(p).is_some_and(|mut n| {
                let ok = put_notes(&mut n, &s.notes);
                if ok {
                    out.w.pkg.set(p, n.document())
                }
                ok
            })
        });
        if !done {
            out.rels.drop_kind("notesSlide");
            let master = notes_master(out.w, pres, prels);
            let p = out.w.free("ppt/notesSlides", "notesSlide", "xml");
            let mut n = blank_root("p:notes");
            if let Some(t) = n.child_mut("cSld").and_then(|c| c.child_mut("spTree")) {
                t.push(x(r#"<p:sp xmlns:p="p" xmlns:a="a"><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>"#).bare());
                t.push(x(r#"<p:sp xmlns:p="p" xmlns:a="a"><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/></p:txBody></p:sp>"#).bare())
            }
            put_notes(&mut n, &s.notes);
            n.push(inherit_colors());
            out.w.pkg.set(&p, n.document());
            out.w.kind(&p, &format!("{PML}notesSlide+xml"));
            let mut r = Rels::load(&out.w.pkg, &p);
            r.add(&format!("{REL}notesMaster"), &master, false);
            r.add(&format!("{REL}slide"), part, false);
            r.save(&mut out.w.pkg);
            out.rels.add(&format!("{REL}notesSlide"), &p, false);
        }
    }
    // Relationships of removed objects would keep their files alive.
    let mut used = HashSet::new();
    collect_ids(&root, &mut used);
    let n = out.rels.v.len();
    out.rels.v.retain(|r| {
        used.contains(&r.0)
            || ![
                "image",
                "chart",
                "hyperlink",
                "media",
                "video",
                "audio",
                "oleObject",
                "package",
            ]
            .iter()
            .any(|k| r.1.ends_with(&format!("/{k}")))
    });
    out.rels.dirty |= n != out.rels.v.len();
    out.rels.save(&mut out.w.pkg);
    w.pkg.set(part, root.document());
    w.kind(part, &format!("{PML}slide+xml"));
    Ok(())
}
fn own_name(n: &Node) -> bool {
    n.elements()
        .find(|c| c.local().starts_with("nv"))
        .and_then(|v| v.child("cNvPr"))
        .and_then(|c| c.attr("name"))
        .is_some_and(|s| s.starts_with("mb:"))
}
fn collect_ids(n: &Node, out: &mut HashSet<String>) {
    for a in n.attrs.iter().filter(|a| a.0.contains(':')) {
        out.insert(a.1.clone());
    }
    n.elements().for_each(|c| collect_ids(c, out))
}
fn reachable(pkg: &Package) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut todo: Vec<String> = vec![String::new()];
    while let Some(p) = todo.pop() {
        for r in pkg.rels(&p).into_iter().filter(|r| !r.external) {
            if pkg.parts.contains_key(&r.target) && seen.insert(r.target.clone()) {
                todo.push(r.target)
            }
        }
    }
    seen
}
/// Slide sections name slides by id. Removed slides leave them and new ones join their neighbour.
fn sections(pres: &mut Node, ids: &[u64]) {
    fn list(n: &mut Node) -> Option<&mut Node> {
        if n.is("sectionLst") {
            return Some(n);
        }
        n.children.iter_mut().find_map(|c| match c {
            Content::Node(c) => list(c),
            _ => None,
        })
    }
    let Some(l) = pres.child_mut("extLst").and_then(list) else {
        return;
    };
    let mut home: HashMap<u64, usize> = HashMap::new();
    let n = l.elements().filter(|s| s.is("section")).count();
    for (i, s) in l.elements().filter(|s| s.is("section")).enumerate() {
        for d in s.child("sldIdLst").into_iter().flat_map(|l| l.elements()) {
            if let Some(v) = d.num("id") {
                home.insert(v as u64, i);
            }
        }
    }
    let prefix = l.name.split_once(':').map_or("p14", |p| p.0).to_owned();
    let mut groups: Vec<Vec<u64>> = vec![vec![]; n.max(1)];
    let mut at = 0;
    for id in ids {
        at = home.get(id).copied().unwrap_or(at).max(at);
        groups[at].push(*id)
    }
    let mut i = 0;
    for c in &mut l.children {
        let Content::Node(s) = c else { continue };
        if !s.is("section") {
            continue;
        }
        let mut v = el(&format!("{prefix}:sldIdLst"));
        for id in &groups[i] {
            v.push(el(&format!("{prefix}:sldId")).with("id", id))
        }
        remove(s, &["sldIdLst"]);
        s.children.insert(0, Content::Node(v));
        i += 1
    }
}
pub fn pptx(deck: &Deck) -> Res<Vec<u8>> {
    let src = deck.source.as_deref();
    let pkg = src.cloned().unwrap_or_default();
    let types = pkg.xml("[Content_Types].xml").unwrap_or_else(|| {
        el("Types").with(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/content-types",
        )
    });
    let before = reachable(&pkg);
    let mut w = W {
        deck,
        pkg,
        src,
        types,
        media: HashMap::new(),
        used: HashSet::new(),
    };
    if src.is_some() {
        patch_frames(&mut w)?
    } else {
        skeleton(&mut w)?
    }
    let main = w
        .pkg
        .main_part()
        .filter(|m| w.pkg.parts.contains_key(m))
        .unwrap_or_else(|| "ppt/presentation.xml".into());
    let mut pres = w
        .pkg
        .xml(&main)
        .ok_or("The presentation part is missing.")?;
    namespaces(&mut pres);
    let was = pres.clone();
    let mut rels = Rels::load(&w.pkg, &main);
    // Parts of the layouts, in the order they were written or read.
    let lay: Vec<String> = match src {
        Some(_) => deck
            .layouts
            .iter()
            .map(|l| l.src.as_ref().map_or(String::new(), |s| s.part.to_string()))
            .collect(),
        None => (1..=deck.layouts.len())
            .map(|i| format!("ppt/slideLayouts/slideLayout{i}.xml"))
            .collect(),
    };
    let old: HashMap<String, Node> = pres
        .child("sldIdLst")
        .into_iter()
        .flat_map(|l| l.elements())
        .filter_map(|n| {
            let id = n.attr("r:id")?;
            let t = rels.v.iter().find(|r| r.0 == id)?;
            Some((t.2.clone(), n.clone()))
        })
        .collect();
    let mut top = old
        .values()
        .filter_map(|n| n.num("id"))
        .fold(255., f64::max) as u64;
    let mut list = el("p:sldIdLst");
    let mut ids = vec![];
    let mut taken = HashSet::new();
    for (i, s) in deck.slides.iter().enumerate() {
        let from = s.src.as_ref().map(|x| x.part.to_string());
        let first = src.is_some() && from.as_ref().is_some_and(|p| taken.insert(p.clone()));
        let part = match from {
            Some(p) if first => p,
            _ => w.free("ppt/slides", "slide", "xml"),
        };
        let l = lay
            .get(s.layout)
            .or(lay.first())
            .cloned()
            .unwrap_or_default();
        slide(&mut w, i, &part, first, &l, &mut pres, &mut rels)?;
        let node = match old.get(&part) {
            Some(n) if first => n.clone(),
            _ => {
                top += 1;
                let id = rels.add(&format!("{REL}slide"), &part, false);
                el("p:sldId").with("id", top).with("r:id", id)
            }
        };
        ids.push(node.num("id").unwrap_or(0.) as u64);
        list.push(node)
    }
    let kept: HashSet<&str> = list.elements().filter_map(|n| n.attr("r:id")).collect();
    let n = rels.v.len();
    rels.v
        .retain(|r| !r.1.ends_with("/slide") || kept.contains(r.0.as_str()));
    let lost = n != rels.v.len();
    // The result is always a plain presentation, which cannot hold macros.
    rels.v.retain(|r| !r.1.ends_with("/vbaProject"));
    rels.dirty |= n != rels.v.len();
    if lost {
        // Custom shows may name slides that are gone.
        remove(&mut pres, &["custShowLst"])
    }
    drop(kept);
    remove(&mut pres, &["sldIdLst"]);
    place(
        &mut pres,
        list,
        &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst"],
    );
    sections(&mut pres, &ids);
    let (cx, cy) = (emu(deck.w), emu(deck.h));
    if let Some(z) = pres.child_mut("sldSz") {
        let same = z.num("cx") == Some(cx as f64) && z.num("cy") == Some(cy as f64);
        // Rounding must not change the size of an opened file.
        let near = |k: &str, v: i64| z.num(k).is_some_and(|x| (x - v as f64).abs() < 64.);
        if !same && !(near("cx", cx) && near("cy", cy)) {
            *z = el("p:sldSz").with("cx", cx).with("cy", cy)
        }
    }
    flag(&mut pres, "rtl", deck.rtl);
    table_style(&mut w, &mut rels);
    rels.save(&mut w.pkg);
    if pres != was {
        w.pkg.set(&main, pres.document())
    }
    // Shows, templates and macro files keep their own kind otherwise, and PowerPoint refuses them.
    w.kind(&main, &format!("{PML}presentation.main+xml"));
    let after = reachable(&w.pkg);
    for p in before.difference(&after) {
        w.pkg.parts.remove(p);
        w.pkg.parts.remove(&rels_path(p));
    }
    let W {
        mut types, mut pkg, ..
    } = w;
    types.children.retain(|c| match c {
        Content::Node(n) if n.is("Override") => n
            .attr("PartName")
            .is_some_and(|p| pkg.get(p.trim_start_matches('/')).is_some()),
        _ => true,
    });
    // Defaults come first in the schema's usual order.
    pkg.set("[Content_Types].xml", types.document());
    pkg.write()
}
