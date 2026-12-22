//! Opens .pptx files and the old plain text format. Everything in a file is untrusted: sizes are
//! bounded, missing parts have defaults, and markup this editor does not model stays on [`Raw`].
use crate::layouts;
use crate::model::*;
use crate::shapes;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use warraq_ooxml::{Node, Package, Rel};
use warraq_ui::edit::{Flow, RichPara};
use warraq_ui::gfx::{Dash, Gradient};
use warraq_ui::text::{first_strong, Align, Style};
use warraq_ui::theme::{rect, rgb, Color, Rect};

pub const EMU: f64 = 12700.;
const DEPTH: usize = 24;
fn emu(v: Option<f64>) -> Option<f32> {
    v.map(|v| ((v / EMU) as f32).clamp(-100_000., 100_000.))
}
fn pct(n: &Node, k: &str) -> Option<f32> {
    let s = n.attr(k)?;
    let v = match s.strip_suffix('%') {
        Some(s) => s.trim().parse::<f32>().ok()? / 100.,
        None => s.trim().parse::<f32>().ok()? / 100_000.,
    };
    v.is_finite().then(|| v.clamp(-100., 100.))
}
fn on(n: &Node, k: &str) -> Option<bool> {
    n.attr(k).map(|v| matches!(v, "1" | "true" | "on"))
}

/// Theme and colour map of one master, seen from a slide or layout.
struct Look0 {
    /// Theme slot name behind each entry of [`SLOTS`].
    map: Vec<String>,
    /// Colour map override of a slide or layout.
    over: Option<HashMap<String, String>>,
    fills: Vec<Node>,
    lines: Vec<Node>,
    backs: Vec<Node>,
}
impl Look0 {
    fn slot(&self, name: &str) -> Option<u8> {
        let i = SLOTS.iter().position(|s| *s == name);
        let theme = match (&self.over, i) {
            (Some(o), Some(_)) => o.get(name).map(|s| s.as_str()).unwrap_or(name),
            (None, Some(i)) => return Some(i as u8),
            (_, None) => name,
        };
        self.map.iter().position(|m| m == theme).map(|i| i as u8)
    }
}
fn preset(name: &str) -> Color {
    rgb(match name {
        "white" => 0xFFFFFF,
        "red" => 0xFF0000,
        "green" => 0x008000,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "cyan" | "aqua" => 0x00FFFF,
        "magenta" | "fuchsia" => 0xFF00FF,
        "gray" | "grey" => 0x808080,
        "lightGray" | "ltGray" => 0xD3D3D3,
        "darkGray" | "dkGray" => 0xA9A9A9,
        "orange" => 0xFFA500,
        "purple" => 0x800080,
        "navy" => 0x000080,
        "maroon" => 0x800000,
        "teal" => 0x008080,
        "silver" => 0xC0C0C0,
        _ => 0,
    })
}
/// First colour element among the children of `n`.
fn color(n: &Node, l: &Look0, ph: Option<Color>) -> Option<Color> {
    let c = n.elements().find(|c| c.local().ends_with("Clr"))?;
    let base = match c.local() {
        "srgbClr" => {
            rgb(u32::from_str_radix(c.attr("val")?.trim_start_matches('#'), 16).ok()? & 0xFFFFFF)
        }
        "sysClr" => match c.attr("lastClr") {
            Some(v) => rgb(u32::from_str_radix(v, 16).ok()? & 0xFFFFFF),
            None if c.attr("val") == Some("window") => Color::WHITE,
            None => Color::BLACK,
        },
        "schemeClr" => match c.attr("val")? {
            "phClr" => ph?,
            s => slot(l.slot(s)?),
        },
        "prstClr" => preset(c.attr("val")?),
        "scrgbClr" => {
            let f = |k| pct(c, k).unwrap_or(0.).clamp(0., 1.).powf(1. / 2.2);
            Color {
                r: f("r"),
                g: f("g"),
                b: f("b"),
                a: 1.,
            }
        }
        "hslClr" => from_hsl(
            c.num("hue").unwrap_or(0.) as f32 / 60_000.,
            pct(c, "sat").unwrap_or(0.),
            pct(c, "lum").unwrap_or(0.),
            1.,
        ),
        _ => return None,
    };
    let (mut lum, mut off, mut alpha, mut sat) = (1., 0., 1., 1.);
    for m in c.elements() {
        let v = pct(m, "val").unwrap_or(1.);
        match m.local() {
            "lumMod" => (lum, off) = (lum * v, off * v),
            "lumOff" => off += v,
            "shade" => (lum, off) = (lum * v, off * v),
            "tint" => (lum, off) = (lum * v, off * v + 1. - v),
            "alpha" => alpha *= v,
            "satMod" => sat *= v,
            _ => {}
        }
    }
    let alpha = alpha.clamp(0., 1.);
    Some(if base.a < 0. {
        slot_mod(
            base.r as u8,
            base.g * lum,
            base.b * lum + off,
            -base.a * alpha,
        )
    } else if (lum, off, sat) != (1., 0., 1.) {
        let (h, s, li) = to_hsl(base);
        from_hsl(h, s * sat, li * lum + off, base.a * alpha)
    } else {
        base.alpha(base.a * alpha)
    })
}
fn alpha_of(c: Color) -> f32 {
    c.a.abs()
}
fn with_alpha(c: Color, a: f32) -> Color {
    Color {
        a: if c.a < 0. { -a.max(0.01) } else { a },
        ..c
    }
}
fn dash(n: &Node) -> Dash {
    match n.val("prstDash") {
        Some("dash" | "sysDash") => Dash::Dash,
        Some("dot" | "sysDot") => Dash::Dot,
        Some("dashDot" | "lgDashDot" | "lgDashDotDot" | "sysDashDot" | "sysDashDotDot") => {
            Dash::DashDot
        }
        Some("lgDash") => Dash::LongDash,
        _ => Dash::Solid,
    }
}

/// Paragraph look while it is inherited. Alignment stays physical until the direction is known.
#[derive(Clone)]
struct Lv {
    s: Style,
    f: ParaFmt,
    /// l, r, c or j
    algn: char,
    rtl: bool,
}
type Lvs = Vec<Lv>;
fn finish(l: &Lv, f: &mut ParaFmt, text: &str, deck_rtl: bool) {
    f.align = match l.algn {
        'c' => Align::Center,
        'j' => Align::Justify,
        a if (a == 'r') == l.rtl => Align::Start,
        _ => Align::End,
    };
    // Margins equal to this editor's own steps follow later level changes.
    let own = ParaFmt { margin: None, ..*f }.indents();
    if f.margin
        .is_some_and(|m| (m.0 - own.0).abs() < 0.05 && (m.0 + m.1 - own.1).abs() < 0.05)
    {
        f.margin = None
    }
    let auto = first_strong(text).unwrap_or(deck_rtl);
    f.rtl = (auto != l.rtl).then_some(l.rtl)
}

/// Where inherited formatting comes from.
#[derive(Clone)]
struct Holder {
    role: PhRole,
    idx: u32,
    kind: Option<String>,
    frame: Option<(Rect, f32, bool, bool)>,
    levels: Lvs,
    body: BodyFmt,
    fill: Option<Fill>,
    line: Option<Option<Stroke>>,
}
#[derive(Clone)]
struct BodyFmt {
    anchor: Anchor,
    inset: [f32; 4],
    fit: Fit,
    wrap: bool,
    vert: u16,
}
impl Default for BodyFmt {
    fn default() -> Self {
        BodyFmt {
            anchor: Anchor::Top,
            inset: INSETS,
            fit: Fit::None,
            wrap: true,
            vert: 0,
        }
    }
}
struct R {
    pkg: Package,
    rtl: bool,
    media: RefCell<HashMap<String, Arc<Media>>>,
    styles: HashMap<String, Arc<Look>>,
    losses: RefCell<Vec<(String, String)>>,
    default: Lvs,
}
/// One part being read.
struct Part<'a> {
    r: &'a R,
    name: Arc<str>,
    rels: Vec<Rel>,
    look: &'a Look0,
    pal: &'a Palette,
    holders: &'a [Holder],
    other: &'a Lvs,
    ids: RefCell<HashSet<u32>>,
    count: RefCell<usize>,
}
impl R {
    fn loss(&self, en: &str, ar: &str) {
        let mut v = self.losses.borrow_mut();
        if !v.iter().any(|x| x.0 == en) {
            v.push((en.into(), ar.into()))
        }
    }
    fn media(&self, part: &str) -> Option<Arc<Media>> {
        if let Some(m) = self.media.borrow().get(part) {
            return Some(m.clone());
        }
        let bytes = self.pkg.get(part)?.to_vec();
        let ext = part
            .rsplit_once('.')
            .map_or("", |p| p.1)
            .to_ascii_lowercase();
        let m = Arc::new(Media {
            bytes,
            ext,
            part: Some(part.into()),
        });
        self.media.borrow_mut().insert(part.into(), m.clone());
        Some(m)
    }
}
impl Part<'_> {
    fn rel(&self, id: Option<&str>) -> Option<&Rel> {
        let id = id?;
        self.rels.iter().find(|r| r.id == id)
    }
    fn blip(&self, n: &Node) -> Option<Arc<Media>> {
        let r = self.rel(n.attr("r:embed").or(n.attr("embed")))?;
        if r.external {
            return None;
        }
        self.r.media(&r.target)
    }
    fn link(&self, n: Option<&Node>) -> Option<Arc<str>> {
        let r = self.rel(n?.attr("r:id"))?;
        let low = r.target.to_ascii_lowercase();
        (r.external
            && ["http:", "https:", "mailto:", "tel:"]
                .iter()
                .any(|k| low.starts_with(k)))
        .then(|| r.target.as_str().into())
    }
    fn fill(&self, n: &Node, ph: Option<Color>) -> Option<Fill> {
        n.elements().find_map(|f| {
            Some(match f.local() {
                "noFill" => Fill::None,
                "solidFill" => Fill::Solid(color(f, self.look, ph)?),
                "gradFill" => {
                    let mut stops: Vec<(f32, Color)> = f
                        .child("gsLst")
                        .into_iter()
                        .flat_map(|l| l.elements())
                        .take(64)
                        .filter_map(|g| {
                            Some((pct(g, "pos")?.clamp(0., 1.), color(g, self.look, ph)?))
                        })
                        .collect();
                    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                    match stops.len() {
                        0 => return None,
                        1 => Fill::Solid(stops[0].1),
                        _ => Fill::Gradient(Gradient {
                            stops,
                            angle: f
                                .child("lin")
                                .and_then(|l| l.num("ang"))
                                .map_or(90., |a| (a / 60_000.) as f32),
                        }),
                    }
                }
                "blipFill" => Fill::Picture(self.blip(f.child("blip")?)?),
                "pattFill" => Fill::Solid(color(f.child("fgClr")?, self.look, ph)?),
                _ => return None,
            })
        })
    }
    fn stroke(&self, n: &Node, base: Option<Stroke>, ph: Option<Color>) -> Option<Stroke> {
        let color = match self.fill(n, ph) {
            Some(Fill::None) => return None,
            Some(Fill::Solid(c)) => c,
            Some(Fill::Gradient(g)) => g.stops[0].1,
            _ => base?.color,
        };
        Some(Stroke {
            color,
            width: emu(n.num("w"))
                .or(base.map(|b| b.width))
                .unwrap_or(0.75)
                .max(0.05),
            dash: if n.child("prstDash").is_some() {
                dash(n)
            } else {
                base.map_or(Dash::Solid, |b| b.dash)
            },
        })
    }
    /// Fill and line from `p:style` references into the theme.
    fn themed(&self, sp: &Node) -> (Option<Fill>, Option<Stroke>, Option<Color>) {
        let Some(s) = sp.child("style") else {
            return (None, None, None);
        };
        let get = |k: &str, list: &[Node]| {
            let r = s.child(k)?;
            let i = r.num("idx")? as usize;
            let c = color(r, self.look, None);
            Some((list.get(i.checked_sub(1)?)?.clone(), c))
        };
        let fill = get("fillRef", &self.look.fills).and_then(|(n, c)| {
            self.fill(
                &Node {
                    children: vec![warraq_ooxml::Content::Node(n)],
                    ..warraq_ooxml::el("a:x")
                },
                c,
            )
        });
        let line = get("lnRef", &self.look.lines).and_then(|(n, c)| self.stroke(&n, None, c));
        let ink = s.child("fontRef").and_then(|f| color(f, self.look, None));
        (fill, line, ink)
    }
    fn run_style(&self, n: Option<&Node>, base: &Style) -> Style {
        let mut s = base.clone();
        let Some(n) = n else { return s };
        if let Some(z) = n.num("sz") {
            s.size = (z / 100.).clamp(1., 4000.) as f32
        }
        if let Some(b) = on(n, "b") {
            s.weight = if b { 700 } else { 400 }
        }
        if let Some(i) = on(n, "i") {
            s.italic = i
        }
        if let Some(u) = n.attr("u") {
            s.underline = u != "none"
        }
        if let Some(u) = n.attr("strike") {
            s.strike = u != "noStrike"
        }
        if let Some(b) = pct(n, "baseline") {
            s.script = if b > 0. {
                1
            } else if b < 0. {
                -1
            } else {
                0
            }
        }
        if let Some(v) = n.num("spc") {
            s.spacing = (v / 100.).clamp(-50., 200.) as f32
        }
        match self.fill(n, None) {
            Some(Fill::Solid(c)) => s.color = Some(c),
            Some(Fill::Gradient(g)) => s.color = Some(g.stops[0].1),
            _ => {}
        }
        if let Some(h) = n.child("highlight") {
            s.highlight = color(h, self.look, None)
        }
        let face = |k: &str| {
            n.child(k)
                .and_then(|f| f.attr("typeface"))
                .filter(|f| !f.is_empty())
        };
        let font = |f: &str| -> Arc<str> {
            match f {
                "+mj-lt" | "+mj-cs" | "+mj-ea" => HEAD_FONT.into(),
                "+mn-lt" | "+mn-cs" | "+mn-ea" => BODY_FONT.into(),
                f => f.into(),
            }
        };
        let (latin, cs) = (face("latin"), face("cs"));
        if let Some(f) = latin.or(cs) {
            s.family = font(f)
        }
        s
    }
    /// The font for Arabic letters is a separate setting in the file.
    fn script_font(&self, n: Option<&Node>, text: &str, s: &mut Style) {
        let arabic = text.chars().any(|c| ('\u{600}'..='\u{8ff}').contains(&c));
        if let Some(f) = n
            .filter(|_| arabic)
            .and_then(|n| n.child("cs"))
            .and_then(|f| f.attr("typeface"))
            .filter(|f| !f.is_empty() && !f.starts_with('+'))
        {
            s.family = f.into()
        }
    }
    fn para_fmt(&self, n: &Node, l: &mut Lv) {
        if let Some(a) = n.attr("algn") {
            l.algn = match a {
                "ctr" => 'c',
                "just" | "dist" | "justLow" | "thaiDist" => 'j',
                "r" => 'r',
                _ => 'l',
            }
        }
        if let Some(r) = on(n, "rtl") {
            l.rtl = r
        }
        let f = &mut l.f;
        let (m, i) = f.indents();
        let old = f.margin.unwrap_or((m, i - m));
        let (m, i) = (
            emu(n.num("marL")).or(emu(n.num("marR"))),
            emu(n.num("indent")),
        );
        if m.is_some() || i.is_some() {
            f.margin = Some((m.unwrap_or(old.0).clamp(0., 4000.), i.unwrap_or(old.1)))
        }
        if let Some(s) = n.child("lnSpc") {
            if let Some(v) = s.child("spcPct").and_then(|p| pct(p, "val")) {
                (f.line, f.exact) = (
                    if (v - 1.).abs() < 0.001 {
                        0.
                    } else {
                        v.clamp(0.1, 20.)
                    },
                    0.,
                )
            } else if let Some(v) = s.child("spcPts").and_then(|p| p.num("val")) {
                (f.line, f.exact) = (0., (v / 100.).clamp(1., 2000.) as f32)
            }
        }
        let size = l.s.size;
        let gap = |k: &str| {
            let s = n.child(k)?;
            if let Some(v) = s.child("spcPts").and_then(|p| p.num("val")) {
                return Some((v / 100.).clamp(0., 2000.) as f32);
            }
            let v = s.child("spcPct").and_then(|p| pct(p, "val"))?;
            Some((v.clamp(0., 20.) * size * 1.2 * 10.).round() / 10.)
        };
        if let Some(v) = gap("spcBef") {
            f.before = v
        }
        if let Some(v) = gap("spcAft") {
            f.after = v
        }
        for b in n.elements() {
            match b.local() {
                "buNone" => f.bullet = Bullet::None,
                "buChar" => {
                    f.bullet = Bullet::Char(match b.attr("char").and_then(|c| c.chars().next()) {
                        // Symbol fonts use private codes and letters for common marks.
                        Some('\u{f0b7}' | '\u{f06c}' | '\u{b7}') | None => '•',
                        Some('\u{f0a7}' | '§') => '▪',
                        Some('\u{f0d8}' | 'Ø') => '➢',
                        Some('\u{f0fc}' | 'ü') => '✓',
                        Some('\u{f0e0}' | 'à') => '→',
                        Some(c) => c,
                    })
                }
                "buBlip" => f.bullet = Bullet::Char('•'),
                "buAutoNum" => {
                    f.bullet = match b.attr("type").unwrap_or("") {
                        t if t.starts_with("alpha") => Bullet::Alpha,
                        t if t.starts_with("roman") => Bullet::Roman,
                        t if t.starts_with("arabicIndic") => Bullet::NumAr,
                        "arabic1Minus" | "arabic2Minus" => Bullet::Abjad,
                        _ => Bullet::Num,
                    }
                }
                _ => {}
            }
        }
    }
    fn level_list(&self, n: Option<&Node>, base: &Lvs) -> Lvs {
        let mut v = base.clone();
        let Some(n) = n else { return v };
        let all = n.child("defPPr");
        for (i, l) in v.iter_mut().enumerate() {
            for p in all.into_iter().chain(n.child(&format!("lvl{}pPr", i + 1))) {
                l.s = self.run_style(p.child("defRPr"), &l.s);
                self.para_fmt(p, l)
            }
        }
        v
    }
    fn body_fmt(&self, n: Option<&Node>, base: &BodyFmt) -> BodyFmt {
        let mut b = base.clone();
        let Some(n) = n else { return b };
        for (i, k) in ["lIns", "tIns", "rIns", "bIns"].iter().enumerate() {
            if let Some(v) = emu(n.num(k)) {
                b.inset[i] = v.clamp(0., 2000.)
            }
        }
        match n.attr("anchor") {
            Some("ctr") => b.anchor = Anchor::Middle,
            Some("b") => b.anchor = Anchor::Bottom,
            Some(_) => b.anchor = Anchor::Top,
            None => {}
        }
        if let Some(w) = n.attr("wrap") {
            b.wrap = w != "none"
        }
        match n.attr("vert") {
            Some("vert" | "eaVert" | "wordArtVert") => b.vert = 90,
            Some("vert270") => b.vert = 270,
            Some(_) => b.vert = 0,
            None => {}
        }
        for c in n.elements() {
            match c.local() {
                "normAutofit" => b.fit = Fit::Shrink,
                "spAutoFit" => b.fit = Fit::Grow,
                "noAutofit" => b.fit = Fit::None,
                _ => {}
            }
        }
        b
    }
    fn paras(&self, n: Option<&Node>, levels: &Lvs) -> Text {
        let mut out: Vec<Par> = vec![];
        for p in n
            .into_iter()
            .flat_map(|n| n.elements())
            .filter(|p| p.is("p"))
            .take(20_000)
        {
            let ppr = p.child("pPr");
            let lvl = ppr.and_then(|x| x.num("lvl")).unwrap_or(0.).clamp(0., 8.) as u8;
            let mut l = levels[lvl as usize].clone();
            l.f.level = lvl;
            if let Some(x) = ppr {
                l.s = self.run_style(x.child("defRPr"), &l.s);
                self.para_fmt(x, &mut l)
            }
            let mut par: Option<Par> = None;
            let mut put = |t: &str, s: Style| match &mut par {
                Some(p) => p.push(t, s),
                None if !t.is_empty() => par = Some(RichPara::new(t, s, ParaFmt::default())),
                None => {}
            };
            for r in p.elements() {
                let rpr = r.child("rPr");
                match r.local() {
                    "r" | "fld" => {
                        let t = r.child("t").map(|t| t.text()).unwrap_or_default();
                        let mut t = t.replace(['\n', '\r', '\u{b}'], " ");
                        let mut s = self.run_style(rpr, &l.s);
                        self.script_font(rpr, &t, &mut s);
                        s.link = self.link(rpr.and_then(|x| x.child("hlinkClick")));
                        if r.is("fld") && r.attr("type") == Some("slidenum") {
                            s.object = FIELD_NUM;
                            if t.is_empty() {
                                t = "#".into()
                            }
                        }
                        put(&t, s)
                    }
                    "br" => put(&BREAK.to_string(), self.run_style(rpr, &l.s)),
                    _ => {}
                }
            }
            let mut par = par.unwrap_or_else(|| {
                RichPara::new(
                    "",
                    self.run_style(p.child("endParaRPr"), &l.s),
                    ParaFmt::default(),
                )
            });
            par.fmt = l.f;
            finish(&l, &mut par.fmt, &par.text, self.r.rtl);
            out.push(par)
        }
        if out.is_empty() {
            let l = &levels[0];
            let mut p = RichPara::new("", l.s.clone(), l.f);
            finish(l, &mut p.fmt, "", self.r.rtl);
            out.push(p)
        }
        Flow { paras: out }
    }
    fn body(&self, n: Option<&Node>, levels: &Lvs, base: &BodyFmt) -> Body {
        let levels = self.level_list(n.and_then(|n| n.child("lstStyle")), levels);
        let f = self.body_fmt(n.and_then(|n| n.child("bodyPr")), base);
        let shared: Levels = levels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let mut f = l.f;
                f.level = i as u8;
                finish(l, &mut f, "", self.r.rtl);
                f.rtl = None;
                (l.s.clone(), f)
            })
            .collect();
        Body {
            flow: self.paras(n, &levels),
            anchor: f.anchor,
            inset: f.inset,
            fit: f.fit,
            wrap: f.wrap,
            vert: f.vert,
            levels: Some(Arc::new(shared)),
        }
    }
    fn holder(&self, ph: &Ph) -> Option<&Holder> {
        let h = self.holders;
        let kind = ph.kind.as_deref();
        h.iter()
            .find(|x| {
                x.idx == ph.idx && x.role == ph.role && (ph.idx != 0 || x.kind.as_deref() == kind)
            })
            .or_else(|| {
                h.iter()
                    .find(|x| x.role == ph.role && ph.role != PhRole::Body)
            })
            .or_else(|| h.iter().find(|x| x.idx == ph.idx && ph.idx != 0))
            .or_else(|| {
                let want = if ph.role == PhRole::Subtitle {
                    PhRole::Body
                } else {
                    ph.role
                };
                h.iter().find(|x| x.role == want)
            })
    }
    fn id(&self, n: Option<&Node>) -> u32 {
        let mut ids = self.ids.borrow_mut();
        let id = n
            .and_then(|n| n.num("id"))
            .map_or(0, |v| v.clamp(0., 2_000_000_000.) as u32);
        if id > 0 && ids.insert(id) {
            return id;
        }
        let id = ids.iter().max().map_or(2, |m| m + 1);
        ids.insert(id);
        id
    }
    fn object(&self, n: &Node, map: &Map, depth: usize) -> Option<Obj> {
        {
            let mut c = self.count.borrow_mut();
            *c += 1;
            if *c > MAX_OBJS || depth > DEPTH {
                self.r.loss(
                    "Some slides have too many objects. Only the first ones are shown.",
                    "بعض الشرائح فيها عناصر كثيرة جداً. لا يظهر إلا أولها.",
                );
                return None;
            }
        }
        if n.is("AlternateContent") {
            return self.alternate(n, map, depth);
        }
        let nv = n.elements().find(|c| c.local().starts_with("nv"))?;
        let c = nv.child("cNvPr");
        let pr = nv.child("nvPr");
        let ph = pr.and_then(|p| p.child("ph")).map(ph);
        let holder = ph.as_ref().and_then(|p| self.holder(p));
        let sp = n.child("spPr").or(n.child("grpSpPr"));
        let xfrm = n.child("xfrm").or(sp.and_then(|s| s.child("xfrm")));
        let frame = xfrm.map(xf).or(holder.and_then(|h| h.frame));
        let (r, rot, fh, fv) = frame.unwrap_or((rect(0., 0., 0., 0.), 0., false, false));
        let r = map.rect(r);
        let mut o = Obj::new("", r, Kind::Group(vec![]));
        o.id = self.id(c);
        o.name = c.and_then(|c| c.attr("name")).unwrap_or("").into();
        o.alt = c.and_then(|c| c.attr("descr")).unwrap_or("").into();
        o.hidden = c.and_then(|c| on(c, "hidden")) == Some(true);
        (o.rot, o.flip_h, o.flip_v) = (rot, fh, fv);
        o.link = self.link(c.and_then(|c| c.child("hlinkClick")));
        o.lock = nv
            .elements()
            .filter_map(|x| x.elements().find(|l| l.local().ends_with("Locks")))
            .any(|l| on(l, "noMove") == Some(true));
        o.shadow = sp
            .and_then(|s| s.path(&["effectLst", "outerShdw"]))
            .is_some();
        o.kind = match n.local() {
            "sp" => self.shape(n, sp, holder, &ph),
            "cxnSp" => self.wire(n, sp),
            "pic" => self.picture(n, sp, &mut o.opacity),
            "graphicFrame" => self.frame(n, &mut o.r)?,
            "grpSp" => {
                let g = Map::group(xfrm, map);
                let kids: Vec<_> = n
                    .elements()
                    .filter(|c| is_shape(c))
                    .filter_map(|c| self.object(c, &g, depth + 1))
                    .map(Arc::new)
                    .collect();
                Kind::Group(kids)
            }
            _ => return None,
        };
        o.ph = ph;
        lift_opacity(&mut o);
        if matches!(o.kind, Kind::Wire(_)) && n.is("sp") {
            o.shadow = false
        }
        let raw = Raw {
            node: n.clone(),
            orig: o.clone(),
            part: self.name.clone(),
        };
        o.raw = Some(Arc::new(raw));
        Some(o)
    }
    /// Newer content with a fallback, kept whole and shown through the fallback.
    fn alternate(&self, n: &Node, map: &Map, depth: usize) -> Option<Obj> {
        let pick = |k: &str| n.child(k).and_then(|c| c.elements().find(|c| is_shape(c)));
        let node = pick("Fallback").or_else(|| pick("Choice"))?;
        let inner = self.object(node, map, depth + 1)?;
        let preview = node.find("blip").and_then(|b| self.blip(b)).filter(|_| {
            !matches!(inner.kind, Kind::Shape(_)) || node.path(&["spPr", "blipFill"]).is_some()
        });
        let mut o = Obj {
            kind: Kind::Other {
                label: inner.name.clone(),
                preview,
            },
            opacity: 1.,
            shadow: false,
            link: None,
            ph: None,
            ..inner
        };
        o.raw = None;
        o.raw = Some(Arc::new(Raw {
            node: n.clone(),
            orig: o.clone(),
            part: self.name.clone(),
        }));
        Some(o)
    }
    fn shape(&self, n: &Node, sp: Option<&Node>, h: Option<&Holder>, ph: &Option<Ph>) -> Kind {
        let (fill0, line0, ink) = self.themed(n);
        let fill = sp
            .and_then(|s| self.fill(s, None))
            .or(h.and_then(|h| h.fill.clone()))
            .or(fill0)
            .unwrap_or(Fill::None);
        let base = h.and_then(|h| h.line).unwrap_or(line0);
        let line = match sp.and_then(|s| s.child("ln")) {
            Some(l) => self.stroke(l, base, None),
            None => base,
        };
        let geom = sp.and_then(|s| s.child("prstGeom"));
        let prst = geom.and_then(|g| g.attr("prst")).unwrap_or("rect");
        let text_box = ph.is_some()
            || n.path(&["nvSpPr", "cNvSpPr"]).and_then(|c| on(c, "txBox")) == Some(true);
        let tx = n.child("txBody");
        if matches!(prst, "line" | "straightConnector1") && !text_box {
            if let Some(l) = line {
                return Kind::Wire(Wire {
                    line: l,
                    route: Route::Straight,
                    start: tip(sp, "headEnd"),
                    end: tip(sp, "tailEnd"),
                    from: None,
                    to: None,
                });
            }
        }
        let path = sp.and_then(|s| s.child("custGeom")).and_then(custom);
        let mut levels = match h {
            Some(h) => h.levels.clone(),
            None => self.other.clone(),
        };
        if let Some(c) = ink {
            levels.iter_mut().for_each(|l| l.s.color = Some(c))
        }
        let mut b = h.map(|h| h.body.clone()).unwrap_or_default();
        if ph.is_none() && !text_box && tx.is_some_and(|t| t.path(&["bodyPr"]).is_none()) {
            b.anchor = Anchor::Middle
        }
        Kind::Shape(Shape {
            geom: prst.into(),
            adj: geom.and_then(|g| adjust(g, prst)),
            path: path.map(Arc::new),
            fill,
            line,
            text_box,
            body: self.body(tx, &levels, &b),
        })
    }
    fn wire(&self, n: &Node, sp: Option<&Node>) -> Kind {
        let (_, base, _) = self.themed(n);
        let base = base.or(Some(Stroke {
            color: slot(INK),
            width: 0.75,
            dash: Dash::Solid,
        }));
        let line = match sp.and_then(|s| s.child("ln")) {
            Some(l) => self.stroke(l, base, None),
            None => base,
        };
        let joint = |k: &str| {
            let c = n.path(&["nvCxnSpPr", "cNvCxnSpPr", k])?;
            let site = c.num("idx")?;
            Some(Joint {
                obj: c.num("id")?.max(0.) as u32,
                // Other shapes number their sites differently; `checked_joints` verifies this.
                site: if (0. ..4.).contains(&site) {
                    site as u8
                } else {
                    return None;
                },
            })
        };
        let prst = sp
            .and_then(|s| s.child("prstGeom"))
            .and_then(|g| g.attr("prst"))
            .unwrap_or("line");
        Kind::Wire(Wire {
            line: line.unwrap_or(Stroke {
                color: slot_mod(INK, 1., 0., 0.01),
                width: 0.1,
                dash: Dash::Solid,
            }),
            route: if prst.starts_with("bent") {
                Route::Elbow
            } else if prst.starts_with("curved") {
                Route::Curve
            } else {
                Route::Straight
            },
            start: tip(sp, "headEnd"),
            end: tip(sp, "tailEnd"),
            from: joint("stCxn"),
            to: joint("endCxn"),
        })
    }
    fn picture(&self, n: &Node, sp: Option<&Node>, opacity: &mut f32) -> Kind {
        let f = n.child("blipFill");
        let blip = f.and_then(|f| f.child("blip"));
        let media = blip.and_then(|b| self.blip(b));
        if media.is_none() && blip.is_some_and(|b| b.attr("r:link").is_some()) {
            self.r.loss(
                "Linked pictures that are not stored in the file are not shown. Their links are kept.",
                "الصور المرتبطة غير المحفوظة في الملف لا تظهر، وتبقى روابطها.",
            )
        }
        if let Some(a) = blip
            .and_then(|b| b.child("alphaModFix"))
            .and_then(|a| pct(a, "amt"))
        {
            *opacity = a.clamp(0.01, 1.)
        }
        let mut crop = [0.; 4];
        if let Some(s) = f.and_then(|f| f.child("srcRect")) {
            for (i, k) in ["l", "t", "r", "b"].iter().enumerate() {
                crop[i] = pct(s, k).unwrap_or(0.).clamp(-10., 0.99)
            }
            if crop[0] + crop[2] > 0.99 || crop[1] + crop[3] > 0.99 {
                crop = [0.; 4]
            }
        }
        let prst = sp
            .and_then(|s| s.child("prstGeom"))
            .and_then(|g| g.attr("prst"));
        Kind::Picture(Picture {
            media,
            crop,
            mask: match prst {
                Some("ellipse") => Mask::Ellipse,
                Some("roundRect") => Mask::Round,
                _ => Mask::Rect,
            },
            line: sp
                .and_then(|s| s.child("ln"))
                .and_then(|l| self.stroke(l, None, None)),
        })
    }
    fn frame(&self, n: &Node, r: &mut Rect) -> Option<Kind> {
        let name = n
            .path(&["nvGraphicFramePr", "cNvPr"])
            .and_then(|c| c.attr("name"))
            .unwrap_or("");
        let data = n.path(&["graphic", "graphicData"])?;
        if let Some(t) = data.child("tbl") {
            if let Some(t) = self.table(t) {
                r.w = t.cols.iter().sum();
                r.h = t.height();
                return Some(Kind::Table(t));
            }
        }
        if data.attr("uri").is_some_and(|u| u.ends_with("/2006/chart")) {
            let c = data.child("chart").and_then(|c| self.rel(c.attr("r:id")));
            let theme = |s: &str| self.look.slot(s).map(|i| self.pal.colors[i as usize]);
            if let Some(c) = c
                .and_then(|c| self.r.pkg.get(&c.target))
                .and_then(|x| warraq_chart::read(x, &theme))
            {
                return Some(Kind::Chart(Arc::new(c)));
            }
        }
        Some(Kind::Other {
            label: name.into(),
            preview: data.find("blip").and_then(|b| self.blip(b)),
        })
    }
    fn table(&self, t: &Node) -> Option<Table> {
        let pr = t.child("tblPr");
        let cols: Vec<f32> = t
            .child("tblGrid")?
            .elements()
            .filter(|c| c.is("gridCol"))
            .take(MAX_COLS)
            .map(|c| emu(c.num("w")).unwrap_or(60.).clamp(1., 10_000.))
            .collect();
        if t.elements().filter(|r| r.is("tr")).count() > MAX_ROWS
            || t.child("tblGrid")
                .is_some_and(|g| g.elements().count() > MAX_COLS)
        {
            // Too large to edit safely; keep the markup and show a frame.
            return None;
        }
        let id = pr
            .and_then(|p| p.child("tableStyleId"))
            .map(|i| i.text().trim().to_owned())
            .unwrap_or_default();
        let look = self
            .r
            .styles
            .get(&id)
            .cloned()
            .unwrap_or_else(|| known_look(&id));
        let base = BodyFmt::default();
        let rows: Vec<Row> = t
            .elements()
            .filter(|r| r.is("tr"))
            .map(|r| Row {
                h: emu(r.num("h")).unwrap_or(20.).clamp(1., 10_000.),
                cells: r
                    .elements()
                    .filter(|c| c.is("tc"))
                    .take(cols.len())
                    .map(|c| {
                        let p = c.child("tcPr");
                        let mut b = self.body(c.child("txBody"), &self.r.default, &base);
                        if let Some(p) = p {
                            for (i, k) in ["marL", "marT", "marR", "marB"].iter().enumerate() {
                                if let Some(v) = emu(p.num(k)) {
                                    b.inset[i] = v.clamp(0., 1000.)
                                }
                            }
                            b.anchor = match p.attr("anchor") {
                                Some("ctr") => Anchor::Middle,
                                Some("b") => Anchor::Bottom,
                                _ => Anchor::Top,
                            };
                            b.vert = match p.attr("vert") {
                                Some("vert" | "eaVert") => 90,
                                Some("vert270") => 270,
                                _ => 0,
                            }
                        }
                        let edge = |k: &str| {
                            p.and_then(|p| p.child(k))
                                .map(|l| self.stroke(l, None, None))
                        };
                        Cell {
                            body: b,
                            fill: p.and_then(|p| self.fill(p, None)),
                            edges: [edge("lnL"), edge("lnT"), edge("lnR"), edge("lnB")],
                            cols: c.num("gridSpan").unwrap_or(1.).clamp(1., 60.) as u16,
                            rows: c.num("rowSpan").unwrap_or(1.).clamp(1., 200.) as u16,
                            merged: false,
                        }
                    })
                    .collect(),
            })
            .collect();
        if cols.is_empty() || rows.is_empty() {
            return None;
        }
        let flag = |k: &str| pr.and_then(|p| on(p, k)) == Some(true);
        let mut t = Table {
            cols,
            rows,
            header: flag("firstRow"),
            band: flag("bandRow"),
            rtl: flag("rtl"),
            look,
        };
        t.repair();
        Some(t)
    }
    /// Objects of a shape tree in drawing order.
    fn tree(&self, root: &Node) -> Vec<Arc<Obj>> {
        let Some(t) = root.path(&["cSld", "spTree"]) else {
            return vec![];
        };
        let map = Map {
            x: (1., 0.),
            y: (1., 0.),
        };
        let mut v: Vec<Arc<Obj>> = t
            .elements()
            .filter(|n| is_shape(n))
            .filter_map(|n| self.object(n, &map, 0))
            .map(Arc::new)
            .collect();
        checked_joints(&mut v);
        v
    }
    fn background(&self, root: &Node) -> Option<Fill> {
        let b = root.path(&["cSld", "bg"])?;
        if let Some(p) = b.child("bgPr") {
            return self.fill(p, None);
        }
        let r = b.child("bgRef")?;
        let c = color(r, self.look, None);
        let i = r.num("idx")? as usize;
        let list = if i > 1000 {
            &self.look.backs[..]
        } else {
            &self.look.fills[..]
        };
        let n = list.get((i % 1000).checked_sub(1)?);
        n.and_then(|n| {
            let hold = Node {
                children: vec![warraq_ooxml::Content::Node(n.clone())],
                ..warraq_ooxml::el("a:x")
            };
            self.fill(&hold, c)
        })
        .or(c.map(Fill::Solid))
    }
}
/// Joints must match the drawn line, or attaching would move it.
fn checked_joints(v: &mut [Arc<Obj>]) {
    let sites: HashMap<u32, [warraq_ui::theme::Point; 4]> = v
        .iter()
        .map(|o| (o.id, [0, 1, 2, 3].map(|i| o.site(i))))
        .collect();
    for o in v.iter_mut() {
        let (a, b) = o.ends();
        let Kind::Wire(w) = &o.kind else { continue };
        if w.from.is_none() && w.to.is_none() {
            continue;
        }
        let ok = |j: Option<Joint>, p: warraq_ui::theme::Point| {
            j.filter(|j| {
                sites.get(&j.obj).is_some_and(|s| {
                    let s = s[j.site as usize];
                    (s.x - p.x).abs() < 1.5 && (s.y - p.y).abs() < 1.5
                })
            })
        };
        let (f, t) = (ok(w.from, a), ok(w.to, b));
        if (f, t) == (w.from, w.to) {
            continue;
        }
        let o = Arc::make_mut(o);
        if let Kind::Wire(w) = &mut o.kind {
            (w.from, w.to) = (f, t)
        }
        if let Some(raw) = o.raw.take() {
            o.raw = Some(Arc::new(Raw {
                node: raw.node.clone(),
                orig: o.clone(),
                part: raw.part.clone(),
            }))
        }
    }
}
/// Equal transparency on every part of a shape is one setting in this editor.
fn lift_opacity(o: &mut Obj) {
    let mut all: Vec<f32> = vec![];
    let mut each = |c: Color| all.push(alpha_of(c));
    match &o.kind {
        Kind::Shape(s) => {
            match &s.fill {
                Fill::Solid(c) => each(*c),
                Fill::Gradient(g) => g.stops.iter().for_each(|s| each(s.1)),
                _ => {}
            }
            s.line.iter().for_each(|l| each(l.color));
            for p in s.body.flow.paras.iter().filter(|p| !p.is_empty()) {
                p.runs.iter().filter_map(|r| r.1.color).for_each(&mut each)
            }
        }
        Kind::Wire(w) => each(w.line.color),
        _ => {}
    }
    let a = all.first().copied().unwrap_or(1.);
    if a >= 0.999 || a < 0.02 || all.iter().any(|x| (x - a).abs() > 0.002) {
        return;
    }
    o.opacity = a;
    match &mut o.kind {
        Kind::Shape(s) => {
            match &mut s.fill {
                Fill::Solid(c) => *c = with_alpha(*c, 1.),
                Fill::Gradient(g) => g.stops.iter_mut().for_each(|s| s.1 = with_alpha(s.1, 1.)),
                _ => {}
            }
            if let Some(l) = &mut s.line {
                l.color = with_alpha(l.color, 1.)
            }
            for r in s.body.flow.paras.iter_mut().flat_map(|p| &mut p.runs) {
                r.1.color = r.1.color.map(|c| with_alpha(c, 1.))
            }
        }
        Kind::Wire(w) => w.line.color = with_alpha(w.line.color, 1.),
        _ => {}
    }
}
fn is_shape(n: &Node) -> bool {
    matches!(
        n.local(),
        "sp" | "cxnSp" | "pic" | "graphicFrame" | "grpSp" | "AlternateContent"
    )
}
fn ph(n: &Node) -> Ph {
    let kind = n.attr("type");
    Ph {
        role: match kind {
            Some("title" | "ctrTitle") => PhRole::Title,
            Some("subTitle") => PhRole::Subtitle,
            Some("pic" | "clipArt") => PhRole::Picture,
            Some("sldNum") => PhRole::Number,
            Some("ftr") => PhRole::Footer,
            Some("dt") => PhRole::Date,
            Some("body" | "obj") | None => PhRole::Body,
            Some("chart" | "tbl" | "dgm" | "media") => PhRole::Body,
            _ => PhRole::Other,
        },
        idx: n.num("idx").map_or(0, |v| v.clamp(0., 4e9) as u32),
        kind: kind.map(Into::into),
    }
}
fn xf(x: &Node) -> (Rect, f32, bool, bool) {
    let g = |c: &str, k: &str| emu(x.child(c).and_then(|n| n.num(k))).unwrap_or(0.);
    (
        rect(
            g("off", "x"),
            g("off", "y"),
            g("ext", "cx").max(0.),
            g("ext", "cy").max(0.),
        ),
        (x.num("rot").unwrap_or(0.) / 60_000.).rem_euclid(360.) as f32,
        on(x, "flipH") == Some(true),
        on(x, "flipV") == Some(true),
    )
}
/// Scale and offset from group coordinates to the slide.
struct Map {
    x: (f32, f32),
    y: (f32, f32),
}
impl Map {
    fn rect(&self, r: Rect) -> Rect {
        rect(
            r.x * self.x.0 + self.x.1,
            r.y * self.y.0 + self.y.1,
            r.w * self.x.0,
            r.h * self.y.0,
        )
    }
    fn group(x: Option<&Node>, up: &Map) -> Map {
        let Some(x) = x else {
            return Map { ..*up };
        };
        let to = up.rect(xf(x).0);
        let g = |c: &str, k: &str| emu(x.child(c).and_then(|n| n.num(k)));
        let from = rect(
            g("chOff", "x").unwrap_or(0.),
            g("chOff", "y").unwrap_or(0.),
            g("chExt", "cx").unwrap_or(0.),
            g("chExt", "cy").unwrap_or(0.),
        );
        let axis = |a: f32, w: f32, b: f32, v: f32| {
            let k = if w > 0. && v > 0. {
                (v / w).clamp(1e-4, 1e4)
            } else {
                1.
            };
            (k, b - a * k)
        };
        Map {
            x: axis(from.x, from.w, to.x, to.w),
            y: axis(from.y, from.h, to.y, to.h),
        }
    }
}
fn tip(sp: Option<&Node>, k: &str) -> Tip {
    let t = sp
        .and_then(|s| s.path(&["ln", k]))
        .and_then(|e| e.attr("type"));
    match t {
        None | Some("none") => Tip::None,
        Some("oval" | "diamond") => Tip::Dot,
        Some(_) => Tip::Arrow,
    }
}
fn adjust(g: &Node, prst: &str) -> Option<f32> {
    if shapes::path(prst, 10., 10., None).1 {
        return None;
    }
    let f = g.child("avLst")?.elements().next()?.attr("fmla")?;
    let v: f32 = f.strip_prefix("val")?.trim().parse().ok()?;
    (v.is_finite()).then(|| (v / 100_000.).clamp(-10., 10.))
}

/// Evaluates the guide formulas of a freeform and collects its outline.
fn custom(n: &Node) -> Option<Freeform> {
    let paths = n.child("pathLst")?;
    let first = paths.elements().next()?;
    let (w, h) = (first.num("w").unwrap_or(0.), first.num("h").unwrap_or(0.));
    let (w, h) = (if w > 0. { w } else { 1. }, if h > 0. { h } else { 1. });
    let mut v: HashMap<String, f64> = HashMap::new();
    let s = w.min(h);
    for (k, x) in [
        ("w", w),
        ("h", h),
        ("l", 0.),
        ("t", 0.),
        ("r", w),
        ("b", h),
        ("hc", w / 2.),
        ("vc", h / 2.),
        ("ss", s),
        ("ls", w.max(h)),
        ("cd2", 10_800_000.),
        ("cd4", 5_400_000.),
        ("cd8", 2_700_000.),
        ("3cd4", 16_200_000.),
        ("3cd8", 8_100_000.),
        ("5cd8", 13_500_000.),
        ("7cd8", 18_900_000.),
    ] {
        v.insert(k.into(), x);
    }
    for i in [2, 3, 4, 5, 6, 8, 10, 12, 16, 32] {
        let k = i as f64;
        v.insert(format!("wd{i}"), w / k);
        v.insert(format!("hd{i}"), h / k);
        v.insert(format!("ssd{i}"), s / k);
    }
    let get = |v: &HashMap<String, f64>, s: &str| -> f64 {
        s.parse().ok().or_else(|| v.get(s).copied()).unwrap_or(0.)
    };
    let guides = ["avLst", "gdLst"]
        .iter()
        .filter_map(|k| n.child(k))
        .flat_map(|l| l.elements())
        .take(2000);
    for g in guides {
        let (Some(name), Some(f)) = (g.attr("name"), g.attr("fmla")) else {
            continue;
        };
        let p: Vec<&str> = f.split_whitespace().collect();
        let a = |i: usize| p.get(i).map_or(0., |s| get(&v, s));
        let rad = |x: f64| (x / 60_000.).to_radians();
        let ang = |y: f64, x: f64| y.atan2(x).to_degrees() * 60_000.;
        let div = |x: f64, y: f64| if y == 0. { 0. } else { x / y };
        let x = match p.first().copied().unwrap_or("") {
            "val" => a(1),
            "*/" => div(a(1) * a(2), a(3)),
            "+-" => a(1) + a(2) - a(3),
            "+/" => div(a(1) + a(2), a(3)),
            "?:" => {
                if a(1) > 0. {
                    a(2)
                } else {
                    a(3)
                }
            }
            "abs" => a(1).abs(),
            "sqrt" => a(1).max(0.).sqrt(),
            "max" => a(1).max(a(2)),
            "min" => a(1).min(a(2)),
            "mod" => (a(1).powi(2) + a(2).powi(2) + a(3).powi(2)).sqrt(),
            "pin" => a(2).max(a(1)).min(a(3)),
            "sin" => a(1) * rad(a(2)).sin(),
            "cos" => a(1) * rad(a(2)).cos(),
            "tan" => a(1) * rad(a(2)).tan(),
            "at2" => ang(a(2), a(1)),
            "sat2" => a(1) * a(3).atan2(a(2)).sin(),
            "cat2" => a(1) * a(3).atan2(a(2)).cos(),
            _ => 0.,
        };
        v.insert(name.into(), if x.is_finite() { x } else { 0. });
    }
    let mut segs = vec![];
    for p in paths.elements().filter(|p| p.is("path")).take(200) {
        let (pw, ph) = (p.num("w").unwrap_or(0.), p.num("h").unwrap_or(0.));
        let k = (
            if pw > 0. { w / pw } else { 1. },
            if ph > 0. { h / ph } else { 1. },
        );
        let at = |n: &Node| {
            let g = |a: &str| n.attr(a).map_or(0., |s| get(&v, s));
            ((g("x") * k.0) as f32, (g("y") * k.1) as f32)
        };
        let mut cur = (0f32, 0f32);
        for c in p.elements() {
            if segs.len() > 50_000 {
                break;
            }
            let q: Vec<(f32, f32)> = c
                .elements()
                .filter(|x| x.is("pt"))
                .take(3)
                .map(at)
                .collect();
            match (c.local(), &q[..]) {
                ("moveTo", [a, ..]) => {
                    segs.push(Pen::Move(a.0, a.1));
                    cur = *a
                }
                ("lnTo", [a, ..]) => {
                    segs.push(Pen::Line(a.0, a.1));
                    cur = *a
                }
                ("cubicBezTo", [a, b, c]) => {
                    segs.push(Pen::Cubic([a.0, a.1, b.0, b.1, c.0, c.1]));
                    cur = *c
                }
                ("quadBezTo", [a, b, ..]) => {
                    let m = |p: f32, q: f32| p + (q - p) * 2. / 3.;
                    segs.push(Pen::Cubic([
                        m(cur.0, a.0),
                        m(cur.1, a.1),
                        m(b.0, a.0),
                        m(b.1, a.1),
                        b.0,
                        b.1,
                    ]));
                    cur = *b
                }
                ("arcTo", _) => {
                    let g = |a: &str| c.attr(a).map_or(0., |s| get(&v, s));
                    let (rx, ry) = (g("wR") * k.0, g("hR") * k.1);
                    let (st, sw) = (
                        g("stAng") / 60_000.,
                        g("swAng").clamp(-2.16e7, 2.16e7) / 60_000.,
                    );
                    if rx.abs() < 1e-6 || ry.abs() < 1e-6 {
                        continue;
                    }
                    // Angles are visual; convert them to the ellipse parameter.
                    let par = |a: f64| {
                        let (s, c) = a.to_radians().sin_cos();
                        (rx * s).atan2(ry * c)
                    };
                    let t0 = par(st);
                    let o = (cur.0 as f64 - rx * t0.cos(), cur.1 as f64 - ry * t0.sin());
                    let n = (sw.abs() / 45.).ceil().max(1.) as usize;
                    let d = sw.to_radians() / n as f64;
                    let e = 4. / 3. * (d / 4.).tan();
                    let mut t = t0;
                    for _ in 0..n {
                        let u = t + d;
                        let p = |t: f64, k: f64| {
                            (
                                (o.0 + rx * (t.cos() - k * t.sin())) as f32,
                                (o.1 + ry * (t.sin() + k * t.cos())) as f32,
                            )
                        };
                        let (a, b, c) = (p(t, e), p(u, -e), p(u, 0.));
                        segs.push(Pen::Cubic([a.0, a.1, b.0, b.1, c.0, c.1]));
                        cur = c;
                        t = u
                    }
                }
                ("close", _) => segs.push(Pen::Close),
                _ => {}
            }
        }
    }
    (!segs.is_empty()).then_some(Freeform {
        w: w as f32,
        h: h as f32,
        segs,
    })
}

/// Looks PowerPoint knows by id without storing them in the file.
fn known_look(id: &str) -> Arc<Look> {
    if id.eq_ignore_ascii_case(LOOK_ID) {
        return own_look();
    }
    let plain = Look {
        id: id.into(),
        fill: None,
        band: None,
        header: None,
        header_ink: None,
        header_bold: false,
        ink: None,
        line: None,
    };
    let rule = |c| {
        Some(Stroke {
            color: c,
            width: 1.,
            dash: Dash::Solid,
        })
    };
    Arc::new(match id {
        "" | "{2D5ABB26-0587-4C30-8999-92F81FD0307C}" => plain,
        "{5940675A-B579-460E-94D1-54222C63F5DA}" => Look {
            line: rule(slot(INK)),
            ..plain
        },
        _ => {
            let n = match id {
                "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}" => 5,
                "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}" => 6,
                "{00A15C55-8517-42AA-B614-E9B94910E393}" => 7,
                "{7DF18680-E054-41AD-8BC1-D1AEF772440D}" => 8,
                "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}" => 9,
                "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}" => INK,
                _ => ACCENT,
            };
            Look {
                fill: Some(slot_mod(n, 0.2, 0.8, 1.)),
                band: Some(slot_mod(n, 0.4, 0.6, 1.)),
                header: Some(slot(n)),
                header_ink: Some(slot(BG)),
                header_bold: true,
                ink: Some(slot(INK)),
                line: rule(slot(BG)),
                ..plain
            }
        }
    })
}
/// Table styles stored in the file.
fn table_styles(p: &Part, root: &Node) -> HashMap<String, Arc<Look>> {
    let mut out = HashMap::new();
    for s in root.elements().filter(|s| s.is("tblStyle")).take(500) {
        let Some(id) = s.attr("styleId") else {
            continue;
        };
        let cell = |k: &str| {
            let c = s.child(k)?.child("tcStyle")?;
            match p.fill(c.child("fill")?, None)? {
                Fill::Solid(c) => Some(c),
                Fill::Gradient(g) => Some(g.stops[0].1),
                _ => None,
            }
        };
        let text = |k: &str| s.child(k)?.child("tcTxStyle");
        let line = s
            .path(&["wholeTbl", "tcStyle", "tcBdr"])
            .and_then(|b| b.child("insideH").or(b.child("top")))
            .and_then(|b| p.stroke(b.child("ln")?, None, None));
        out.insert(
            id.to_owned(),
            Arc::new(Look {
                id: id.into(),
                fill: cell("wholeTbl"),
                band: cell("band1H"),
                header: cell("firstRow"),
                header_ink: text("firstRow").and_then(|t| color(t, p.look, None)),
                header_bold: text("firstRow").and_then(|t| on(t, "b")) == Some(true),
                ink: text("wholeTbl").and_then(|t| color(t, p.look, None)),
                line,
            }),
        );
    }
    out
}
fn base_levels(size: f32) -> Lvs {
    (0..9)
        .map(|i| Lv {
            s: style(size),
            f: ParaFmt {
                level: i,
                ..Default::default()
            },
            algn: 'l',
            rtl: false,
        })
        .collect()
}
fn holders(p: &Part, root: &Node, txt: &dyn Fn(PhRole) -> Lvs) -> Vec<Holder> {
    let Some(t) = root.path(&["cSld", "spTree"]) else {
        return vec![];
    };
    t.elements()
        .filter(|n| n.is("sp") || n.is("pic") || n.is("graphicFrame"))
        .filter_map(|n| {
            let nv = n.elements().find(|c| c.local().starts_with("nv"))?;
            let h = ph(nv.child("nvPr")?.child("ph")?);
            let up = p.holder(&h);
            let sp = n.child("spPr");
            let tx = n.child("txBody");
            let base = up.map_or_else(|| txt(h.role), |u| u.levels.clone());
            let x = n.child("xfrm").or(sp.and_then(|s| s.child("xfrm")));
            Some(Holder {
                frame: x.map(xf).or(up.and_then(|u| u.frame)),
                levels: p.level_list(tx.and_then(|t| t.child("lstStyle")), &base),
                body: p.body_fmt(
                    tx.and_then(|t| t.child("bodyPr")),
                    &up.map(|u| u.body.clone()).unwrap_or_default(),
                ),
                fill: sp
                    .and_then(|s| p.fill(s, None))
                    .or(up.and_then(|u| u.fill.clone())),
                line: sp
                    .and_then(|s| s.child("ln"))
                    .map(|l| p.stroke(l, None, None))
                    .or(up.and_then(|u| u.line)),
                role: h.role,
                idx: h.idx,
                kind: h.kind,
            })
        })
        .collect()
}
fn over_map(root: &Node) -> Option<HashMap<String, String>> {
    let m = root.path(&["clrMapOvr", "overrideClrMapping"])?;
    Some(m.attrs.iter().cloned().collect())
}
struct MasterCtx {
    look: Look0,
    pal: Palette,
    holders: Vec<Holder>,
    other: Lvs,
}
/// Slide decoration and footers written by this editor or the web version.
fn own(o: &Obj) -> bool {
    o.name.starts_with("mb:")
}

pub fn pptx(bytes: &[u8]) -> Result<Deck, String> {
    let pkg = Package::read(bytes)?;
    let main = pkg
        .main_part()
        .filter(|m| pkg.get(m).is_some())
        .or_else(|| {
            pkg.get("ppt/presentation.xml")
                .map(|_| "ppt/presentation.xml".into())
        })
        .ok_or("The file has no presentation inside.")?;
    let pres = pkg.xml(&main).ok_or("The presentation is damaged.")?;
    if !pres.is("presentation") {
        return Err("The file is not a PowerPoint presentation.".into());
    }
    let size = pres.child("sldSz");
    let dim = |k: &str, d: f32| {
        emu(size.and_then(|s| s.num(k)))
            .filter(|v| *v >= 24.)
            .unwrap_or(d)
            .min(4100.)
    };
    let (w, h) = (dim("cx", 960.), dim("cy", 540.));
    let rels = pkg.rels(&main);
    let listed = |list: &str| -> Vec<String> {
        pres.child(list)
            .into_iter()
            .flat_map(|l| l.elements())
            .filter_map(|n| {
                let id = n.attr("r:id")?;
                rels.iter().find(|r| r.id == id).map(|r| r.target.clone())
            })
            .collect()
    };
    let rtl = on(&pres, "rtl") == Some(true);
    let mut r = R {
        rtl,
        media: Default::default(),
        styles: HashMap::new(),
        losses: Default::default(),
        default: base_levels(18.),
        pkg,
    };
    if r.pkg.parts.keys().any(|p| p.ends_with("vbaProject.bin")) {
        r.loss(
            "Macros do not run and are left out when you save.",
            "لا تعمل وحدات الماكرو وتُحذف عند الحفظ.",
        )
    }
    let mut deck = Deck {
        w,
        h,
        rtl,
        masters: vec![],
        layouts: vec![],
        slides: vec![],
        footer: Footer::default(),
        source: None,
        losses: Default::default(),
    };
    let mut ctxs: Vec<MasterCtx> = vec![];
    let mut layout_parts: Vec<String> = vec![];
    let mut layout_ctx: Vec<Vec<Holder>> = vec![];
    for (mi, mp) in listed("sldMasterIdLst").iter().take(100).enumerate() {
        let Some(root) = r.pkg.xml(mp) else {
            return Err("A slide master in this file is damaged.".into());
        };
        let mrels = r.pkg.rels(mp);
        let theme_part = mrels
            .iter()
            .find(|x| x.kind == "theme")
            .map(|x| x.target.clone());
        let theme = theme_part.as_ref().and_then(|t| r.pkg.xml(t));
        let te = theme.as_ref().and_then(|t| t.child("themeElements"));
        let map: Vec<String> = SLOTS
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let d = ["lt1", "dk1", "lt2", "dk2"].get(i).unwrap_or(s);
                root.child("clrMap")
                    .and_then(|m| m.attr(s))
                    .unwrap_or(d)
                    .to_owned()
            })
            .collect();
        let list = |k: &str| -> Vec<Node> {
            te.and_then(|t| t.path(&["fmtScheme", k]))
                .map(|l| l.elements().cloned().collect())
                .unwrap_or_default()
        };
        let look = Look0 {
            map: map.clone(),
            over: None,
            fills: list("fillStyleLst"),
            lines: list("lnStyleLst"),
            backs: list("bgFillStyleLst"),
        };
        let office = [
            0xFFFFFF, 0x000000, 0xE7E6E6, 0x44546A, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000,
            0x5B9BD5, 0x70AD47, 0x0563C1, 0x954F72,
        ];
        let mut colors = office.map(rgb);
        for (i, m) in map.iter().enumerate() {
            if let Some(c) = te
                .and_then(|t| t.path(&["clrScheme", m]))
                .and_then(|n| color(n, &look, None))
                .filter(|c| c.a >= 0.)
            {
                colors[i] = c
            }
        }
        let font = |k: &str| -> Arc<str> {
            let f = te.and_then(|t| t.path(&["fontScheme", k]));
            let face = |n: &str| {
                f.and_then(|f| f.child(n))
                    .and_then(|n| n.attr("typeface"))
                    .filter(|s| !s.is_empty())
            };
            let (a, b) = if rtl {
                ("cs", "latin")
            } else {
                ("latin", "cs")
            };
            face(a).or(face(b)).unwrap_or("Arial").into()
        };
        let pal = Palette {
            colors,
            head: font("majorFont"),
            body: font("minorFont"),
        };
        let blank: Lvs = base_levels(18.);
        let p = Part {
            r: &r,
            name: mp.as_str().into(),
            rels: mrels.clone(),
            look: &look,
            pal: &pal,
            holders: &[],
            other: &blank,
            ids: Default::default(),
            count: Default::default(),
        };
        let default = p.level_list(pres.child("defaultTextStyle"), &blank);
        let styles = root.child("txStyles");
        let txt = |role: PhRole| {
            let k = match role {
                PhRole::Title => "titleStyle",
                PhRole::Body | PhRole::Subtitle | PhRole::Picture => "bodyStyle",
                _ => "otherStyle",
            };
            p.level_list(styles.and_then(|s| s.child(k)), &default)
        };
        let hold = holders(&p, &root, &txt);
        let tables = (mi == 0)
            .then(|| {
                let t = rels.iter().find(|x| x.kind == "tableStyles")?;
                Some(table_styles(&p, &r.pkg.xml(&t.target)?))
            })
            .flatten();
        let p = Part {
            r: &r,
            name: mp.as_str().into(),
            rels: mrels.clone(),
            look: &look,
            pal: &pal,
            holders: &hold,
            other: &default,
            ids: Default::default(),
            count: Default::default(),
        };
        let mut objs = p.tree(&root);
        let bg = p.background(&root).unwrap_or(Fill::Solid(slot(BG)));
        let mut deco = Deco::None;
        for d in [Deco::Side, Deco::Top, Deco::Band] {
            let want = deck.deco_rect(d);
            let hit = |o: &Arc<Obj>| {
                o.name == "mb:deco"
                    && want.is_some_and(|w| (w.w - o.r.w).abs() < 1. && (w.y - o.r.y).abs() < 1.)
            };
            if objs.iter().any(hit) {
                deco = d
            }
        }
        objs.retain(|o| !own(o));
        let mut m = Master {
            pal: pal.clone(),
            bg,
            deco,
            objs,
            src: Some(Arc::new(Source {
                part: mp.as_str().into(),
                root: root.clone(),
            })),
            theme_part: theme_part.map(Into::into),
            orig: None,
        };
        m.orig = Some(Arc::new(m.clone()));
        deck.masters.push(Arc::new(m));
        // ---- layouts of this master
        let ids: Vec<&str> = root
            .child("sldLayoutIdLst")
            .into_iter()
            .flat_map(|l| l.elements())
            .filter_map(|n| n.attr("r:id"))
            .collect();
        for id in ids.into_iter().take(500) {
            let Some(lp) = mrels.iter().find(|x| x.id == id).map(|x| x.target.clone()) else {
                continue;
            };
            let Some(lroot) = r.pkg.xml(&lp) else {
                continue;
            };
            let look = Look0 {
                over: over_map(&lroot),
                map: look.map.clone(),
                fills: look.fills.clone(),
                lines: look.lines.clone(),
                backs: look.backs.clone(),
            };
            let p = Part {
                r: &r,
                name: lp.as_str().into(),
                rels: r.pkg.rels(&lp),
                look: &look,
                pal: &pal,
                holders: &hold,
                other: &default,
                ids: Default::default(),
                count: Default::default(),
            };
            let name = lroot
                .child("cSld")
                .and_then(|c| c.attr("name"))
                .unwrap_or("");
            let mut objs = p.tree(&lroot);
            // Sample text of a placeholder is not content.
            for o in &mut objs {
                if o.ph.is_some() && o.body().is_some_and(|b| !b.flow.is_empty()) {
                    let o = Arc::make_mut(o);
                    if let Some(b) = o.body_mut() {
                        if let Some(l) = b.levels.as_ref().and_then(|l| l.first()) {
                            b.flow = Flow::new(RichPara::new("", l.0.clone(), l.1))
                        }
                    }
                }
            }
            let mut l = Layout {
                key: "",
                name: name.into(),
                master: mi,
                bg: p.background(&lroot),
                show_master: on(&lroot, "showMasterSp") != Some(false),
                objs,
                src: Some(Arc::new(Source {
                    part: lp.as_str().into(),
                    root: lroot.clone(),
                })),
                orig: None,
            };
            l.orig = Some(Arc::new(l.clone()));
            deck.layouts.push(Arc::new(l));
            layout_ctx.push(holders(&p, &lroot, &txt));
            layout_parts.push(lp)
        }
        ctxs.push(MasterCtx {
            look,
            pal,
            holders: hold,
            other: default,
        });
        if let Some(t) = tables {
            r.styles = t
        }
    }
    if deck.masters.is_empty() || deck.layouts.is_empty() {
        return Err("The presentation has no slide layouts.".into());
    }
    let parts = listed("sldIdLst");
    if parts.len() > MAX_SLIDES {
        return Err(format!(
            "The presentation has more than {MAX_SLIDES} slides."
        ));
    }
    let mut marks: Vec<(usize, Vec<Arc<Obj>>)> = vec![];
    for (i, sp) in parts.iter().enumerate() {
        let Some(root) = r.pkg.xml(sp) else {
            r.loss("Damaged slides were left out.", "حُذفت الشرائح التالفة.");
            continue;
        };
        let srels = r.pkg.rels(sp);
        let layout = srels
            .iter()
            .find(|x| x.kind == "slideLayout")
            .and_then(|x| layout_parts.iter().position(|l| *l == x.target))
            .unwrap_or(0);
        let c = &ctxs[deck.layouts[layout].master];
        let lroot = deck.layouts[layout].src.as_ref().map(|s| &s.root);
        let look = Look0 {
            over: over_map(&root).or_else(|| lroot.and_then(over_map)),
            map: c.look.map.clone(),
            fills: c.look.fills.clone(),
            lines: c.look.lines.clone(),
            backs: c.look.backs.clone(),
        };
        // A layout without a placeholder still inherits from the master.
        let mut hold = layout_ctx[layout].clone();
        for m in &c.holders {
            if !hold.iter().any(|h| h.role == m.role) {
                hold.push(m.clone())
            }
        }
        let notes = srels
            .iter()
            .find(|x| x.kind == "notesSlide")
            .and_then(|x| r.pkg.xml(&x.target))
            .map(|n| notes_text(&n))
            .unwrap_or_default();
        let p = Part {
            r: &r,
            name: sp.as_str().into(),
            rels: srels,
            look: &look,
            pal: &c.pal,
            holders: &hold,
            other: &c.other,
            ids: Default::default(),
            count: Default::default(),
        };
        let objs = p.tree(&root);
        let (mine, objs): (Vec<_>, Vec<_>) = objs.into_iter().partition(|o| own(o));
        if !mine.is_empty() {
            marks.push((i, mine))
        }
        let mut s = Slide {
            id: i as u64 + 1,
            layout,
            bg: p.background(&root),
            notes,
            trans: transition(&root),
            hide: on(&root, "show") == Some(false),
            plain: on(&root, "showMasterSp") == Some(false),
            objs,
            src: Some(Arc::new(Source {
                part: sp.as_str().into(),
                root,
            })),
            orig: None,
        };
        s.orig = Some(Arc::new(s.clone()));
        deck.slides.push(Arc::new(s))
    }
    own_marks(&mut deck, &marks);
    let R { pkg, losses, .. } = r;
    deck.losses = Arc::new(losses.into_inner());
    deck.source = Some(Arc::new(pkg));
    Ok(deck)
}
/// Turns the named footer and decoration shapes back into deck settings.
fn own_marks(deck: &mut Deck, marks: &[(usize, Vec<Arc<Obj>>)]) {
    let named = |k: &str| {
        marks
            .iter()
            .filter_map(|(i, v)| v.iter().find(|o| o.name == k).map(|o| (*i, o.clone())))
            .collect::<Vec<_>>()
    };
    let (text, num) = (named("mb:footer"), named("mb:num"));
    let first = |v: &[(usize, Arc<Obj>)]| v.iter().any(|x| x.0 == 0 && !x.1.hidden);
    if let Some((_, o)) = text.last() {
        deck.footer.text = o.body().map(|b| b.flow.text()).unwrap_or_default()
    }
    deck.footer.numbers = !num.is_empty();
    deck.footer.first = first(&text) || first(&num);
    if let Some((_, o)) = named("mb:deco").first() {
        let d = [Deco::Side, Deco::Top, Deco::Band].into_iter().find(|d| {
            deck.deco_rect(*d).is_some_and(|w| {
                (w.w - o.r.w).abs() < 1.5 && (w.h - o.r.h).abs() < 1.5 && (w.y - o.r.y).abs() < 1.5
            })
        });
        if let (Some(d), Some(m)) = (d, deck.masters.first_mut()) {
            Arc::make_mut(m).deco = d
        }
    }
}
fn transition(root: &Node) -> Trans {
    let direct = root.child("transition");
    let inside = root
        .elements()
        .filter(|n| n.is("AlternateContent"))
        .find_map(|a| {
            ["Choice", "Fallback"]
                .iter()
                .filter_map(|k| a.child(k)?.child("transition"))
                .find(|t| kind_of(t) != Trans::None)
        });
    direct.or(inside).map_or(Trans::None, kind_of)
}
fn kind_of(t: &Node) -> Trans {
    t.elements()
        .find_map(|c| {
            Some(match c.local() {
                "fade" | "dissolve" => Trans::Fade,
                "push" => Trans::Push,
                "wipe" => Trans::Wipe,
                "zoom" => Trans::Zoom,
                "cover" => Trans::Cover,
                _ => return None,
            })
        })
        .unwrap_or(Trans::None)
}
/// The body placeholder of a notes page.
pub fn notes_body(root: &Node) -> Option<&Node> {
    root.path(&["cSld", "spTree"])?.elements().find(|n| {
        n.path(&["nvSpPr", "nvPr", "ph"])
            .is_some_and(|p| p.attr("type") == Some("body"))
    })
}
fn notes_text(root: &Node) -> String {
    let Some(t) = notes_body(root).and_then(|b| b.child("txBody")) else {
        return String::new();
    };
    let lines: Vec<String> = t
        .elements()
        .filter(|p| p.is("p"))
        .map(|p| {
            p.elements()
                .map(|r| match r.local() {
                    "br" => "\n".to_owned(),
                    "r" | "fld" => r.child("t").map(|t| t.text()).unwrap_or_default(),
                    _ => String::new(),
                })
                .collect()
        })
        .collect();
    lines.join("\n").trim_end().into()
}
/// The first native previews stored a JSON list of slide texts.
pub fn legacy(bytes: &[u8]) -> Result<Deck, String> {
    let v: Vec<String> =
        serde_json::from_slice(bytes).map_err(|_| "This .minbar file is damaged.".to_owned())?;
    let rtl = v.iter().find_map(|s| first_strong(s)).unwrap_or(false);
    let mut deck = layouts::new_deck("amber", rtl);
    for (i, text) in v.iter().take(MAX_SLIDES).enumerate() {
        let text = text.replace('\r', "");
        let (title, body) = text.split_once('\n').unwrap_or((&text, ""));
        let mut s = layouts::new_slide(
            &deck,
            if i == 0 && body.lines().count() < 3 {
                0
            } else {
                1
            },
        );
        s.id = i as u64 + 1;
        for o in &mut s.objs {
            let o = Arc::make_mut(o);
            let t = if o.is_role(PhRole::Title) {
                title
            } else {
                body.trim_matches('\n')
            };
            if let Some(b) = o.body_mut() {
                b.set_text(t.trim())
            }
        }
        deck.slides.push(Arc::new(s))
    }
    Ok(deck)
}
