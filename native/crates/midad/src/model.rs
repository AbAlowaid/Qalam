//! The document: a tree of blocks shared through `Arc`, so undo snapshots and the layout cache compare by pointer.
use std::{collections::HashMap, fmt::Write as _, hash::Hasher, sync::Arc};
use warraq_ooxml::Package;
use warraq_ui::{
    edit::RichPara,
    text::{first_strong, Align, Style},
    theme::*,
};

pub const OBJ: char = '\u{fffc}';
pub const PAGE_BREAK: char = '\u{c}';
pub const LINE_BREAK: char = '\u{2028}';
/// Points to DIPs.
pub const PT: f32 = 4. / 3.;
pub const CM: f32 = 96. / 2.54;

pub type Para = RichPara<PFmt>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spacing {
    Times(f32),
    Exact(f32),
    AtLeast(f32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    pub at: f32,
    pub kind: TabKind,
    /// Character repeated up to the stop, or a space.
    pub leader: char,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub kind: LineKind,
    pub w: f32,
    pub color: Color,
}
pub const NO_EDGE: Edge = Edge {
    kind: LineKind::None,
    w: 0.,
    color: Color::BLACK,
};
pub fn edge(pt: f32, color: Color) -> Edge {
    Edge {
        kind: LineKind::Solid,
        w: pt * PT,
        color,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListRef {
    /// 0 removes a list that the style would add.
    pub num: u32,
    pub lvl: u8,
}
/// Original XML of an imported paragraph with a fingerprint of what it became.
pub struct Src {
    pub xml: Box<str>,
    pub hash: u64,
}
impl std::fmt::Debug for Src {
    fn fmt(&self, _: &mut std::fmt::Formatter) -> std::fmt::Result {
        Ok(())
    }
}
impl PartialEq for Src {
    fn eq(&self, o: &Self) -> bool {
        self.hash == o.hash
    }
}
/// Properties of a block content control that surrounds one or more blocks.
#[derive(Debug, PartialEq)]
pub struct Wrap {
    pub xml: String,
}
/// Direct paragraph formatting. `None` follows the style. Lengths are DIPs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PFmt {
    pub style: Option<Arc<str>>,
    pub align: Option<Align>,
    /// `None` follows the first strong letter, then the document.
    pub rtl: Option<bool>,
    pub list: Option<ListRef>,
    pub start: Option<f32>,
    pub end: Option<f32>,
    /// First line relative to `start`; negative hangs.
    pub first: Option<f32>,
    pub before: Option<f32>,
    pub after: Option<f32>,
    pub line: Option<Spacing>,
    pub keep_next: Option<bool>,
    pub keep_lines: Option<bool>,
    pub break_before: Option<bool>,
    pub widow: Option<bool>,
    pub contextual: Option<bool>,
    pub tabs: Option<Arc<[Tab]>>,
    pub shade: Option<Option<Color>>,
    /// Top, end, bottom, start.
    pub borders: Option<Arc<[Edge; 4]>>,
    pub outline: Option<u8>,
    /// This paragraph ends a section.
    pub section: Option<Arc<Section>>,
    pub src: Option<Arc<Src>>,
    pub wrap: Option<Arc<Wrap>>,
}
impl PFmt {
    /// Takes unset values from `base`.
    pub fn over(&self, base: &PFmt) -> PFmt {
        macro_rules! pick {
            ($($f:ident),*) => { PFmt { $($f: self.$f.clone().or_else(|| base.$f.clone()),)* style: self.style.clone(), section: None, src: None, wrap: None } };
        }
        pick!(
            align,
            rtl,
            list,
            start,
            end,
            first,
            before,
            after,
            line,
            keep_next,
            keep_lines,
            break_before,
            widow,
            contextual,
            tabs,
            shade,
            borders,
            outline
        )
    }
    pub fn style_id(&self) -> &str {
        self.style.as_deref().unwrap_or("Normal")
    }
    /// The same formatting for a new neighbour.
    pub fn next(&self) -> PFmt {
        PFmt {
            section: None,
            ..self.clone()
        }
    }
}
/// Paragraph formatting after styles, lists and direction are applied.
#[derive(Clone, Debug, PartialEq)]
pub struct PRes {
    pub align: Align,
    pub rtl: bool,
    pub start: f32,
    pub end: f32,
    pub first: f32,
    pub before: f32,
    pub after: f32,
    pub line: Spacing,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub break_before: bool,
    pub widow: bool,
    pub contextual: bool,
    pub tabs: Option<Arc<[Tab]>>,
    pub shade: Option<Color>,
    pub borders: Option<Arc<[Edge; 4]>>,
    pub list: Option<ListRef>,
    pub outline: Option<u8>,
}
/// Character properties a style sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RProps {
    pub family: Option<Arc<str>>,
    pub family_cs: Option<Arc<str>>,
    pub size: Option<f32>,
    pub size_cs: Option<f32>,
    pub bold: Option<bool>,
    pub bold_cs: Option<bool>,
    pub italic: Option<bool>,
    pub italic_cs: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub color: Option<Option<Color>>,
    pub highlight: Option<Option<Color>>,
    pub script: Option<i8>,
    pub spacing: Option<f32>,
}
impl RProps {
    pub fn over(&self, base: &RProps) -> RProps {
        macro_rules! pick {
            ($($f:ident),*) => { RProps { $($f: self.$f.clone().or_else(|| base.$f.clone()),)* } };
        }
        pick!(
            family, family_cs, size, size_cs, bold, bold_cs, italic, italic_cs, underline, strike,
            color, highlight, script, spacing
        )
    }
    pub fn style(&self, cs: bool) -> Style {
        let pick = |a: &Option<Arc<str>>, b: &Option<Arc<str>>| a.clone().or_else(|| b.clone());
        Style {
            family: if cs {
                pick(&self.family_cs, &self.family)
            } else {
                pick(&self.family, &self.family_cs)
            }
            .unwrap_or_else(|| "Times New Roman".into()),
            size: if cs { self.size_cs } else { self.size }.unwrap_or(10. * PT),
            weight: if if cs { self.bold_cs } else { self.bold }.unwrap_or(false) {
                700
            } else {
                400
            },
            italic: if cs { self.italic_cs } else { self.italic }.unwrap_or(false),
            underline: self.underline.unwrap_or(false),
            strike: self.strike.unwrap_or(false),
            color: self.color.flatten(),
            highlight: self.highlight.flatten(),
            script: self.script.unwrap_or(0),
            spacing: self.spacing.unwrap_or(0.),
            link: None,
            object: 0,
        }
    }
    /// Sets the Latin and complex-script forms together.
    pub fn both(family: Option<&str>, size: Option<f32>, bold: Option<bool>) -> RProps {
        let f = family.map(Arc::from);
        RProps {
            family: f.clone(),
            family_cs: f,
            size,
            size_cs: size,
            bold,
            bold_cs: bold,
            ..Default::default()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKind {
    Para,
    Char,
    Table,
}
#[derive(Clone, Debug, PartialEq)]
pub struct StyleDef {
    pub id: Arc<str>,
    pub name: String,
    pub kind: StyleKind,
    pub based: Option<Arc<str>>,
    pub next: Option<Arc<str>>,
    pub p: PFmt,
    pub r: RProps,
}
#[derive(Clone, Debug)]
pub struct Resolved {
    pub latin: Style,
    pub cs: Style,
    pub p: PFmt,
    pub r: RProps,
}
#[derive(Clone, Debug)]
pub struct Styles {
    pub defs: Vec<StyleDef>,
    pub p0: PFmt,
    pub r0: RProps,
    res: HashMap<Arc<str>, Resolved>,
    pub fallback: Resolved,
    /// Styles the user changed, to patch in an imported styles part.
    pub changed: Vec<Arc<str>>,
}
/// Built-in styles: id, English, Arabic, scale of the body size, bold, colour, space before and after in points, outline.
pub struct Builtin(
    pub &'static str,
    pub &'static str,
    pub &'static str,
    pub f32,
    pub bool,
    pub u32,
    pub f32,
    pub f32,
    pub Option<u8>,
);
pub const BUILTIN: [Builtin; 7] = [
    Builtin("Normal", "Normal", "عادي", 1., false, 0, 0., 8., None),
    Builtin(
        "Heading1",
        "Heading 1",
        "عنوان 1",
        1.7,
        true,
        0,
        16.,
        6.,
        Some(0),
    ),
    Builtin(
        "Heading2",
        "Heading 2",
        "عنوان 2",
        1.35,
        true,
        0,
        14.,
        5.,
        Some(1),
    ),
    Builtin(
        "Heading3",
        "Heading 3",
        "عنوان 3",
        1.15,
        true,
        0,
        12.,
        4.,
        Some(2),
    ),
    Builtin("Title", "Title", "عنوان رئيسي", 2.1, true, 0, 0., 10., None),
    Builtin(
        "Subtitle",
        "Subtitle",
        "عنوان فرعي",
        1.25,
        false,
        0x595959,
        0.,
        10.,
        None,
    ),
    Builtin(
        "Quote",
        "Quote",
        "اقتباس",
        1.,
        false,
        0x404040,
        0.,
        8.,
        None,
    ),
];
impl Styles {
    pub fn new(defs: Vec<StyleDef>, p0: PFmt, r0: RProps) -> Styles {
        let mut s = Styles {
            fallback: Resolved {
                latin: r0.style(false),
                cs: r0.style(true),
                p: p0.clone(),
                r: r0.clone(),
            },
            defs,
            p0,
            r0,
            res: HashMap::new(),
            changed: vec![],
        };
        s.rebuild();
        s
    }
    pub fn builtin(font: &str, size_pt: f32, line: f32, after_pt: f32) -> Styles {
        let mut s = Self::new(
            vec![],
            PFmt::default(),
            RProps::both(Some(font), Some(size_pt * PT), None),
        );
        s.defs = builtin_defs(size_pt, line, after_pt);
        s.rebuild();
        s
    }
    pub fn rebuild(&mut self) {
        self.res.clear();
        let index: HashMap<Arc<str>, usize> = self
            .defs
            .iter()
            .enumerate()
            .map(|(i, d)| (d.id.clone(), i))
            .collect();
        for d in &self.defs {
            let (mut p, mut r) = (d.p.clone(), d.r.clone());
            let mut at = d.based.clone();
            // Bounded, so a cycle in a damaged file ends.
            for _ in 0..32 {
                let Some(b) = at.and_then(|b| index.get(&b)).map(|i| &self.defs[*i]) else {
                    break;
                };
                p = p.over(&b.p);
                r = r.over(&b.r);
                at = b.based.clone();
            }
            if d.kind == StyleKind::Para {
                p = p.over(&self.p0);
                r = r.over(&self.r0);
            }
            self.res.insert(
                d.id.clone(),
                Resolved {
                    latin: r.style(false),
                    cs: r.style(true),
                    p,
                    r,
                },
            );
        }
        if let Some(n) = self.res.get("Normal") {
            self.fallback = n.clone()
        }
    }
    pub fn get(&self, id: &str) -> &Resolved {
        self.res.get(id).unwrap_or(&self.fallback)
    }
    pub fn has(&self, id: &str) -> bool {
        self.res.contains_key(id)
    }
    pub fn def(&self, id: &str) -> Option<&StyleDef> {
        self.defs.iter().find(|d| &*d.id == id)
    }
    pub fn base(&self, id: &str, cs: bool) -> &Style {
        let r = self.get(id);
        if cs {
            &r.cs
        } else {
            &r.latin
        }
    }
    /// Adds a built-in style an imported file lacks. Its sizes follow the file's Normal style.
    pub fn ensure(&mut self, id: &str) {
        if self.has(id) {
            return;
        }
        let size = self.fallback.latin.size / PT;
        if let Some(d) = builtin_defs(size, 1.15, 8.)
            .into_iter()
            .find(|d| &*d.id == id)
        {
            let d = StyleDef {
                p: PFmt { line: None, ..d.p },
                ..d
            };
            self.defs.push(d);
            self.rebuild()
        }
    }
}
fn builtin_defs(size: f32, line: f32, after: f32) -> Vec<StyleDef> {
    let mut v: Vec<StyleDef> = BUILTIN
        .iter()
        .map(|b| {
            let normal = b.0 == "Normal";
            StyleDef {
                id: b.0.into(),
                name: b.1.into(),
                kind: StyleKind::Para,
                based: (!normal).then(|| "Normal".into()),
                next: (!normal && b.0 != "Quote").then(|| "Normal".into()),
                p: PFmt {
                    before: (!normal).then_some(b.6 * PT),
                    after: Some(if normal { after } else { b.7 } * PT),
                    line: normal.then_some(Spacing::Times(line)),
                    keep_next: b.8.map(|_| true),
                    keep_lines: b.8.map(|_| true),
                    outline: b.8,
                    start: (b.0 == "Quote").then_some(28.35 * PT),
                    ..Default::default()
                },
                r: RProps {
                    size: (b.3 != 1.).then_some((size * b.3 * 2.).round() / 2. * PT),
                    size_cs: (b.3 != 1.).then_some((size * b.3 * 2.).round() / 2. * PT),
                    bold: b.4.then_some(true),
                    bold_cs: b.4.then_some(true),
                    color: (b.5 != 0).then_some(Some(rgb(b.5))),
                    ..Default::default()
                },
            }
        })
        .collect();
    for i in 0..3 {
        v.push(StyleDef {
            id: format!("TOC{}", i + 1).into(),
            name: format!("toc {}", i + 1),
            kind: StyleKind::Para,
            based: Some("Normal".into()),
            next: Some("Normal".into()),
            p: PFmt {
                start: Some(i as f32 * 11. * PT),
                after: Some(4. * PT),
                ..Default::default()
            },
            r: RProps::default(),
        })
    }
    v
}
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub fmt: Arc<str>,
    /// `%1` to `%9` stand for level numbers.
    pub text: String,
    pub start: u32,
    pub indent: f32,
    pub hang: f32,
    pub font: Option<Arc<str>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Num {
    pub id: u32,
    pub levels: Vec<Level>,
    /// Present in the imported numbering part.
    pub saved: bool,
    /// Lists that share an abstract definition continue one another unless a level restarts.
    pub group: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionBreak {
    NextPage,
    Continuous,
    Even,
    Odd,
}
/// Lengths in DIPs.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub w: f32,
    pub h: f32,
    /// Top, right, bottom, left.
    pub margin: [f32; 4],
    pub header_at: f32,
    pub footer_at: f32,
    pub cols: u32,
    pub gap: f32,
    pub kind: SectionBreak,
    /// Use the first-page header and footer.
    pub first: bool,
    /// Default, first, even. Indexes into [`Doc::hf`]. `None` continues the previous section.
    pub header: [Option<u32>; 3],
    pub footer: [Option<u32>; 3],
    pub page_start: Option<u32>,
    pub page_fmt: Option<Arc<str>>,
    pub rtl: bool,
    /// Original `sectPr`.
    pub xml: Option<Arc<str>>,
}
pub const PAPERS: [(&str, f32, f32); 5] = [
    ("A4", 595.28, 841.89),
    ("A5", 419.53, 595.28),
    ("A3", 841.89, 1190.55),
    ("Letter", 612., 792.),
    ("Legal", 612., 1008.),
];
impl Default for Section {
    fn default() -> Self {
        Section {
            w: 595.28 * PT,
            h: 841.89 * PT,
            margin: [96.; 4],
            header_at: 48.,
            footer_at: 48.,
            cols: 1,
            gap: 48.,
            kind: SectionBreak::NextPage,
            first: false,
            header: [None; 3],
            footer: [None; 3],
            page_start: None,
            page_fmt: None,
            rtl: false,
            xml: None,
        }
    }
}
impl Section {
    pub fn text_width(&self) -> f32 {
        (self.w - self.margin[1] - self.margin[3]).max(24.)
    }
    pub fn col_width(&self) -> f32 {
        let n = self.cols.max(1) as f32;
        ((self.text_width() - self.gap * (n - 1.)) / n).max(20.)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImgWrap {
    Inline,
    /// Text on both sides, or the larger one.
    Square,
    TopBottom,
    Behind,
    Front,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Page,
    Margin,
    /// The anchor paragraph vertically, the text column horizontally.
    Text,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    At(f32),
    Start,
    Center,
    End,
}
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub data: Arc<Vec<u8>>,
    pub ext: &'static str,
    pub w: f32,
    pub h: f32,
    /// Fractions cut from left, top, right, bottom.
    pub crop: [f32; 4],
    pub wrap: ImgWrap,
    pub x: (Anchor, Place),
    pub y: (Anchor, Place),
    pub rot: f32,
    pub alt: String,
    /// Original run markup and the part it belongs to. Cleared on change.
    pub xml: Option<(Arc<str>, Arc<str>)>,
}
impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Picture({}x{} {:?})", self.w, self.h, self.wrap)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum MarkKind {
    Bookmark(String),
    FieldBegin(String),
    FieldSep,
    FieldEnd,
    CommentStart(i64),
    CommentEnd(i64),
    CommentRef(i64),
    Other,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Insert,
    Delete,
}
/// What a character style's `object` id refers to. Text runs use [`Obj::Ext`], U+FFFC the others.
#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Picture(Picture),
    PageNumber,
    PageCount,
    Footnote(i64),
    /// No width. Kept so markup such as bookmarks and fields survives editing.
    Mark {
        kind: MarkKind,
        xml: String,
    },
    /// Markup shown as a labelled box.
    Raw {
        xml: String,
        part: Arc<str>,
        w: f32,
        h: f32,
        text: String,
    },
    /// Run properties the editor does not edit, as `rPr` children.
    Ext {
        rpr: String,
        caps: bool,
        hidden: bool,
        change: Option<(Change, String)>,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub span: usize,
    pub merge: VMerge,
    pub blocks: Vec<Block>,
    pub shade: Option<Color>,
    /// Top, end, bottom, start.
    pub borders: [Edge; 4],
    /// 0 top, 1 middle, 2 bottom.
    pub valign: u8,
    pub src: Option<Arc<str>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VMerge {
    None,
    Start,
    Continue,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub height: f32,
    pub exact: bool,
    /// Repeats at the top of each page.
    pub header: bool,
    pub src: Option<Arc<str>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub cols: Vec<f32>,
    pub rows: Vec<Row>,
    pub rtl: bool,
    pub align: Align,
    pub indent: f32,
    /// Top, end, bottom, start cell padding.
    pub pad: [f32; 4],
    pub src: Option<Arc<str>>,
    pub wrap: Option<Arc<Wrap>>,
}
#[derive(Debug, PartialEq)]
pub struct RawBlock {
    pub xml: String,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Arc<Para>),
    Table(Arc<Table>),
    Raw(Arc<RawBlock>),
}
#[derive(Clone, Debug)]
pub struct HfPart {
    pub blocks: Vec<Block>,
    /// Package path of an imported part.
    pub path: Option<Arc<str>>,
    pub edited: bool,
}
#[derive(Clone, Debug)]
pub struct Note {
    pub id: i64,
    pub blocks: Vec<Block>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub id: i64,
    pub author: String,
    pub date: String,
    pub text: String,
}
/// Text file details kept for saving in place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextFile {
    pub bom: Bom,
    pub crlf: bool,
    pub last_newline: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Bom {
    #[default]
    None,
    Utf8,
    /// Windows Arabic.
    Cp1256,
    Utf16Le,
    Utf16Be,
}
#[derive(Clone, Debug)]
pub struct Doc {
    pub body: Arc<Vec<Block>>,
    pub styles: Arc<Styles>,
    pub nums: Arc<Vec<Num>>,
    pub objs: Arc<Vec<Arc<Obj>>>,
    pub section: Arc<Section>,
    pub hf: Arc<Vec<Arc<HfPart>>>,
    pub notes: Arc<Vec<Arc<Note>>>,
    pub notes_edited: bool,
    pub comments: Arc<Vec<Comment>>,
    pub even_odd: bool,
    pub rtl: bool,
    pub ar: bool,
    pub pkg: Option<Arc<Package>>,
    pub main: Arc<str>,
    pub text_file: TextFile,
}
/// Which text a position belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Story {
    #[default]
    Body,
    Hf(u32),
    Note(i64),
}
/// Block index, then row, cell, block for every table around the paragraph.
pub type Path = Vec<u32>;
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct At {
    pub path: Path,
    pub byte: usize,
}
pub fn at(block: usize, byte: usize) -> At {
    At {
        path: vec![block as u32],
        byte,
    }
}
impl At {
    pub fn with(&self, byte: usize) -> At {
        At {
            path: self.path.clone(),
            byte,
        }
    }
    pub fn block(&self) -> usize {
        self.path.last().copied().unwrap_or(0) as usize
    }
    /// Path of the container: empty for the top level, else ending with a cell.
    pub fn parent(&self) -> &[u32] {
        &self.path[..self.path.len().saturating_sub(1)]
    }
}
pub fn new_para(style: Style, fmt: PFmt) -> Block {
    Block::Para(Arc::new(Para::new("", style, fmt)))
}
impl Doc {
    pub fn blank(ar: bool) -> Doc {
        let size = if ar { 14. } else { 12. };
        let styles = Styles::builtin("Arial", size, 1.5, 8.);
        let st = styles.fallback.latin.clone();
        Doc {
            body: Arc::new(vec![new_para(st, PFmt::default())]),
            styles: Arc::new(styles),
            nums: Arc::default(),
            objs: Arc::default(),
            section: Arc::new(Section {
                rtl: ar,
                ..Default::default()
            }),
            hf: Arc::default(),
            notes: Arc::default(),
            notes_edited: false,
            comments: Arc::default(),
            even_odd: false,
            rtl: ar,
            ar,
            pkg: None,
            main: "word/document.xml".into(),
            text_file: TextFile::default(),
        }
    }
    pub fn story(&self, s: Story) -> &[Block] {
        match s {
            Story::Body => &self.body,
            Story::Hf(i) => self.hf.get(i as usize).map_or(&[], |h| &h.blocks),
            Story::Note(id) => self
                .notes
                .iter()
                .find(|n| n.id == id)
                .map_or(&[], |n| &n.blocks),
        }
    }
    pub fn story_mut(&mut self, s: Story) -> &mut Vec<Block> {
        match s {
            Story::Hf(i) if (i as usize) < self.hf.len() => {
                let h = Arc::make_mut(&mut Arc::make_mut(&mut self.hf)[i as usize]);
                h.edited = true;
                &mut h.blocks
            }
            Story::Note(id) if self.notes.iter().any(|n| n.id == id) => {
                self.notes_edited = true;
                let v = Arc::make_mut(&mut self.notes);
                let i = v.iter().position(|n| n.id == id).unwrap_or(0);
                &mut Arc::make_mut(&mut v[i]).blocks
            }
            _ => Arc::make_mut(&mut self.body),
        }
    }
    pub fn obj(&self, id: u32) -> Option<&Arc<Obj>> {
        self.objs.get((id as usize).checked_sub(1)?)
    }
    /// Adds an object and returns its id. Equal run properties share one.
    pub fn intern(&mut self, o: Obj) -> u32 {
        if matches!(o, Obj::Ext { .. } | Obj::PageNumber | Obj::PageCount) {
            if let Some(i) = self.objs.iter().position(|x| **x == o) {
                return i as u32 + 1;
            }
        }
        Arc::make_mut(&mut self.objs).push(Arc::new(o));
        self.objs.len() as u32
    }
    pub fn picture(&self, id: u32) -> Option<&Picture> {
        match &**self.obj(id)? {
            Obj::Picture(p) => Some(p),
            _ => None,
        }
    }
    pub fn is_mark(&self, id: u32) -> bool {
        matches!(self.obj(id).map(|o| &**o), Some(Obj::Mark { .. }))
    }
    pub fn num(&self, id: u32) -> Option<&Num> {
        self.nums.iter().find(|n| n.id == id)
    }
    pub fn rtl_of(&self, p: &Para) -> bool {
        p.fmt
            .rtl
            .or_else(|| first_strong(&p.text))
            .unwrap_or(self.rtl)
    }
    pub fn resolve(&self, p: &Para) -> PRes {
        let f = p.fmt.over(&self.styles.get(p.fmt.style_id()).p);
        let list = f.list.filter(|l| l.num != 0 && self.num(l.num).is_some());
        let lvl = list.and_then(|l| self.num(l.num)?.levels.get(l.lvl as usize));
        // Word lets direct indents win over the list, and the list over the style.
        let ind = |d: Option<f32>, l: Option<f32>, s: Option<f32>| d.or(l).or(s).unwrap_or(0.);
        PRes {
            align: f.align.unwrap_or(Align::Start),
            rtl: self.rtl_of(p),
            start: ind(p.fmt.start, lvl.map(|l| l.indent), f.start),
            end: f.end.unwrap_or(0.),
            first: ind(p.fmt.first, lvl.map(|l| -l.hang), f.first),
            before: f.before.unwrap_or(0.),
            after: f.after.unwrap_or(0.),
            line: f.line.unwrap_or(Spacing::Times(1.)),
            keep_next: f.keep_next.unwrap_or(false),
            keep_lines: f.keep_lines.unwrap_or(false),
            break_before: f.break_before.unwrap_or(false),
            widow: f.widow.unwrap_or(true),
            contextual: f.contextual.unwrap_or(false),
            tabs: f.tabs,
            shade: f.shade.flatten(),
            borders: f.borders,
            list,
            outline: f.outline,
        }
    }
    /// Sections in order with the block index after each one's last block.
    pub fn sections(&self) -> Vec<(usize, Arc<Section>)> {
        let mut v = vec![];
        for (i, b) in self.body.iter().enumerate() {
            if let Block::Para(p) = b {
                if let Some(s) = &p.fmt.section {
                    v.push((i + 1, s.clone()))
                }
            }
        }
        v.push((self.body.len(), self.section.clone()));
        v
    }
    pub fn plain(&self) -> String {
        let mut s = String::new();
        plain(&self.body, &mut s);
        s
    }
}
pub fn plain(b: &[Block], out: &mut String) {
    each_para(b, &mut vec![], &mut |_, p| {
        if !out.is_empty() {
            out.push('\n')
        }
        out.extend(p.text.chars().filter_map(|c| match c {
            OBJ | PAGE_BREAK => None,
            LINE_BREAK => Some('\n'),
            c => Some(c),
        }))
    })
}
pub fn each_para(b: &[Block], path: &mut Path, f: &mut impl FnMut(&Path, &Arc<Para>)) {
    for (i, x) in b.iter().enumerate() {
        path.push(i as u32);
        match x {
            Block::Para(p) => f(path, p),
            Block::Table(t) => {
                for (r, row) in t.rows.iter().enumerate() {
                    for (c, cell) in row.cells.iter().enumerate() {
                        if cell.merge != VMerge::Continue {
                            path.extend([r as u32, c as u32]);
                            each_para(&cell.blocks, path, f);
                            path.truncate(path.len() - 2)
                        }
                    }
                }
            }
            Block::Raw(_) => {}
        }
        path.pop();
    }
}
/// Rewrites every paragraph for which `f` returns a replacement.
pub fn map_paras(b: &mut [Block], f: &mut impl FnMut(&Para) -> Option<Para>) {
    for x in b {
        match x {
            Block::Para(p) => {
                if let Some(n) = f(p) {
                    *p = Arc::new(n)
                }
            }
            Block::Table(t) => {
                let mut n = (**t).clone();
                for c in n.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    map_paras(&mut c.blocks, f)
                }
                if n != **t {
                    *t = Arc::new(n)
                }
            }
            Block::Raw(_) => {}
        }
    }
}
pub fn container<'a>(b: &'a [Block], parent: &[u32]) -> Option<&'a [Block]> {
    match parent {
        [] => Some(b),
        [i, r, c, rest @ ..] => match b.get(*i as usize)? {
            Block::Table(t) => container(
                &t.rows.get(*r as usize)?.cells.get(*c as usize)?.blocks,
                rest,
            ),
            _ => None,
        },
        _ => None,
    }
}
pub fn container_mut<'a>(b: &'a mut Vec<Block>, parent: &[u32]) -> Option<&'a mut Vec<Block>> {
    match parent {
        [] => Some(b),
        [i, r, c, rest @ ..] => match b.get_mut(*i as usize)? {
            Block::Table(t) => container_mut(
                &mut Arc::make_mut(t)
                    .rows
                    .get_mut(*r as usize)?
                    .cells
                    .get_mut(*c as usize)?
                    .blocks,
                rest,
            ),
            _ => None,
        },
        _ => None,
    }
}
pub fn para<'a>(b: &'a [Block], path: &[u32]) -> Option<&'a Arc<Para>> {
    let (last, parent) = path.split_last()?;
    match container(b, parent)?.get(*last as usize)? {
        Block::Para(p) => Some(p),
        _ => None,
    }
}
pub fn para_mut<'a>(b: &'a mut Vec<Block>, path: &[u32]) -> Option<&'a mut Para> {
    let (last, parent) = path.split_last()?;
    match container_mut(b, parent)?.get_mut(*last as usize)? {
        Block::Para(p) => Some(Arc::make_mut(p)),
        _ => None,
    }
}
pub fn table<'a>(b: &'a [Block], path: &[u32]) -> Option<&'a Arc<Table>> {
    let (last, parent) = path.split_last()?;
    match container(b, parent)?.get(*last as usize)? {
        Block::Table(t) => Some(t),
        _ => None,
    }
}
pub fn table_mut<'a>(b: &'a mut Vec<Block>, path: &[u32]) -> Option<&'a mut Table> {
    let (last, parent) = path.split_last()?;
    match container_mut(b, parent)?.get_mut(*last as usize)? {
        Block::Table(t) => Some(Arc::make_mut(t)),
        _ => None,
    }
}
fn edge_para(b: &[Block], last: bool) -> Option<Path> {
    let inside = |(i, x): (usize, &Block)| match x {
        Block::Para(_) => Some(vec![i as u32]),
        Block::Table(t) => {
            let mut cells: Vec<_> = t
                .rows
                .iter()
                .enumerate()
                .flat_map(|(r, row)| row.cells.iter().enumerate().map(move |(c, x)| (r, c, x)))
                .filter(|x| x.2.merge != VMerge::Continue)
                .collect();
            if last {
                cells.reverse()
            }
            cells.into_iter().find_map(|(r, c, x)| {
                let mut p = vec![i as u32, r as u32, c as u32];
                p.extend(edge_para(&x.blocks, last)?);
                Some(p)
            })
        }
        Block::Raw(_) => None,
    };
    if last {
        b.iter().enumerate().rev().find_map(inside)
    } else {
        b.iter().enumerate().find_map(inside)
    }
}
pub fn first_para(b: &[Block]) -> Path {
    edge_para(b, false).unwrap_or_else(|| vec![0])
}
pub fn last_para(b: &[Block]) -> Path {
    edge_para(b, true).unwrap_or_else(|| vec![0])
}
/// The paragraph after or before `path` in reading order, through tables.
pub fn step_para(b: &[Block], path: &[u32], fwd: bool) -> Option<Path> {
    let i = *path.first()? as usize;
    if let ([_, r, c, rest @ ..], Some(Block::Table(t))) = (path, b.get(i)) {
        let (r, c) = (*r as usize, *c as usize);
        let inside = t.rows.get(r)?.cells.get(c)?;
        if let Some(p) = step_para(&inside.blocks, rest, fwd) {
            let mut v = path[..3].to_vec();
            v.extend(p);
            return Some(v);
        }
        let mut cells: Vec<(usize, usize)> = t
            .rows
            .iter()
            .enumerate()
            .flat_map(|(r, row)| (0..row.cells.len()).map(move |c| (r, c)))
            .filter(|x| if fwd { *x > (r, c) } else { *x < (r, c) })
            .filter(|x| t.rows[x.0].cells[x.1].merge != VMerge::Continue)
            .collect();
        if !fwd {
            cells.reverse()
        }
        for (r, c) in cells {
            if let Some(p) = edge_para(&t.rows[r].cells[c].blocks, !fwd) {
                let mut v = vec![i as u32, r as u32, c as u32];
                v.extend(p);
                return Some(v);
            }
        }
    }
    let shift = |mut p: Path, d: usize| {
        p[0] += d as u32;
        p
    };
    if fwd {
        let n = i + 1;
        edge_para(b.get(n..)?, false).map(|p| shift(p, n))
    } else {
        edge_para(&b[..i.min(b.len())], true)
    }
}
struct H(std::hash::DefaultHasher);
impl std::fmt::Write for H {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}
/// Fingerprint of a paragraph without its source markup.
pub fn para_hash(p: &Para) -> u64 {
    let mut h = H(std::hash::DefaultHasher::new());
    let _ = write!(h, "{:?}{:?}", p.text, p.runs);
    let f = PFmt {
        src: None,
        wrap: None,
        ..p.fmt.clone()
    };
    let _ = write!(h, "{f:?}");
    h.0.finish()
}
pub fn is_cs(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x200f)
}
/// Splits text into Latin and complex-script pieces. Neutral characters stay with the piece before them.
pub fn split_scripts(s: &str, rtl: bool) -> Vec<(usize, bool)> {
    let mut v: Vec<(usize, bool)> = vec![];
    let mut strong = false;
    for c in s.chars() {
        let k = if is_cs(c) {
            Some(true)
        } else if c.is_alphabetic() {
            Some(false)
        } else {
            None
        };
        match (v.last_mut(), k) {
            (None, k) => v.push((c.len_utf8(), k.unwrap_or(rtl))),
            (Some(l), Some(k)) if k != l.1 && !strong => {
                l.1 = k;
                l.0 += c.len_utf8()
            }
            (Some(l), Some(k)) if k != l.1 => v.push((c.len_utf8(), k)),
            (Some(l), _) => l.0 += c.len_utf8(),
        }
        strong |= k.is_some();
    }
    v
}
// ---- numbers ----
const AR_ALPHA: &str = "أبتثجحخدذرزسشصضطظعغفقكلمنهوي";
const AR_ABJAD: &str = "أبجدهوزحطيكلمنسعفصقرشتثخذضظغ";
pub fn format_number(fmt: &str, n: u32) -> String {
    let letters = |set: &str| {
        let v: Vec<char> = set.chars().collect();
        let i = n.max(1) as usize - 1;
        let s: String = std::iter::repeat_n(v[i % v.len()], (i / v.len() + 1).min(20)).collect();
        // A lone heh is written in its initial form with a tatweel.
        if s == "ه" {
            "هـ".into()
        } else {
            s
        }
    };
    let roman = || {
        let mut n = n.min(9999);
        let mut s = String::new();
        for (v, r) in [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ] {
            while n >= v {
                s.push_str(r);
                n -= v
            }
        }
        s
    };
    match fmt {
        "lowerLetter" => letters("abcdefghijklmnopqrstuvwxyz"),
        "upperLetter" => letters("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        "lowerRoman" => roman(),
        "upperRoman" => roman().to_uppercase(),
        "arabicAlpha" => letters(AR_ALPHA),
        "arabicAbjad" => letters(AR_ABJAD),
        "hindiNumbers" => warraq_ui::ui::digits(n, true),
        "decimalZero" => format!("{n:02}"),
        "none" => String::new(),
        "numberInDash" => format!("- {n} -"),
        _ => n.to_string(),
    }
}
pub const BULLETS: [&str; 3] = ["•", "◦", "▪"];
/// Levels for a new list. `kind` is "bullet", "number" or a Word number format.
pub fn new_levels(kind: &str) -> Vec<Level> {
    (0..9)
        .map(|i| {
            let fmt = match kind {
                "bullet" => "bullet",
                "number" => ["decimal", "lowerLetter", "lowerRoman"][i % 3],
                "arabicAlpha" => ["arabicAlpha", "decimal", "lowerRoman"][i % 3],
                k if i % 3 == 0 => k,
                _ => ["decimal", "lowerLetter", "lowerRoman"][i % 3],
            };
            Level {
                fmt: fmt.into(),
                text: if fmt == "bullet" {
                    BULLETS[i % 3].into()
                } else {
                    format!("%{}.", i + 1)
                },
                start: 1,
                indent: (i + 1) as f32 * 48.,
                hang: 24.,
                font: None,
            }
        })
        .collect()
}
/// Running list counters in document order.
#[derive(Default)]
pub struct Counter {
    at: HashMap<u32, [u32; 9]>,
    seen: std::collections::HashSet<u32>,
}
impl Counter {
    pub fn next(&mut self, d: &Doc, l: ListRef) -> String {
        let Some(n) = d.num(l.num) else {
            return String::new();
        };
        let lvl = (l.lvl as usize).min(8);
        // A new list that shares a definition starts over at its first item, as in Word.
        let fresh = self.seen.insert(n.id);
        let e = self.at.entry(n.group).or_insert([0; 9]);
        if fresh && n.levels.first().is_some_and(|l| l.start != 1) {
            e[0] = 0
        }
        let start = |i: usize| n.levels.get(i).map_or(1, |l| l.start);
        for (i, v) in e.iter_mut().enumerate().take(lvl) {
            if *v == 0 {
                *v = start(i)
            }
        }
        e[lvl] = if e[lvl] == 0 {
            start(lvl)
        } else {
            e[lvl].saturating_add(1)
        };
        e[lvl + 1..].fill(0);
        let Some(level) = n.levels.get(lvl) else {
            return String::new();
        };
        if &*level.fmt == "bullet" {
            return bullet(&level.text, level.font.as_deref());
        }
        let mut s = level.text.clone();
        for (i, v) in e.iter().enumerate().take(lvl + 1) {
            let key = format!("%{}", i + 1);
            if s.contains(&key) {
                let f = n.levels.get(i).map_or("decimal", |l| &l.fmt);
                s = s.replace(&key, &format_number(f, *v))
            }
        }
        s
    }
}
/// Symbol fonts store bullets in the private use area.
fn bullet(s: &str, font: Option<&str>) -> String {
    let wing = font.is_some_and(|f| f.starts_with("Wingdings"));
    s.chars()
        .map(|c| match c as u32 {
            0xf0b7 | 0xb7 => '•',
            0x6f if font == Some("Courier New") => '◦',
            0xf0a7 | 0xa7 if wing => '▪',
            0xf0d8 | 0xd8 if wing => '➢',
            0xf0fc | 0xfc if wing => '✓',
            0xf076 | 0x76 if wing => '❖',
            0xf000..=0xf0ff => '•',
            _ => c,
        })
        .collect()
}
/// Only link targets that are safe to hand to the system.
pub fn safe_href(s: &str) -> Option<String> {
    let s = s.trim();
    let l = s.to_ascii_lowercase();
    (s.len() < 2000
        && !s.chars().any(char::is_control)
        && ["http://", "https://", "mailto:", "tel:", "#"]
            .iter()
            .any(|p| l.starts_with(p)))
    .then(|| s.to_owned())
}
/// Image type from the first bytes.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'B', b'M', ..] => Some("bmp"),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some("tiff"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}
/// Marks source properties as edited: the writer replaces what the editor sets and keeps the rest.
pub fn edited(src: &mut Option<Arc<str>>) {
    if let Some(s) = src
        .as_deref()
        .filter(|s| !s.contains(EDITED) && *s != "before")
    {
        *src = s
            .rfind("</")
            .map(|i| format!("{}{EDITED}{}", &s[..i], &s[i..]).into())
    }
}
pub const EDITED: &str = "<w:edited/>";
