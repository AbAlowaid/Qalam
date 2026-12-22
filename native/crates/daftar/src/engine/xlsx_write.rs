//! Writes .xlsx workbooks.
use super::book::*;
use super::cf::icon_count;
use super::parse::{tokenize, Expr, Tok};
use super::sheet::*;
use super::style::*;
use super::value::*;
use super::xlsx_read::{lost, FORMATS};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;
use warraq_ooxml::{el, escape, Node, Package};

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const DOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PLEX: &str = "IBM Plex Sans Arabic";
/// Functions newer than the file format, which need a prefix to be recognised.
const NEW: &str = " IFNA IFS SWITCH TEXTJOIN CONCAT MAXIFS MINIFS XLOOKUP XMATCH UNIQUE SORTBY SEQUENCE RANDARRAY LET LAMBDA MAP REDUCE SCAN BYROW BYCOL MAKEARRAY ISOMITTED TEXTBEFORE TEXTAFTER TEXTSPLIT TAKE DROP VSTACK HSTACK TOCOL TOROW CHOOSECOLS CHOOSEROWS EXPAND WRAPROWS WRAPCOLS REGEXTEST REGEXEXTRACT REGEXREPLACE STDEV.S STDEV.P VAR.S VAR.P MODE.SNGL MODE.MULT PERCENTILE.INC PERCENTILE.EXC QUARTILE.INC QUARTILE.EXC RANK.EQ RANK.AVG PERCENTRANK.INC PERCENTRANK.EXC NORM.DIST NORM.S.DIST NORM.INV NORM.S.INV BINOM.DIST POISSON.DIST EXPON.DIST CONFIDENCE.NORM COVARIANCE.P COVARIANCE.S CEILING.MATH FLOOR.MATH DAYS ISOWEEKNUM NUMBERVALUE UNICHAR UNICODE FORMULATEXT ISFORMULA SHEET SHEETS FORECAST.LINEAR PDURATION RRI MUNIT XOR BASE DECIMAL ARABIC COMBINA PERMUTATIONA SEC CSC COT ACOT ";

/// Turns a formula into the form files store.
pub fn export_formula(f: &Formula) -> String {
    let text = &f.text;
    let Ok(tokens) = tokenize(text) else {
        return text.to_string();
    };
    let mut params = HashSet::new();
    if let Ok(e) = &f.parsed().expr {
        e.walk(&mut |x| {
            if let Expr::Call { name, args, .. } = x {
                let n = args.len().saturating_sub(1);
                let names: Vec<&Expr> = match &**name {
                    "LET" => args[..n].iter().step_by(2).collect(),
                    "LAMBDA" => args[..n].iter().collect(),
                    _ => return,
                };
                params.extend(names.into_iter().filter_map(|n| {
                    if let Expr::Name { name, .. } = n {
                        Some(name.to_uppercase())
                    } else {
                        None
                    }
                }));
            }
        });
    }
    let (mut out, mut last) = (String::new(), 0);
    for (i, t) in tokens.iter().enumerate() {
        let s = &text[t.start..t.end];
        let u = s.to_uppercase();
        let name = u.trim_end_matches('(').trim_end();
        let call = s.ends_with('(') || text[t.end..].trim_start().starts_with('(');
        let new = if matches!(t.tok, Tok::Text(_)) {
            continue;
        } else if call && matches!(name, "FILTER" | "SORT") {
            format!("_xlfn._xlws.{s}")
        } else if call && NEW.contains(&format!(" {name} ")) {
            format!("_xlfn.{s}")
        } else if params.contains(name) {
            format!("_xlpm.{s}")
        } else if s == "#" && i > 0 {
            let p = &tokens[i - 1];
            out.truncate(out.len() - (p.end - p.start));
            format!("_xlfn.ANCHORARRAY({})", &text[p.start..p.end])
        } else {
            out.push_str(&text[last..t.end]);
            last = t.end;
            continue;
        };
        if s != "#" {
            out.push_str(&text[last..t.start]);
        }
        out.push_str(&new);
        last = t.end;
    }
    out.push_str(&text[last..]);
    out
}
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    escape(s, &mut o, true);
    o
}
fn number(n: f64) -> String {
    if n != 0. && !(1e-9..1e15).contains(&n.abs()) {
        format!("{n:E}")
    } else {
        n.to_string()
    }
}
fn width(px: f32) -> f32 {
    (((px - 5.) / 7.) * 256.).round().max(0.) / 256.
}
fn points(px: f32) -> f32 {
    (px * 3.).round() / 4.
}
fn rgb(c: u32) -> String {
    format!("<color rgb=\"FF{c:06X}\"/>")
}
fn b01(b: bool) -> u8 {
    b as u8
}

/// Numbers distinct pieces of XML in order of first use.
#[derive(Default)]
struct Pool {
    list: Vec<String>,
    ids: HashMap<String, usize>,
}
impl Pool {
    fn add(&mut self, s: String) -> usize {
        if let Some(i) = self.ids.get(&s) {
            return *i;
        }
        self.list.push(s.clone());
        self.ids.insert(s, self.list.len() - 1);
        self.list.len() - 1
    }
}
/// Short names for calendars and digits, and what other programs understand.
pub const LOCALES: [(&str, &str); 3] = [
    ("[$-hijri]", "[$-1170000]B2"),
    ("[$-arab]", "[$-2000401]"),
    ("[$-ar]", "[$-ar-SA]"),
];
fn file_code(c: &str) -> String {
    LOCALES
        .iter()
        .fold(c.to_string(), |s, (a, b)| s.replace(a, b))
}
struct Styler<'a> {
    b: &'a Book,
    fonts: Pool,
    fills: Pool,
    borders: Pool,
    xfs: Pool,
    dxfs: Pool,
    codes: BTreeMap<String, u32>,
    known: HashMap<u32, usize>,
}
fn sides(v: &[Option<Border>; 4]) -> String {
    let mut o = String::new();
    for (n, s) in ["left", "right", "top", "bottom"].into_iter().zip(v) {
        match s {
            None => _ = write!(o, "<{n}/>"),
            Some(b) => {
                _ = write!(
                    o,
                    "<{n} style=\"{}\">{}</{n}>",
                    b.line.name(),
                    b.color.map_or("<color auto=\"1\"/>".into(), rgb)
                )
            }
        }
    }
    o
}
impl Styler<'_> {
    fn new(b: &Book) -> Styler<'_> {
        let mut s = Styler {
            b,
            fonts: Pool::default(),
            fills: Pool::default(),
            borders: Pool::default(),
            xfs: Pool::default(),
            dxfs: Pool::default(),
            codes: BTreeMap::new(),
            known: HashMap::new(),
        };
        s.fills
            .add("<fill><patternFill patternType=\"none\"/></fill>".into());
        s.fills
            .add("<fill><patternFill patternType=\"gray125\"/></fill>".into());
        s.id(0);
        s
    }
    fn code(&mut self, c: &str) -> u32 {
        if let Some(f) = FORMATS.iter().find(|f| f.1 == c) {
            return f.0;
        }
        if c == "General" {
            return 0;
        }
        let n = 164 + self.codes.len() as u32;
        *self.codes.entry(file_code(c)).or_insert(n)
    }
    fn id(&mut self, id: u32) -> usize {
        if let Some(i) = self.known.get(&id) {
            return *i;
        }
        let s = self.b.styles.get(id);
        let size = if s.size == 0 { self.b.size } else { s.size } as f32 / 2.;
        let name = s
            .font
            .as_deref()
            .or(self.b.font.as_deref())
            .unwrap_or("Calibri");
        let name = if name == PLEX { "Calibri" } else { name };
        let font = format!(
            "<font>{}{}{}{}<sz val=\"{size}\"/>{}<name val=\"{}\"/><family val=\"2\"/></font>",
            if s.bold { "<b/>" } else { "" },
            if s.italic { "<i/>" } else { "" },
            if s.strike { "<strike/>" } else { "" },
            ["", "<u/>", "<u val=\"double\"/>"][s.underline.min(2) as usize],
            s.color.map_or("<color theme=\"1\"/>".into(), rgb),
            esc(name)
        );
        let font = self.fonts.add(font);
        let fill = s.fill.map_or(0, |c| self.fills.add(format!("<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{c:06X}\"/><bgColor indexed=\"64\"/></patternFill></fill>")));
        let border = self
            .borders
            .add(format!("<border>{}<diagonal/></border>", sides(&s.borders)));
        let code = self.code(s.code());
        let mut a = String::new();
        let h = match s.halign {
            HAlign::Auto => "",
            HAlign::Left => "left",
            HAlign::Center => "center",
            HAlign::Right => "right",
            HAlign::Justify => "justify",
        };
        if !h.is_empty() {
            _ = write!(a, " horizontal=\"{h}\"");
        }
        match s.valign {
            VAlign::Top => a.push_str(" vertical=\"top\""),
            VAlign::Middle => a.push_str(" vertical=\"center\""),
            VAlign::Bottom => {}
        }
        if s.rotation != 0 {
            _ = write!(
                a,
                " textRotation=\"{}\"",
                if s.rotation < 0 {
                    90 - s.rotation
                } else {
                    s.rotation
                }
            );
        }
        if s.wrap {
            a.push_str(" wrapText=\"1\"");
        }
        if s.indent > 0 {
            _ = write!(a, " indent=\"{}\"", s.indent);
        }
        if s.shrink {
            a.push_str(" shrinkToFit=\"1\"");
        }
        if let Some(r) = s.rtl {
            _ = write!(a, " readingOrder=\"{}\"", 1 + b01(r));
        }
        let mut x = format!("<xf numFmtId=\"{code}\" fontId=\"{font}\" fillId=\"{fill}\" borderId=\"{border}\" xfId=\"0\"");
        for (k, v) in [
            ("applyNumberFormat", code > 0),
            ("applyFont", font > 0),
            ("applyFill", fill > 0),
            ("applyBorder", border > 0),
        ] {
            if v {
                _ = write!(x, " {k}=\"1\"");
            }
        }
        x.push_str(&if a.is_empty() {
            "/>".to_string()
        } else {
            format!(" applyAlignment=\"1\"><alignment{a}/></xf>")
        });
        let i = self.xfs.add(x);
        self.known.insert(id, i);
        i
    }
    fn overlay(&mut self, o: &Overlay) -> Option<usize> {
        if *o == Overlay::default() {
            return None;
        }
        let mut x = String::from("<dxf>");
        let mut f = String::new();
        for (k, v) in [("b", o.bold), ("i", o.italic), ("strike", o.strike)] {
            if let Some(v) = v {
                _ = write!(f, "<{k} val=\"{}\"/>", b01(v));
            }
        }
        if let Some(u) = o.underline {
            f.push_str(["<u val=\"none\"/>", "<u/>", "<u val=\"double\"/>"][u.min(2) as usize]);
        }
        f.push_str(&o.color.map(rgb).unwrap_or_default());
        if !f.is_empty() {
            _ = write!(x, "<font>{f}</font>");
        }
        if let Some(c) = &o.format {
            let id = self.code(c);
            _ = write!(
                x,
                "<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>",
                esc(&file_code(c))
            );
        }
        if let Some(c) = o.fill {
            _ = write!(x, "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{c:06X}\"/><bgColor rgb=\"FF{c:06X}\"/></patternFill></fill>");
        }
        if o.borders.iter().any(Option::is_some) {
            _ = write!(x, "<border>{}</border>", sides(&o.borders));
        }
        x.push_str("</dxf>");
        Some(self.dxfs.add(x))
    }
    fn part(&self) -> String {
        let mut o = format!("{HEAD}<styleSheet xmlns=\"{MAIN}\">");
        if !self.codes.is_empty() {
            _ = write!(o, "<numFmts count=\"{}\">", self.codes.len());
            for (c, n) in &self.codes {
                _ = write!(o, "<numFmt numFmtId=\"{n}\" formatCode=\"{}\"/>", esc(c));
            }
            o.push_str("</numFmts>");
        }
        let mut list = |k: &str, p: &Pool| {
            _ = write!(
                o,
                "<{k} count=\"{}\">{}</{k}>",
                p.list.len(),
                p.list.concat()
            )
        };
        list("fonts", &self.fonts);
        list("fills", &self.fills);
        list("borders", &self.borders);
        o.push_str("<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
        _ = write!(o, "<cellXfs count=\"{}\">{}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>", self.xfs.list.len(), self.xfs.list.concat());
        _ = write!(o, "<dxfs count=\"{}\">{}</dxfs><tableStyles count=\"0\" defaultTableStyle=\"TableStyleMedium2\" defaultPivotStyle=\"PivotStyleLight16\"/></styleSheet>", self.dxfs.list.len(), self.dxfs.list.concat());
        o
    }
}

#[derive(Default)]
struct Rels(Vec<(String, String, bool)>);
impl Rels {
    fn add(&mut self, kind: &str, target: &str, external: bool) -> String {
        self.0.push((kind.into(), target.into(), external));
        format!("rId{}", self.0.len())
    }
    fn part(&self) -> String {
        let mut o = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (i, (k, t, ext)) in self.0.iter().enumerate() {
            let k = if k.starts_with("http") {
                k.clone()
            } else {
                format!("{DOC}/{k}")
            };
            _ = write!(
                o,
                "<Relationship Id=\"rId{}\" Type=\"{k}\" Target=\"{}\"{}/>",
                i + 1,
                esc(t),
                if *ext { " TargetMode=\"External\"" } else { "" }
            );
        }
        o + "</Relationships>"
    }
}
fn error_code(e: Error) -> &'static str {
    match e {
        Error::Circ => "#REF!",
        // Codes newer than the format would make other programs refuse the file.
        Error::Spill | Error::Calc => "#VALUE!",
        e => e.code(),
    }
}

/// Writes a workbook. Runs on a worker, so it takes a copy.
pub fn write(b: &Book, author: &str) -> Result<Vec<u8>, String> {
    let mut pack = Package::default();
    let mut st = Styler::new(b);
    let mut strings: (Vec<Arc<str>>, HashMap<Arc<str>, usize>) = Default::default();
    let mut uses = 0usize;
    let mut types: Vec<(String, &str)> = vec![];
    let (mut n_draw, mut n_chart, mut n_media, mut n_table) = (0, 0, 0, 0);
    let mut media: BTreeMap<String, &'static str> = BTreeMap::new();
    for (i, s) in b.sheets.iter().enumerate() {
        let mut rels = Rels::default();
        let mut x = format!("{HEAD}<worksheet xmlns=\"{MAIN}\" xmlns:r=\"{DOC}\"><sheetPr>");
        if let Some(c) = s.tab {
            _ = write!(x, "<tabColor rgb=\"FF{c:06X}\"/>");
        }
        x.push_str("<outlinePr summaryBelow=\"0\"/>");
        if matches!(s.page.fit, Fit::Pages(..)) {
            x.push_str("<pageSetUpPr fitToPage=\"1\"/>");
        }
        _ = write!(
            x,
            "</sheetPr><dimension ref=\"{}\"/>",
            s.used().map_or("A1".into(), |g| g.name())
        );
        let zoom = (s.zoom * 100.).round().clamp(10., 400.);
        _ = write!(
            x,
            "<sheetViews><sheetView{}{}{}{} zoomScale=\"{zoom}\" zoomScaleNormal=\"{zoom}\" workbookViewId=\"0\">",
            if s.grid { "" } else { " showGridLines=\"0\"" },
            if s.headings { "" } else { " showRowColHeaders=\"0\"" },
            if s.rtl { " rightToLeft=\"1\"" } else { "" },
            if i == b.active { " tabSelected=\"1\"" } else { "" }
        );
        let f = s.freeze;
        if f != cell(0, 0) {
            let pane = match (f.r > 0, f.c > 0) {
                (true, true) => "bottomRight",
                (true, _) => "bottomLeft",
                _ => "topRight",
            };
            x.push_str("<pane");
            if f.c > 0 {
                _ = write!(x, " xSplit=\"{}\"", f.c);
            }
            if f.r > 0 {
                _ = write!(x, " ySplit=\"{}\"", f.r);
            }
            _ = write!(
                x,
                " topLeftCell=\"{}\" activePane=\"{pane}\" state=\"frozen\"/>",
                cell_name(f.r, f.c)
            );
        }
        let outline = |m: &BTreeMap<u32, u8>| m.values().max().copied().unwrap_or(0);
        _ = write!(x, "</sheetView></sheetViews><sheetFormatPr defaultColWidth=\"{}\" defaultRowHeight=\"{}\" customHeight=\"1\"", width(s.widths.default), points(s.heights.default));
        for (k, v) in [
            ("outlineLevelRow", outline(&s.row_groups)),
            ("outlineLevelCol", outline(&s.col_groups)),
        ] {
            if v > 0 {
                _ = write!(x, " {k}=\"{v}\"");
            }
        }
        x.push_str("/>");
        columns(&mut x, s, &mut st);
        x.push_str("<sheetData>");
        rows(&mut x, s, &mut st, &mut strings, &mut uses);
        x.push_str("</sheetData>");
        let tables: Vec<&Table> = b
            .tables
            .iter()
            .filter(|t| {
                t.sheet == s.id
                    && (!t.headers
                        || (t.range.c1..=t.range.c2).any(|c| !s.value(t.range.r1, c).is_blank()))
            })
            .collect();
        // A table has its own filter buttons, so a sheet filter over it is stored there.
        let owner = s
            .filter
            .as_ref()
            .and_then(|f| tables.iter().position(|t| t.range.meets(&f.range)));
        if let (Some(f), None) = (&s.filter, owner) {
            x.push_str(&filter(b, i, f, f.range));
        }
        if !s.merges.is_empty() {
            _ = write!(x, "<mergeCells count=\"{}\">", s.merges.len());
            for m in s.merges.iter() {
                _ = write!(x, "<mergeCell ref=\"{}\"/>", m.name());
            }
            x.push_str("</mergeCells>");
        }
        for (k, r) in s.rules.iter().enumerate() {
            let d = st.overlay(&r.look);
            _ = write!(
                x,
                "<conditionalFormatting sqref=\"{}\">{}</conditionalFormatting>",
                names(&r.ranges),
                rule(r, k + 1, d)
            );
        }
        if !s.checks.is_empty() {
            _ = write!(x, "<dataValidations count=\"{}\">", s.checks.len());
            s.checks.iter().for_each(|d| check(&mut x, d));
            x.push_str("</dataValidations>");
        }
        if !s.links.is_empty() {
            x.push_str("<hyperlinks>");
            for (at, l) in s.links.iter() {
                let to = match l.url.strip_prefix('#') {
                    Some(t) => format!("location=\"{}\"", esc(t)),
                    None => format!("r:id=\"{}\"", rels.add("hyperlink", &l.url, true)),
                };
                _ = write!(
                    x,
                    "<hyperlink ref=\"{}\" {to}{}/>",
                    cell_name(at.r, at.c),
                    if l.tip.is_empty() {
                        String::new()
                    } else {
                        format!(" tooltip=\"{}\"", esc(&l.tip))
                    }
                );
            }
            x.push_str("</hyperlinks>");
        }
        let p = &s.page;
        if p.grid || p.headings || p.center {
            _ = write!(
                x,
                "<printOptions{}{}{}/>",
                if p.center {
                    " horizontalCentered=\"1\""
                } else {
                    ""
                },
                if p.headings { " headings=\"1\"" } else { "" },
                if p.grid { " gridLines=\"1\"" } else { "" }
            );
        }
        let [l, t, r, bt] = p.margins;
        _ = write!(x, "<pageMargins left=\"{l}\" right=\"{r}\" top=\"{t}\" bottom=\"{bt}\" header=\"0.3\" footer=\"0.3\"/><pageSetup paperSize=\"{}\"", p.paper.info().4);
        match p.fit {
            Fit::Scale(100) => {}
            Fit::Scale(v) => _ = write!(x, " scale=\"{v}\""),
            Fit::Pages(w, h) => _ = write!(x, " fitToWidth=\"{w}\" fitToHeight=\"{h}\""),
        }
        _ = write!(
            x,
            " orientation=\"{}\"/>",
            if p.landscape { "landscape" } else { "portrait" }
        );
        if !p.header.is_empty() || !p.footer.is_empty() {
            let part = |k: &str, t: &str| {
                if t.is_empty() {
                    String::new()
                } else {
                    format!("<{k}>{}</{k}>", esc(t))
                }
            };
            _ = write!(
                x,
                "<headerFooter>{}{}</headerFooter>",
                part("oddHeader", &p.header),
                part("oddFooter", &p.footer)
            );
        }
        if !s.objects.is_empty() {
            n_draw += 1;
            _ = write!(
                x,
                "<drawing r:id=\"{}\"/>",
                rels.add(
                    "drawing",
                    &format!("../drawings/drawing{n_draw}.xml"),
                    false
                )
            );
            types.push((
                format!("/xl/drawings/drawing{n_draw}.xml"),
                "application/vnd.openxmlformats-officedocument.drawing+xml",
            ));
            let (mut dr, mut body) = (Rels::default(), String::new());
            for (k, o) in s.objects.iter().enumerate() {
                let content = match &o.kind {
                    ObjectKind::Chart(c) => {
                        n_chart += 1;
                        let mut c = (**c).clone();
                        super::link::refresh(b, i, &mut c);
                        pack.set(
                            &format!("xl/charts/chart{n_chart}.xml"),
                            warraq_chart::write(&c),
                        );
                        types.push((
                            format!("/xl/charts/chart{n_chart}.xml"),
                            "application/vnd.openxmlformats-officedocument.drawingml.chart+xml",
                        ));
                        let id = dr.add("chart", &format!("../charts/chart{n_chart}.xml"), false);
                        format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{0}\" name=\"Chart {n_chart}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"{id}\"/></a:graphicData></a:graphic></xdr:graphicFrame>", k + 2)
                    }
                    ObjectKind::Image { data, ext, alt } => {
                        n_media += 1;
                        let (ext, kind) = match &**ext {
                            "jpg" | "jpeg" => ("jpeg", "image/jpeg"),
                            "gif" => ("gif", "image/gif"),
                            "bmp" => ("bmp", "image/bmp"),
                            "svg" => ("svg", "image/svg+xml"),
                            "webp" => ("webp", "image/webp"),
                            "tif" | "tiff" => ("tiff", "image/tiff"),
                            "emf" => ("emf", "image/x-emf"),
                            "wmf" => ("wmf", "image/x-wmf"),
                            _ => ("png", "image/png"),
                        };
                        media.insert(ext.into(), kind);
                        pack.set(&format!("xl/media/image{n_media}.{ext}"), data.to_vec());
                        let id = dr.add("image", &format!("../media/image{n_media}.{ext}"), false);
                        let (w, h) = ((o.w * 9525.) as i64, (o.h * 9525.) as i64);
                        format!("<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{0}\" name=\"Picture {0}\" descr=\"{1}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>", k + 2, esc(alt))
                    }
                };
                let e = |v: f32| (v * 9525.).round() as i64;
                _ = write!(body, "<xdr:oneCellAnchor><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/>{content}<xdr:clientData/></xdr:oneCellAnchor>", o.at.c, e(o.dx), o.at.r, e(o.dy), e(o.w), e(o.h));
            }
            pack.set(&format!("xl/drawings/drawing{n_draw}.xml"), format!("{HEAD}<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{DOC}\">{body}</xdr:wsDr>"));
            pack.set(
                &format!("xl/drawings/_rels/drawing{n_draw}.xml.rels"),
                dr.part(),
            );
        }
        if !s.notes.is_empty() {
            let n = i + 1;
            notes(&mut pack, s, n, author);
            types.push((
                format!("/xl/comments{n}.xml"),
                "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml",
            ));
            rels.add("comments", &format!("../comments{n}.xml"), false);
            _ = write!(
                x,
                "<legacyDrawing r:id=\"{}\"/>",
                rels.add(
                    "vmlDrawing",
                    &format!("../drawings/vmlDrawing{n}.vml"),
                    false
                )
            );
            media.insert(
                "vml".into(),
                "application/vnd.openxmlformats-officedocument.vmlDrawing",
            );
        }
        if !tables.is_empty() {
            _ = write!(x, "<tableParts count=\"{}\">", tables.len());
            for (k, t) in tables.iter().enumerate() {
                n_table += 1;
                let f = s.filter.as_ref().filter(|_| owner == Some(k));
                pack.set(
                    &format!("xl/tables/table{n_table}.xml"),
                    table(b, i, t, n_table, f.map(|f| filter(b, i, f, t.range))),
                );
                types.push((
                    format!("/xl/tables/table{n_table}.xml"),
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml",
                ));
                _ = write!(
                    x,
                    "<tablePart r:id=\"{}\"/>",
                    rels.add("table", &format!("../tables/table{n_table}.xml"), false)
                );
            }
            x.push_str("</tableParts>");
        }
        sparks(&mut x, b, s);
        x.push_str("</worksheet>");
        pack.set(&format!("xl/worksheets/sheet{}.xml", i + 1), x);
        types.push((
            format!("/xl/worksheets/sheet{}.xml", i + 1),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
        ));
        if !rels.0.is_empty() {
            pack.set(
                &format!("xl/worksheets/_rels/sheet{}.xml.rels", i + 1),
                rels.part(),
            );
        }
    }
    let mut rels = Rels::default();
    let mut w = format!("{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{DOC}\"><workbookPr defaultThemeVersion=\"124226\"/><bookViews><workbookView xWindow=\"0\" yWindow=\"0\" windowWidth=\"28800\" windowHeight=\"15000\" activeTab=\"{}\"/></bookViews><sheets>", b.active);
    for (i, s) in b.sheets.iter().enumerate() {
        let id = rels.add(
            "worksheet",
            &format!("worksheets/sheet{}.xml", i + 1),
            false,
        );
        _ = write!(
            w,
            "<sheet name=\"{}\" sheetId=\"{}\"{} r:id=\"{id}\"/>",
            esc(&s.name),
            i + 1,
            if s.hidden { " state=\"hidden\"" } else { "" }
        );
    }
    w.push_str("</sheets>");
    let mut defs = vec![];
    for n in b.names.values() {
        let scope = n
            .scope
            .and_then(|id| b.by_id(id))
            .map_or(String::new(), |i| format!(" localSheetId=\"{i}\""));
        defs.push((
            n.name.to_uppercase(),
            format!(
                "<definedName name=\"{}\"{scope}>{}</definedName>",
                esc(&n.name),
                esc(&export_formula(&Formula::new(&n.text)))
            ),
        ));
    }
    for (i, s) in b.sheets.iter().enumerate() {
        let q = quote_sheet(&s.name);
        let mut own = |name: &str, more: &str, text: String| {
            defs.push((
                name.to_uppercase(),
                format!(
                    "<definedName name=\"{name}\" localSheetId=\"{i}\"{more}>{}</definedName>",
                    esc(&text)
                ),
            ))
        };
        if let Some(g) = s.page.area {
            own("_xlnm.Print_Area", "", format!("{q}!{}", g.abs_name()));
        }
        let titles: Vec<String> = [
            s.page
                .title_cols
                .map(|(a, z)| format!("{q}!${}:${}", col_name(a), col_name(z))),
            s.page
                .title_rows
                .map(|(a, z)| format!("{q}!${}:${}", a + 1, z + 1)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !titles.is_empty() {
            own("_xlnm.Print_Titles", "", titles.join(","));
        }
        if let Some(f) = s.filter.as_ref().filter(|f| {
            !b.tables
                .iter()
                .any(|t| t.sheet == s.id && t.range.meets(&f.range))
        }) {
            own(
                "_xlnm._FilterDatabase",
                " hidden=\"1\"",
                format!("{q}!{}", f.range.abs_name()),
            );
        }
    }
    if !defs.is_empty() {
        defs.sort();
        _ = write!(
            w,
            "<definedNames>{}</definedNames>",
            defs.into_iter().map(|d| d.1).collect::<String>()
        );
    }
    w.push_str("<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>");
    for (k, t) in [
        ("styles", "styles.xml"),
        ("sharedStrings", "sharedStrings.xml"),
        ("theme", "theme/theme1.xml"),
    ] {
        rels.add(k, t, false);
    }
    pack.set("xl/workbook.xml", w);
    pack.set("xl/_rels/workbook.xml.rels", rels.part());
    pack.set("xl/styles.xml", st.part());
    pack.set(
        "xl/theme/theme1.xml",
        b.theme_part
            .as_deref()
            .unwrap_or(include_bytes!("theme.xml"))
            .to_vec(),
    );
    let mut sst = format!(
        "{HEAD}<sst xmlns=\"{MAIN}\" count=\"{uses}\" uniqueCount=\"{}\">",
        strings.0.len()
    );
    for s in &strings.0 {
        sst.push_str("<si><t xml:space=\"preserve\">");
        escape(s, &mut sst, false);
        sst.push_str("</t></si>");
    }
    pack.set("xl/sharedStrings.xml", sst + "</sst>");
    let p = &b.props;
    let now = stamp();
    let mut core = format!("{HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">");
    let made = if parse_date(&p.created.replace(['T', 'Z'], " "), false).is_some() {
        &p.created
    } else {
        &now
    };
    let who = if p.author.is_empty() {
        author
    } else {
        &p.author
    };
    for (k, v) in [
        ("dc:title", p.title.as_str()),
        ("dc:subject", &p.subject),
        ("dc:creator", who),
        ("dc:description", &p.description),
        ("cp:lastModifiedBy", author),
    ] {
        if !v.is_empty() {
            _ = write!(core, "<{k}>{}</{k}>", esc(v));
        }
    }
    _ = write!(core, "<dcterms:created xsi:type=\"dcterms:W3CDTF\">{}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified></cp:coreProperties>", esc(made));
    pack.set("docProps/core.xml", core);
    let company = if p.company.is_empty() {
        String::new()
    } else {
        format!("<Company>{}</Company>", esc(&p.company))
    };
    pack.set("docProps/app.xml", format!("{HEAD}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Warraq Daftar</Application>{company}</Properties>"));
    let mut root = Rels::default();
    root.add("officeDocument", "xl/workbook.xml", false);
    root.add(
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
        "docProps/core.xml",
        false,
    );
    root.add("extended-properties", "docProps/app.xml", false);
    pack.set("_rels/.rels", root.part());
    let mut ct = format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    for (k, v) in &media {
        _ = write!(ct, "<Default Extension=\"{k}\" ContentType=\"{v}\"/>");
    }
    let sheetml = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    let fixed = [
        ("/xl/workbook.xml", format!("{sheetml}.sheet.main+xml")),
        ("/xl/styles.xml", format!("{sheetml}.styles+xml")),
        (
            "/xl/sharedStrings.xml",
            format!("{sheetml}.sharedStrings+xml"),
        ),
        (
            "/xl/theme/theme1.xml",
            "application/vnd.openxmlformats-officedocument.theme+xml".into(),
        ),
        (
            "/docProps/core.xml",
            "application/vnd.openxmlformats-package.core-properties+xml".into(),
        ),
        (
            "/docProps/app.xml",
            "application/vnd.openxmlformats-officedocument.extended-properties+xml".into(),
        ),
    ];
    for (p, t) in types
        .iter()
        .map(|x| (x.0.as_str(), x.1))
        .chain(fixed.iter().map(|x| (x.0, x.1.as_str())))
    {
        _ = write!(ct, "<Override PartName=\"{p}\" ContentType=\"{t}\"/>");
    }
    pack.set("[Content_Types].xml", ct + "</Types>");
    pack.write()
}
/// The current time in the form files store.
pub fn stamp() -> String {
    let n = now();
    let d = warraq_chart::date::ymd(n);
    let s = (n.fract() * 86400.) as u32;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        d.y,
        d.m,
        d.d,
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}
fn names(v: &[Range]) -> String {
    v.iter().map(Range::name).collect::<Vec<_>>().join(" ")
}
fn columns(x: &mut String, s: &Sheet, st: &mut Styler) {
    let mut m: BTreeMap<u32, (Option<Size>, u32, u8)> = s
        .widths
        .entries()
        .map(|(k, v)| (k, (Some(v), 0, 0)))
        .collect();
    for (k, v) in s.col_styles.iter() {
        m.entry(*k).or_insert((None, 0, 0)).1 = *v;
    }
    for (k, v) in s.col_groups.iter() {
        m.entry(*k).or_insert((None, 0, 0)).2 = *v;
    }
    if m.is_empty() {
        return;
    }
    x.push_str("<cols>");
    let mut it = m.into_iter().peekable();
    while let Some((a, v)) = it.next() {
        let mut z = a;
        while it.next_if(|n| n.0 == z + 1 && n.1 == v).is_some() {
            z += 1;
        }
        let (size, style, level) = v;
        _ = write!(
            x,
            "<col min=\"{}\" max=\"{}\" width=\"{}\"",
            a + 1,
            z + 1,
            width(size.map_or(s.widths.default, |v| v.size))
        );
        if style != 0 {
            _ = write!(x, " style=\"{}\"", st.id(style));
        }
        if size.is_some_and(|v| v.hidden || v.filtered) {
            x.push_str(" hidden=\"1\"");
        }
        if size.is_some() {
            x.push_str(" customWidth=\"1\"");
        }
        if level > 0 {
            _ = write!(x, " outlineLevel=\"{level}\"");
        }
        x.push_str("/>");
    }
    x.push_str("</cols>");
}
fn rows(
    x: &mut String,
    s: &Sheet,
    st: &mut Styler,
    strings: &mut (Vec<Arc<str>>, HashMap<Arc<str>, usize>),
    uses: &mut usize,
) {
    let sizes: BTreeMap<u32, Size> = s.heights.entries().collect();
    let last = [
        s.extent().0,
        sizes.keys().last().map_or(0, |r| r + 1),
        s.row_styles.keys().last().map_or(0, |r| r + 1),
        s.row_groups.keys().last().map_or(0, |r| r + 1),
    ]
    .into_iter()
    .max()
    .unwrap_or(0);
    let mut cells: Vec<(u32, u32)> = vec![];
    for base in (0..last).step_by(256) {
        cells.clear();
        s.each_cell(range(base, 0, base + 255, MAX_COLS - 1), |r, c| {
            cells.push((r, c))
        });
        cells.sort_unstable();
        let mut lines: Vec<u32> = cells.iter().map(|x| x.0).collect();
        lines.extend(sizes.range(base..base + 256).map(|x| *x.0));
        lines.extend(s.row_styles.range(base..base + 256).map(|x| *x.0));
        lines.extend(s.row_groups.range(base..base + 256).map(|x| *x.0));
        lines.sort_unstable();
        lines.dedup();
        let mut k = 0;
        for r in lines {
            _ = write!(x, "<row r=\"{}\"", r + 1);
            if let Some(id) = s.row_styles.get(&r) {
                _ = write!(x, " s=\"{}\" customFormat=\"1\"", st.id(*id));
            }
            if let Some(z) = sizes.get(&r) {
                _ = write!(x, " ht=\"{}\"", points(z.size));
                if z.hidden || z.filtered {
                    x.push_str(" hidden=\"1\"");
                }
                if z.fixed {
                    x.push_str(" customHeight=\"1\"");
                }
            }
            if let Some(o) = s.row_groups.get(&r) {
                _ = write!(x, " outlineLevel=\"{o}\"");
            }
            x.push('>');
            while k < cells.len() && cells[k].0 == r {
                let c = cells[k].1;
                k += 1;
                x.push_str("<c r=\"");
                x.push_str(&cell_name(r, c));
                x.push('"');
                let id = s.style(r, c);
                if id != 0 {
                    _ = write!(x, " s=\"{}\"", st.id(id));
                }
                let v = s.value(r, c);
                let f = s.formula(r, c);
                match (&v, f.is_some()) {
                    (Value::Text(_), true) => x.push_str(" t=\"str\""),
                    (Value::Text(_), false) => x.push_str(" t=\"s\""),
                    (Value::Bool(_), _) => x.push_str(" t=\"b\""),
                    (Value::Err(_), _) => x.push_str(" t=\"e\""),
                    _ => {}
                }
                if v.is_empty() && f.is_none() {
                    x.push_str("/>");
                    continue;
                }
                x.push('>');
                if let Some(f) = f {
                    x.push_str("<f");
                    if let Some((h, w, _)) = s.spills.anchors.get(&cell(r, c)) {
                        _ = write!(
                            x,
                            " t=\"array\" ref=\"{}\"",
                            range(r, c, r + h - 1, c + w - 1).name()
                        );
                    }
                    x.push('>');
                    escape(&export_formula(f), x, false);
                    x.push_str("</f>");
                }
                match v {
                    Value::Empty => {}
                    Value::Num(n) => _ = write!(x, "<v>{}</v>", number(n)),
                    Value::Bool(b) => _ = write!(x, "<v>{}</v>", b01(b)),
                    Value::Err(e) => _ = write!(x, "<v>{}</v>", error_code(e)),
                    Value::Text(t) if f.is_some() => {
                        x.push_str("<v>");
                        escape(&t, x, false);
                        x.push_str("</v>");
                    }
                    Value::Text(t) => {
                        *uses += 1;
                        let n = strings.0.len();
                        let i = *strings.1.entry(t.clone()).or_insert(n);
                        if i == n {
                            strings.0.push(t);
                        }
                        _ = write!(x, "<v>{i}</v>");
                    }
                }
                x.push_str("</c>");
            }
            x.push_str("</row>");
        }
    }
}
fn filter(b: &Book, i: usize, f: &Filter, full: Range) -> String {
    let s = &b.sheets[i];
    let mut x = format!("<autoFilter ref=\"{}\">", f.range.name());
    for (c, by) in &f.cols {
        _ = write!(x, "<filterColumn colId=\"{}\">", c - full.c1.min(*c));
        match by {
            FilterBy::Hide(hide) => {
                let mut keep = std::collections::BTreeSet::new();
                for r in f.range.r1 + 1..=f.range.r2.min(s.extent().0.max(1) - 1) {
                    let t = b.text(s, r, *c);
                    if !hide.contains(t.trim()) {
                        keep.insert(t.trim().to_string());
                    }
                }
                let blank = keep.remove("");
                _ = write!(x, "<filters{}>", if blank { " blank=\"1\"" } else { "" });
                keep.iter()
                    .for_each(|t| _ = write!(x, "<filter val=\"{}\"/>", esc(t)));
                x.push_str("</filters>");
            }
            FilterBy::Cond { op, a, b } => {
                let one = |op: &str, v: String| {
                    format!(
                        "<customFilters><customFilter{} val=\"{}\"/></customFilters>",
                        if op == "equal" {
                            String::new()
                        } else {
                            format!(" operator=\"{op}\"")
                        },
                        esc(&v)
                    )
                };
                x.push_str(&match op {
                    FilterOp::Equal => one("equal", a.clone()),
                    FilterOp::NotEqual => one("notEqual", a.clone()),
                    FilterOp::Contains => one("equal", format!("*{a}*")),
                    FilterOp::NotContains => one("notEqual", format!("*{a}*")),
                    FilterOp::Begins => one("equal", format!("{a}*")),
                    FilterOp::Ends => one("equal", format!("*{a}")),
                    FilterOp::Greater => one("greaterThan", a.clone()),
                    FilterOp::GreaterEqual => one("greaterThanOrEqual", a.clone()),
                    FilterOp::Less => one("lessThan", a.clone()),
                    FilterOp::LessEqual => one("lessThanOrEqual", a.clone()),
                    FilterOp::Between => format!("<customFilters and=\"1\"><customFilter operator=\"greaterThanOrEqual\" val=\"{}\"/><customFilter operator=\"lessThanOrEqual\" val=\"{}\"/></customFilters>", esc(a), esc(b)),
                    FilterOp::Blank => "<filters blank=\"1\"/>".into(),
                    FilterOp::NotBlank => one("notEqual", " ".into()),
                    FilterOp::Top | FilterOp::Bottom => format!("<top10 top=\"{}\" val=\"{}\"/>", b01(*op == FilterOp::Top), parse_number(a).unwrap_or(10.).max(1.)),
                    FilterOp::Above => "<dynamicFilter type=\"aboveAverage\"/>".into(),
                    FilterOp::Below => "<dynamicFilter type=\"belowAverage\"/>".into(),
                });
            }
        }
        x.push_str("</filterColumn>");
    }
    x + "</autoFilter>"
}
fn cfvo(p: &Point) -> String {
    let (k, v) = match p.kind {
        PointKind::Min => return "<cfvo type=\"min\"/>".into(),
        PointKind::Max => return "<cfvo type=\"max\"/>".into(),
        PointKind::Num => ("num", &p.val),
        PointKind::Percent => ("percent", &p.val),
        PointKind::Percentile => ("percentile", &p.val),
        PointKind::Formula => ("formula", &p.val),
    };
    format!(
        "<cfvo type=\"{k}\" val=\"{}\"{}/>",
        esc(v),
        if p.gte { "" } else { " gte=\"0\"" }
    )
}
fn rule(r: &Rule, priority: usize, dxf: Option<usize>) -> String {
    let at = r.ranges[0];
    let first = cell_name(at.r1, at.c1);
    let f = |s: &str| {
        format!(
            "<formula>{}</formula>",
            esc(&export_formula(&Formula::new(s.trim_start_matches('='))))
        )
    };
    let quoted = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let (kind, attrs, body) = match &r.test {
        Test::Cell { op, a, b } => (
            "cellIs",
            format!(" operator=\"{}\"", op.name()),
            f(a) + &if op.needs_two() { f(b) } else { String::new() },
        ),
        Test::Expr(e) => ("expression", String::new(), f(e)),
        Test::Text { op, text } => {
            let n = text.chars().count();
            let (kind, op, body) = match op {
                TextOp::Contains => (
                    "containsText",
                    "containsText",
                    format!("NOT(ISERROR(SEARCH({},{first})))", quoted(text)),
                ),
                TextOp::NotContains => (
                    "notContainsText",
                    "notContains",
                    format!("ISERROR(SEARCH({},{first}))", quoted(text)),
                ),
                TextOp::Begins => (
                    "beginsWith",
                    "beginsWith",
                    format!("LEFT({first},{n})={}", quoted(text)),
                ),
                TextOp::Ends => (
                    "endsWith",
                    "endsWith",
                    format!("RIGHT({first},{n})={}", quoted(text)),
                ),
            };
            (
                kind,
                format!(" operator=\"{op}\" text=\"{}\"", esc(text)),
                f(&body),
            )
        }
        Test::Blank(true) => (
            "containsBlanks",
            String::new(),
            f(&format!("LEN(TRIM({first}))=0")),
        ),
        Test::Blank(false) => (
            "notContainsBlanks",
            String::new(),
            f(&format!("LEN(TRIM({first}))>0")),
        ),
        Test::Error(true) => (
            "containsErrors",
            String::new(),
            f(&format!("ISERROR({first})")),
        ),
        Test::Error(false) => (
            "notContainsErrors",
            String::new(),
            f(&format!("NOT(ISERROR({first}))")),
        ),
        Test::Repeat { unique } => (
            if *unique {
                "uniqueValues"
            } else {
                "duplicateValues"
            },
            String::new(),
            String::new(),
        ),
        Test::Top {
            rank,
            percent,
            bottom,
        } => (
            "top10",
            format!(
                "{}{} rank=\"{rank}\"",
                if *percent { " percent=\"1\"" } else { "" },
                if *bottom { " bottom=\"1\"" } else { "" }
            ),
            String::new(),
        ),
        Test::Average { below } => (
            "aboveAverage",
            if *below {
                " aboveAverage=\"0\"".into()
            } else {
                String::new()
            },
            String::new(),
        ),
        Test::When(p) => {
            let (k, t) = match p {
                Period::Today => ("today", format!("FLOOR({first},1)=TODAY()")),
                Period::Yesterday => ("yesterday", format!("FLOOR({first},1)=TODAY()-1")),
                Period::Tomorrow => ("tomorrow", format!("FLOOR({first},1)=TODAY()+1")),
                Period::Last7Days => ("last7Days", format!("AND(TODAY()-FLOOR({first},1)<=6,FLOOR({first},1)<=TODAY())")),
                Period::LastWeek => ("lastWeek", format!("AND(TODAY()-ROUNDDOWN({first},0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN({first},0)<(WEEKDAY(TODAY())+7))")),
                Period::ThisWeek => ("thisWeek", format!("AND(TODAY()-ROUNDDOWN({first},0)<=WEEKDAY(TODAY())-1,ROUNDDOWN({first},0)-TODAY()<=7-WEEKDAY(TODAY()))")),
                Period::NextWeek => ("nextWeek", format!("AND(ROUNDDOWN({first},0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN({first},0)-TODAY()<=(14-WEEKDAY(TODAY())))")),
                Period::LastMonth => ("lastMonth", format!("AND(MONTH({first})=MONTH(EDATE(TODAY(),0-1)),YEAR({first})=YEAR(EDATE(TODAY(),0-1)))")),
                Period::ThisMonth => ("thisMonth", format!("AND(MONTH({first})=MONTH(TODAY()),YEAR({first})=YEAR(TODAY()))")),
                Period::NextMonth => ("nextMonth", format!("AND(MONTH({first})=MONTH(EDATE(TODAY(),0+1)),YEAR({first})=YEAR(EDATE(TODAY(),0+1)))")),
            };
            ("timePeriod", format!(" timePeriod=\"{k}\""), f(&t))
        }
        Test::Scale { points, colors } => (
            "colorScale",
            String::new(),
            format!(
                "<colorScale>{}{}</colorScale>",
                points.iter().map(cfvo).collect::<String>(),
                colors.iter().map(|c| rgb(*c)).collect::<String>()
            ),
        ),
        Test::Bar {
            low,
            high,
            color,
            show,
        } => (
            "dataBar",
            String::new(),
            format!(
                "<dataBar{}>{}{}{}</dataBar>",
                if *show { "" } else { " showValue=\"0\"" },
                cfvo(low),
                cfvo(high),
                rgb(*color)
            ),
        ),
        Test::Icons {
            set,
            points,
            reverse,
            show,
        } => {
            let n = icon_count(set);
            let p: String = (0..n)
                .map(|k| {
                    points.get(k).map_or_else(
                        || format!("<cfvo type=\"percent\" val=\"{}\"/>", 100 * k / n),
                        cfvo,
                    )
                })
                .collect();
            (
                "iconSet",
                String::new(),
                format!(
                    "<iconSet iconSet=\"{}\"{}{}>{p}</iconSet>",
                    esc(set),
                    if *show { "" } else { " showValue=\"0\"" },
                    if *reverse { " reverse=\"1\"" } else { "" }
                ),
            )
        }
    };
    format!(
        "<cfRule type=\"{kind}\"{} priority=\"{priority}\"{}{attrs}>{body}</cfRule>",
        dxf.map_or(String::new(), |d| format!(" dxfId=\"{d}\"")),
        if r.stop { " stopIfTrue=\"1\"" } else { "" }
    )
}
fn check(x: &mut String, d: &Check) {
    let kind = CheckKind::ALL
        .iter()
        .find(|k| k.0 == d.kind)
        .map_or("none", |k| k.1);
    _ = write!(x, "<dataValidation type=\"{kind}\"");
    if d.op != Cmp::Between {
        _ = write!(x, " operator=\"{}\"", d.op.name());
    }
    if !d.stop {
        x.push_str(" errorStyle=\"warning\"");
    }
    _ = write!(
        x,
        " allowBlank=\"{}\" showInputMessage=\"1\" showErrorMessage=\"1\"{}",
        b01(d.blank),
        if d.dropdown {
            ""
        } else {
            " showDropDown=\"1\""
        }
    );
    // The format limits titles to 32 characters and messages to 255.
    for (k, v, n) in [
        ("errorTitle", &d.error_title, 32),
        ("error", &d.error, 255),
        ("promptTitle", &d.prompt_title, 32),
        ("prompt", &d.prompt, 255),
    ] {
        if !v.is_empty() {
            _ = write!(
                x,
                " {k}=\"{}\"",
                esc(&v.chars().take(n).collect::<String>())
            );
        }
    }
    _ = write!(x, " sqref=\"{}\">", names(&d.ranges));
    for (k, v) in [("formula1", &d.a), ("formula2", &d.b)] {
        if !v.is_empty() {
            _ = write!(
                x,
                "<{k}>{}</{k}>",
                esc(&export_formula(&Formula::new(v.trim_start_matches('='))))
            );
        }
    }
    x.push_str("</dataValidation>");
}
/// Notes need a list part and the older drawing part that programs show them with.
fn notes(pack: &mut Package, s: &Sheet, n: usize, author: &str) {
    let who = |a: &str| {
        if a.is_empty() {
            if author.is_empty() {
                "Warraq".to_string()
            } else {
                author.into()
            }
        } else {
            a.to_string()
        }
    };
    let mut authors: Vec<String> = vec![];
    let (mut list, mut shapes) = (String::new(), String::new());
    for (k, (at, note)) in s.notes.iter().enumerate() {
        let a = who(&note.author);
        let i = authors.iter().position(|x| *x == a).unwrap_or_else(|| {
            authors.push(a);
            authors.len() - 1
        });
        let mut t = String::new();
        escape(&note.text, &mut t, false);
        _ = write!(list, "<comment ref=\"{}\" authorId=\"{i}\"><text><r><t xml:space=\"preserve\">{t}</t></r></text></comment>", cell_name(at.r, at.c));
        _ = write!(shapes, "<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:80pt;margin-top:5pt;width:160pt;height:70pt;z-index:{};visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}, 15, {}, 10, {}, 15, {}, 4</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{}</x:Row><x:Column>{}</x:Column></x:ClientData></v:shape>", n * 1024 + k + 1, k + 1, at.c + 1, at.r.saturating_sub(1), at.c + 3, at.r + 3, at.r, at.c);
    }
    let authors: String = authors
        .iter()
        .map(|a| format!("<author>{}</author>", esc(a)))
        .collect();
    pack.set(&format!("xl/comments{n}.xml"), format!("{HEAD}<comments xmlns=\"{MAIN}\"><authors>{authors}</authors><commentList>{list}</commentList></comments>"));
    pack.set(&format!("xl/drawings/vmlDrawing{n}.vml"), format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{n}\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>{shapes}</xml>"));
}
/// Table headings must be distinct text, and match the cells.
fn table(b: &Book, i: usize, t: &Table, id: usize, own: Option<String>) -> Vec<u8> {
    let s = &b.sheets[i];
    let g = t.range;
    let name: String = t
        .name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = if name.starts_with(|c: char| c.is_ascii_digit()) || name.is_empty() {
        format!("_{name}")
    } else {
        name
    };
    let mut n = el("table")
        .with("xmlns", MAIN)
        .with("id", id)
        .with("name", &name)
        .with("displayName", &name)
        .with("ref", g.name());
    if !t.headers {
        n.set("headerRowCount", 0);
    }
    n.set(
        if t.totals {
            "totalsRowCount"
        } else {
            "totalsRowShown"
        },
        b01(t.totals),
    );
    if t.headers {
        let area = range(g.r1, g.c1, if t.totals { g.r2 - 1 } else { g.r2 }, g.c2);
        let f = own
            .and_then(|f| warraq_ooxml::parse(f.as_bytes()).ok())
            .unwrap_or_else(|| el("autoFilter"));
        let mut f: Node = f;
        f.set("ref", area.name());
        n.push(f);
    }
    let mut cols = el("tableColumns").with("count", g.cols());
    let mut used = HashSet::new();
    for (k, c) in (g.c1..=g.c2).enumerate() {
        let mut h = if t.headers {
            b.text(s, g.r1, c)
        } else {
            String::new()
        };
        if h.trim().is_empty() {
            h = format!("Column{}", k + 1);
        }
        let base = h.clone();
        let mut j = 2;
        while !used.insert(h.to_lowercase()) {
            h = format!("{base}{j}");
            j += 1;
        }
        cols.push(
            el("tableColumn")
                .with("id", k + 1)
                .with("name", h.replace('\n', "_x000a_")),
        );
    }
    n.push(cols);
    if !t.style.is_empty() {
        n.push(
            el("tableStyleInfo")
                .with("name", &t.style)
                .with("showFirstColumn", b01(t.first))
                .with("showLastColumn", b01(t.last))
                .with("showRowStripes", b01(t.stripes))
                .with("showColumnStripes", b01(t.col_stripes)),
        );
    }
    n.document()
}
fn sparks(x: &mut String, b: &Book, s: &Sheet) {
    if s.sparks.is_empty() {
        return;
    }
    let mut groups: BTreeMap<(u8, Option<u32>), String> = BTreeMap::new();
    for k in s.sparks.iter() {
        let Some(from) = k
            .sheet
            .map_or(Some(s), |id| b.by_id(id).map(|i| &*b.sheets[i]))
        else {
            continue;
        };
        let o = groups.entry((k.kind as u8, k.color)).or_default();
        _ = write!(
            o,
            "<x14:sparkline><xm:f>{}</xm:f><xm:sqref>{}</xm:sqref></x14:sparkline>",
            esc(&format!("{}!{}", quote_sheet(&from.name), k.src.name())),
            cell_name(k.at.r, k.at.c)
        );
    }
    x.push_str("<extLst><ext uri=\"{05C60535-1F16-4fd2-B633-F4F36F0B64E0}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:sparklineGroups xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">");
    for ((kind, color), items) in groups {
        let kind = ["", " type=\"column\"", " type=\"stacked\""][kind as usize];
        _ = write!(x, "<x14:sparklineGroup{kind} displayEmptyCellsAs=\"gap\"{}><x14:colorSeries rgb=\"FF{:06X}\"/><x14:colorNegative rgb=\"FFC0392B\"/><x14:colorAxis rgb=\"FF000000\"/><x14:colorMarkers rgb=\"FFD00000\"/><x14:colorFirst rgb=\"FFD00000\"/><x14:colorLast rgb=\"FFD00000\"/><x14:colorHigh rgb=\"FFD00000\"/><x14:colorLow rgb=\"FFD00000\"/><x14:sparklines>{items}</x14:sparklines></x14:sparklineGroup>", if s.rtl { " rightToLeft=\"1\"" } else { "" }, color.unwrap_or(0x1B7A53));
    }
    x.push_str("</x14:sparklineGroups></ext></extLst>");
}
/// What is dropped when a workbook is saved in this format.
pub fn losses(b: &Book) -> Vec<[&'static str; 2]> {
    // Threaded comments and mixed formats were already simplified when the file was opened.
    b.lost
        .iter()
        .copied()
        .filter(|x| *x != lost::PIVOTS)
        .collect()
}
