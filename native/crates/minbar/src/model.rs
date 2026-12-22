//! The deck: masters, layouts, slides and objects. Coordinates are points on the slide.
//! Everything is behind `Arc`, so an undo snapshot costs one pointer per slide.
use std::sync::Arc;
use warraq_ooxml::{Node, Package};
use warraq_ui::edit::{Flow, RichPara};
use warraq_ui::gfx::{Dash, Gradient};
use warraq_ui::text::{Align, Style};
use warraq_ui::theme::{pt, rect, rgb, Color, Point, Rect};

pub const MAX_SLIDES: usize = 2000;
pub const MAX_OBJS: usize = 4000;
pub const SIZES: [(&str, f32, f32); 3] = [
    ("16:9", 960., 540.),
    ("16:10", 864., 540.),
    ("4:3", 720., 540.),
];

// ---- theme colours ----
// A document colour is either literal or a theme slot. A slot is stored in `Color` with a negative
// alpha: r = slot, g = luminance factor, b = luminance offset. It therefore fits text runs too.
pub const BG: u8 = 0;
pub const INK: u8 = 1;
pub const CARD: u8 = 2;
pub const MUTED: u8 = 3;
pub const ACCENT: u8 = 4;
pub const HLINK: u8 = 10;
/// Colour names of `a:schemeClr` in slot order.
pub const SLOTS: [&str; 12] = [
    "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];
pub fn slot(n: u8) -> Color {
    slot_mod(n, 1., 0., 1.)
}
pub fn slot_mod(n: u8, lum: f32, off: f32, alpha: f32) -> Color {
    Color {
        r: n as f32,
        g: lum,
        b: off,
        a: -alpha.clamp(0.01, 1.),
    }
}
/// Quiet lines that work on any background.
pub fn faint() -> Color {
    slot_mod(INK, 1., 0., 0.2)
}
pub fn as_slot(c: Color) -> Option<u8> {
    (c.a < 0.).then_some((c.r as u8).min(11))
}
pub fn to_hsl(c: Color) -> (f32, f32, f32) {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let (l, d) = ((max + min) / 2., max - min);
    if d <= 0. {
        return (0., 0., l);
    }
    let s = d / (1. - (2. * l - 1.).abs()).max(1e-6);
    let h = if max == c.r {
        ((c.g - c.b) / d).rem_euclid(6.)
    } else if max == c.g {
        (c.b - c.r) / d + 2.
    } else {
        (c.r - c.g) / d + 4.
    };
    (h * 60., s.min(1.), l)
}
pub fn from_hsl(h: f32, s: f32, l: f32, a: f32) -> Color {
    let (s, l) = (s.clamp(0., 1.), l.clamp(0., 1.));
    let c = (1. - (2. * l - 1.).abs()) * s;
    let h = h.rem_euclid(360.) / 60.;
    let x = c * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u8 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = l - c / 2.;
    Color {
        r: r + m,
        g: g + m,
        b: b + m,
        a,
    }
}
/// Colours and fonts of one master.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub colors: [Color; 12],
    pub head: Arc<str>,
    pub body: Arc<str>,
}
pub const HEAD_FONT: &str = "+mj";
pub const BODY_FONT: &str = "+mn";
impl Palette {
    pub fn color(&self, c: Color) -> Color {
        let Some(i) = as_slot(c) else { return c };
        let base = self.colors[i as usize];
        if c.g == 1. && c.b == 0. {
            return base.alpha(-c.a);
        }
        let (h, s, l) = to_hsl(base);
        from_hsl(h, s, l * c.g + c.b, -c.a)
    }
    pub fn font(&self, f: &Arc<str>) -> Arc<str> {
        match &**f {
            HEAD_FONT => self.head.clone(),
            BODY_FONT => self.body.clone(),
            _ => f.clone(),
        }
    }
    pub fn dark(&self) -> bool {
        self.colors[0].luminance() < 0.2
    }
    pub fn resolve(&self, s: &Style) -> Style {
        Style {
            family: self.font(&s.family),
            color: Some(self.color(s.color.unwrap_or(slot(INK)))),
            highlight: s.highlight.map(|c| self.color(c)),
            object: 0,
            ..s.clone()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Deco {
    None,
    Side,
    Top,
    Band,
}
pub struct Preset {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    head: &'static str,
    body: &'static str,
    pub deco: Deco,
    /// bg ink muted card accent accent2 accent3 line
    c: [u32; 8],
}
#[rustfmt::skip]
pub const PRESETS: [Preset; 8] = [
    Preset { id: "amber", en: "Amber", ar: "عنبر", head: "Cairo", body: "Cairo", deco: Deco::Side, c: [0xFFFBF5, 0x2A1D0E, 0x7A6A58, 0xF6EBDD, 0xB8620A, 0x2D5FA8, 0x1B7A53, 0xE3D5C1] },
    Preset { id: "night", en: "Night", ar: "ليل", head: "Tajawal", body: "Tajawal", deco: Deco::Top, c: [0x101A2B, 0xF4EFE6, 0xA9B4C6, 0x1A2840, 0xF0A24A, 0x7FAEF0, 0x4CC38A, 0x2A3A57] },
    Preset { id: "sand", en: "Sand", ar: "رمل", head: "Amiri", body: "Almarai", deco: Deco::Band, c: [0xF7F1E5, 0x33261A, 0x80705E, 0xEBDFC9, 0x8C5A2B, 0x3F6B63, 0xB04A33, 0xD9C9AA] },
    Preset { id: "ocean", en: "Ocean", ar: "محيط", head: "IBM Plex Sans Arabic", body: "IBM Plex Sans Arabic", deco: Deco::Top, c: [0xFFFFFF, 0x10233F, 0x5C6B82, 0xEAF1FB, 0x1F6FEB, 0x0F9D8A, 0xE5603D, 0xD4DEEE] },
    Preset { id: "forest", en: "Forest", ar: "غابة", head: "Cairo", body: "Tajawal", deco: Deco::Side, c: [0xF6FAF6, 0x14281D, 0x5C7365, 0xE2EFE5, 0x1B7A53, 0xC2831B, 0x2D5FA8, 0xC9DDCE] },
    Preset { id: "rose", en: "Rose", ar: "ورد", head: "Tajawal", body: "Tajawal", deco: Deco::Band, c: [0xFFF7F5, 0x2B1612, 0x85625B, 0xFBE5DF, 0xBF3B24, 0x7A3E8C, 0x2F6B7A, 0xEFCFC7] },
    Preset { id: "ink", en: "Ink", ar: "حبر", head: "Arial", body: "Arial", deco: Deco::None, c: [0xFFFFFF, 0x111111, 0x666666, 0xF0F0F0, 0x111111, 0xB8620A, 0x2D5FA8, 0xDDDDDD] },
    Preset { id: "dusk", en: "Dusk", ar: "غسق", head: "Cairo", body: "Cairo", deco: Deco::Side, c: [0x1D1830, 0xF2ECF8, 0xB3A9C9, 0x2A2342, 0xE58BC0, 0x8FB8FF, 0xF0C46A, 0x3A3159] },
];
impl Preset {
    pub fn palette(&self) -> Palette {
        let [bg, ink, muted, card, a, a2, a3, _] = self.c.map(rgb);
        let soft = |c: Color| c.mix(bg, 0.4);
        Palette {
            colors: [
                bg,
                ink,
                card,
                muted,
                a,
                a2,
                a3,
                soft(a),
                soft(a2),
                soft(a3),
                a,
                muted,
            ],
            head: self.head.into(),
            body: self.body.into(),
        }
    }
}
#[rustfmt::skip]
pub const FONT_MENU: [&str; 20] = [
    "Cairo", "Tajawal", "Almarai", "IBM Plex Sans Arabic", "Amiri", "Noto Naskh Arabic", "Scheherazade New", "Lateef", "Reem Kufi", "Aref Ruqaa",
    "Arial", "Times New Roman", "Calibri", "Cambria", "Georgia", "Courier New", "Lato", "PT Serif", "Caveat", "Dancing Script",
];
pub const SIZE_STEPS: [f32; 19] = [
    8., 10., 12., 14., 16., 18., 20., 24., 28., 32., 36., 40., 44., 48., 54., 60., 72., 88., 96.,
];

// ---- text ----
/// A soft line break inside a paragraph.
pub const BREAK: char = '\u{2028}';
/// `Style::object` value of an automatic slide number.
pub const FIELD_NUM: u32 = 1;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Bullet {
    #[default]
    None,
    Char(char),
    /// 1. 2. 3.
    Num,
    /// Arabic-Indic digits
    NumAr,
    /// أ ب ج
    Abjad,
    Alpha,
    Roman,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParaFmt {
    pub align: Align,
    /// None follows the first strong letter, then the deck.
    pub rtl: Option<bool>,
    pub bullet: Bullet,
    pub level: u8,
    /// Multiple of the font's line height. 0 means single.
    pub line: f32,
    /// Exact line height in points. 0 means not set.
    pub exact: f32,
    pub before: f32,
    pub after: f32,
    /// Text start and first-line offset, when the file sets them.
    pub margin: Option<(f32, f32)>,
}
pub const INDENT: f32 = 28.;
impl ParaFmt {
    /// Start edge of the text, and of the first line or its marker.
    pub fn indents(&self) -> (f32, f32) {
        if let Some((m, i)) = self.margin {
            return (m, m + i);
        }
        let l = self.level as f32 * INDENT;
        match self.bullet {
            Bullet::None => (l, l),
            _ => (l + INDENT, l),
        }
    }
}
pub type Text = Flow<ParaFmt>;
pub type Par = RichPara<ParaFmt>;
/// Inherited look for each of the nine outline levels.
pub type Levels = Vec<(Style, ParaFmt)>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    None,
    /// Shrink text to the box.
    Shrink,
    /// Grow the box to the text.
    Grow,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Top,
    Middle,
    Bottom,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub flow: Text,
    pub anchor: Anchor,
    /// left, top, right, bottom
    pub inset: [f32; 4],
    pub fit: Fit,
    pub wrap: bool,
    /// Text rotation: 0, 90 or 270.
    pub vert: u16,
    /// Placeholder look. Runs equal to it are saved as inherited.
    pub levels: Option<Arc<Levels>>,
}
pub const INSETS: [f32; 4] = [7.2, 3.6, 7.2, 3.6];
pub fn style(size: f32) -> Style {
    Style {
        color: Some(slot(INK)),
        ..Style::new(BODY_FONT, size)
    }
}
impl Body {
    pub fn new(text: &str, style: Style, fmt: ParaFmt) -> Body {
        Body {
            flow: Flow {
                paras: text
                    .split('\n')
                    .map(|l| RichPara::new(l, style.clone(), fmt))
                    .collect(),
            },
            anchor: Anchor::Top,
            inset: INSETS,
            fit: Fit::None,
            wrap: true,
            vert: 0,
            levels: None,
        }
    }
    /// Replaces the text but keeps the look of the first paragraph.
    pub fn set_text(&mut self, text: &str) {
        let (s, f) = (self.flow.paras[0].runs[0].1.clone(), self.flow.paras[0].fmt);
        self.flow = Body::new(text, s, f).flow
    }
    /// Moves inherited formatting to another placeholder look and keeps direct formatting.
    pub fn rebase(&mut self, new: &Arc<Levels>) {
        let old = self.levels.replace(new.clone());
        for p in &mut self.flow.paras {
            let i = (p.fmt.level as usize).min(8);
            let (Some(n), o) = (new.get(i), old.as_ref().and_then(|o| o.get(i))) else {
                continue;
            };
            let inherits = |f: &dyn Fn(&(Style, ParaFmt)) -> bool| o.is_none_or(f);
            for (_, s) in &mut p.runs {
                if inherits(&|o| o.0.size == s.size) {
                    s.size = n.0.size
                }
                if inherits(&|o| o.0.family == s.family) {
                    s.family = n.0.family.clone()
                }
                if inherits(&|o| o.0.color == s.color) {
                    s.color = n.0.color
                }
                if inherits(&|o| o.0.weight == s.weight) {
                    s.weight = n.0.weight
                }
                if inherits(&|o| o.0.italic == s.italic) {
                    s.italic = n.0.italic
                }
            }
            let f = &mut p.fmt;
            if inherits(&|o| o.1.align == f.align) {
                f.align = n.1.align
            }
            if inherits(&|o| o.1.bullet == f.bullet) {
                f.bullet = n.1.bullet;
                f.margin = n.1.margin
            }
            if inherits(&|o| o.1.before == f.before) {
                f.before = n.1.before
            }
            if inherits(&|o| o.1.line == f.line) {
                f.line = n.1.line
            }
        }
    }
}

// ---- objects ----
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    None,
    Solid(Color),
    Gradient(Gradient),
    Picture(Arc<Media>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
    pub dash: Dash,
}
/// Picture bytes shared by every use of the picture.
#[derive(Debug)]
pub struct Media {
    pub bytes: Vec<u8>,
    pub ext: String,
    /// Source part in the opened file.
    pub part: Option<String>,
}
impl PartialEq for Media {
    fn eq(&self, o: &Media) -> bool {
        std::ptr::eq(self, o) || self.bytes == o.bytes
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mask {
    Rect,
    Round,
    Ellipse,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tip {
    #[default]
    None,
    Arrow,
    Dot,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Straight,
    Elbow,
    Curve,
}
/// A line end attached to a side of another object: 0 top, 1 left, 2 bottom, 3 right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joint {
    pub obj: u32,
    pub site: u8,
}
/// A freeform outline in its own coordinate space.
#[derive(Clone, Debug, PartialEq)]
pub struct Freeform {
    pub w: f32,
    pub h: f32,
    pub segs: Vec<Pen>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pen {
    Move(f32, f32),
    Line(f32, f32),
    Cubic([f32; 6]),
    Close,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// DrawingML preset name.
    pub geom: Arc<str>,
    /// First adjustment as a fraction, when it differs from the preset's default.
    pub adj: Option<f32>,
    pub path: Option<Arc<Freeform>>,
    pub fill: Fill,
    pub line: Option<Stroke>,
    /// Plain text box without its own look.
    pub text_box: bool,
    pub body: Body,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub media: Option<Arc<Media>>,
    /// Hidden part of each side: left, top, right, bottom.
    pub crop: [f32; 4],
    pub mask: Mask,
    pub line: Option<Stroke>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub line: Stroke,
    pub route: Route,
    pub start: Tip,
    pub end: Tip,
    pub from: Option<Joint>,
    pub to: Option<Joint>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub body: Body,
    /// None uses the table look.
    pub fill: Option<Fill>,
    /// left, top, right, bottom. Outer None uses the table look, inner None hides the line.
    pub edges: [Option<Option<Stroke>>; 4],
    pub cols: u16,
    pub rows: u16,
    /// Covered by a merged neighbour.
    pub merged: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub h: f32,
    pub cells: Vec<Cell>,
}
/// The part of a table style this editor draws.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub id: String,
    pub fill: Option<Color>,
    pub band: Option<Color>,
    pub header: Option<Color>,
    pub header_ink: Option<Color>,
    pub header_bold: bool,
    pub ink: Option<Color>,
    pub line: Option<Stroke>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub cols: Vec<f32>,
    pub rows: Vec<Row>,
    pub header: bool,
    pub band: bool,
    /// First column on the right.
    pub rtl: bool,
    pub look: Arc<Look>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Shape(Shape),
    Picture(Picture),
    Wire(Wire),
    Table(Table),
    Chart(Arc<warraq_chart::Chart>),
    /// Children use slide coordinates before the group's own rotation.
    Group(Vec<Arc<Obj>>),
    /// Kept as is, for example SmartArt or media. Shows its fallback picture when the file has one.
    Other {
        label: String,
        preview: Option<Arc<Media>>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhRole {
    Title,
    Subtitle,
    Body,
    Picture,
    Number,
    Footer,
    Date,
    Other,
}
/// Link to a layout placeholder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ph {
    pub role: PhRole,
    pub idx: u32,
    /// Original `type` attribute.
    pub kind: Option<String>,
}
/// The markup an object came from, with the object as it was parsed.
#[derive(Debug)]
pub struct Raw {
    pub node: Node,
    pub orig: Obj,
    /// Part whose relationships the markup uses.
    pub part: Arc<str>,
}
#[derive(Clone, Debug)]
pub struct Obj {
    /// Unique on its slide.
    pub id: u32,
    pub name: String,
    pub alt: String,
    pub r: Rect,
    /// Clockwise degrees.
    pub rot: f32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub lock: bool,
    /// Hidden in the file's selection pane. Kept but not drawn.
    pub hidden: bool,
    pub opacity: f32,
    pub shadow: bool,
    pub link: Option<Arc<str>>,
    pub ph: Option<Ph>,
    pub kind: Kind,
    pub raw: Option<Arc<Raw>>,
}
impl PartialEq for Obj {
    /// Compares what the editor can change. The source markup is not part of it.
    fn eq(&self, o: &Obj) -> bool {
        self.id == o.id
            && self.r == o.r
            && self.rot == o.rot
            && (self.flip_h, self.flip_v, self.lock, self.shadow)
                == (o.flip_h, o.flip_v, o.lock, o.shadow)
            && self.opacity == o.opacity
            && self.name == o.name
            && self.hidden == o.hidden
            && self.alt == o.alt
            && self.link == o.link
            && self.ph == o.ph
            && self.kind == o.kind
    }
}
impl Obj {
    pub fn new(name: &str, r: Rect, kind: Kind) -> Obj {
        Obj {
            id: 0,
            name: name.into(),
            alt: String::new(),
            r,
            rot: 0.,
            flip_h: false,
            flip_v: false,
            lock: false,
            hidden: false,
            opacity: 1.,
            shadow: false,
            link: None,
            ph: None,
            kind,
            raw: None,
        }
    }
    pub fn body(&self) -> Option<&Body> {
        match &self.kind {
            Kind::Shape(s) => Some(&s.body),
            _ => None,
        }
    }
    pub fn body_mut(&mut self) -> Option<&mut Body> {
        match &mut self.kind {
            Kind::Shape(s) => Some(&mut s.body),
            _ => None,
        }
    }
    pub fn is_role(&self, r: PhRole) -> bool {
        self.ph.as_ref().is_some_and(|p| p.role == r)
    }
    /// A placeholder still waiting for content. Hidden outside the editor.
    pub fn is_empty_ph(&self) -> bool {
        self.ph.is_some() && self.body().is_some_and(|b| b.flow.is_empty())
    }
    pub fn is_wire(&self) -> bool {
        matches!(self.kind, Kind::Wire(_))
    }
    pub fn kind_label(&self, ar: bool) -> &'static str {
        let (en, a) = match &self.kind {
            Kind::Shape(s) if s.text_box => ("Text box", "مربع نص"),
            Kind::Shape(_) => ("Shape", "شكل"),
            Kind::Picture(_) => ("Picture", "صورة"),
            Kind::Wire(_) => ("Line", "خط"),
            Kind::Table(_) => ("Table", "جدول"),
            Kind::Chart(_) => ("Chart", "مخطط"),
            Kind::Group(_) => ("Group", "مجموعة"),
            Kind::Other { .. } => ("Object", "عنصر"),
        };
        if ar {
            a
        } else {
            en
        }
    }
    /// Bounds after rotation.
    pub fn bounds(&self) -> Rect {
        if self.rot == 0. {
            return self.r;
        }
        let (s, c) = self.rot.to_radians().sin_cos();
        let (w, h) = (
            self.r.w * c.abs() + self.r.h * s.abs(),
            self.r.w * s.abs() + self.r.h * c.abs(),
        );
        let m = self.r.center();
        rect(m.x - w / 2., m.y - h / 2., w, h)
    }
    /// A slide point in the object's unrotated space.
    pub fn local(&self, p: Point) -> Point {
        turn(p, self.r.center(), -self.rot)
    }
    /// Start and end of a line after flips and rotation.
    pub fn ends(&self) -> (Point, Point) {
        let r = self.r;
        let (x1, x2) = if self.flip_h {
            (r.right(), r.x)
        } else {
            (r.x, r.right())
        };
        let (y1, y2) = if self.flip_v {
            (r.bottom(), r.y)
        } else {
            (r.y, r.bottom())
        };
        let c = r.center();
        (turn(pt(x1, y1), c, self.rot), turn(pt(x2, y2), c, self.rot))
    }
    pub fn set_ends(&mut self, a: Point, b: Point) {
        self.rot = 0.;
        self.flip_h = b.x < a.x;
        self.flip_v = b.y < a.y;
        self.r = rect(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        );
    }
    pub fn site(&self, i: u8) -> Point {
        let (r, c) = (self.r, self.r.center());
        let p = match i {
            0 => pt(c.x, r.y),
            1 => pt(r.x, c.y),
            2 => pt(c.x, r.bottom()),
            _ => pt(r.right(), c.y),
        };
        turn(p, c, self.rot)
    }
    /// Moves without resizing. Children of a group follow.
    pub fn shift(&mut self, dx: f32, dy: f32) {
        self.r = self.r.offset(dx, dy);
        if let Kind::Group(v) = &mut self.kind {
            for c in v {
                Arc::make_mut(c).shift(dx, dy)
            }
        }
    }
    /// Changes the frame. Tables, groups and their children scale with it.
    pub fn set_frame(&mut self, n: Rect) {
        let o = self.r;
        let (kx, ky) = (
            if o.w > 0. { n.w / o.w } else { 1. },
            if o.h > 0. { n.h / o.h } else { 1. },
        );
        self.r = n;
        match &mut self.kind {
            Kind::Table(t) => {
                if kx != 1. {
                    t.cols.iter_mut().for_each(|c| *c *= kx)
                }
                if ky != 1. {
                    t.rows.iter_mut().for_each(|r| r.h *= ky)
                }
            }
            Kind::Group(v) => {
                for c in v {
                    let c = Arc::make_mut(c);
                    let r = c.r;
                    c.set_frame(rect(
                        n.x + (r.x - o.x) * kx,
                        n.y + (r.y - o.y) * ky,
                        r.w * kx,
                        r.h * ky,
                    ))
                }
            }
            _ => {}
        }
    }
    /// Scales text sizes and line widths too, for slide size and group changes.
    pub fn scale_text(&mut self, k: f32) {
        let f = |b: &mut Body| {
            for p in &mut b.flow.paras {
                for r in &mut p.runs {
                    r.1.size = (r.1.size * k * 2.).round().max(2.) / 2.
                }
            }
        };
        match &mut self.kind {
            Kind::Shape(s) => f(&mut s.body),
            Kind::Table(t) => {
                for r in &mut t.rows {
                    r.cells.iter_mut().for_each(|c| f(&mut c.body))
                }
            }
            Kind::Group(v) => v.iter_mut().for_each(|c| Arc::make_mut(c).scale_text(k)),
            _ => {}
        }
    }
    /// Every text body with a description of where it is.
    pub fn each_body<'a>(&'a self, f: &mut dyn FnMut(&'a Obj, Option<(usize, usize)>, &'a Body)) {
        match &self.kind {
            Kind::Shape(s) => f(self, None, &s.body),
            Kind::Table(t) => {
                for (i, r) in t.rows.iter().enumerate() {
                    for (j, c) in r.cells.iter().enumerate().filter(|c| !c.1.merged) {
                        f(self, Some((i, j)), &c.body)
                    }
                }
            }
            Kind::Group(v) => v.iter().for_each(|o| o.each_body(f)),
            _ => {}
        }
    }
    pub fn each_body_mut(&mut self, f: &mut dyn FnMut(&mut Body)) {
        match &mut self.kind {
            Kind::Shape(s) => f(&mut s.body),
            Kind::Table(t) => {
                for r in &mut t.rows {
                    r.cells
                        .iter_mut()
                        .filter(|c| !c.merged)
                        .for_each(|c| f(&mut c.body))
                }
            }
            Kind::Group(v) => v.iter_mut().for_each(|o| Arc::make_mut(o).each_body_mut(f)),
            _ => {}
        }
    }
}
pub fn turn(p: Point, c: Point, deg: f32) -> Point {
    if deg == 0. {
        return p;
    }
    let (s, k) = deg.to_radians().sin_cos();
    let (x, y) = (p.x - c.x, p.y - c.y);
    pt(c.x + x * k - y * s, c.y + x * s + y * k)
}

// ---- tables ----
pub const MAX_ROWS: usize = 200;
pub const MAX_COLS: usize = 60;
/// Style id written for the editor's own table look.
pub const LOOK_ID: &str = "{8B2C0E5A-4D1F-4C5B-9E57-3A6D2F1C7B40}";
pub fn own_look() -> Arc<Look> {
    Arc::new(Look {
        id: LOOK_ID.into(),
        fill: None,
        band: Some(slot(CARD)),
        header: Some(slot(ACCENT)),
        header_ink: Some(Color::WHITE),
        header_bold: true,
        ink: None,
        line: Some(Stroke {
            color: faint(),
            width: 1.,
            dash: Dash::Solid,
        }),
    })
}
impl Cell {
    pub fn new(size: f32) -> Cell {
        let mut body = Body::new("", style(size), ParaFmt::default());
        body.anchor = Anchor::Middle;
        Cell {
            body,
            fill: None,
            edges: [None; 4],
            cols: 1,
            rows: 1,
            merged: false,
        }
    }
    /// An empty cell with the same look, for inserted rows and columns.
    pub fn like(&self) -> Cell {
        let mut c = self.clone();
        c.body.set_text("");
        (c.cols, c.rows, c.merged) = (1, 1, false);
        c
    }
}
impl Table {
    pub fn new(rows: usize, cols: usize, w: f32, h: f32, rtl: bool) -> Table {
        let (rows, cols) = (rows.clamp(1, MAX_ROWS), cols.clamp(1, MAX_COLS));
        Table {
            cols: vec![w / cols as f32; cols],
            rows: vec![
                Row {
                    h: h / rows as f32,
                    cells: vec![Cell::new(18.); cols]
                };
                rows
            ],
            header: true,
            band: true,
            rtl,
            look: own_look(),
        }
    }
    /// Makes spans consistent: each covered cell belongs to exactly one anchor inside the grid.
    pub fn repair(&mut self) {
        let n = self.cols.len();
        for r in &mut self.rows {
            while r.cells.len() < n {
                r.cells.push(Cell::new(18.))
            }
            r.cells.truncate(n);
        }
        let m = self.rows.len();
        let mut used = vec![vec![false; n]; m];
        for i in 0..m {
            for j in 0..n {
                if used[i][j] {
                    let c = &mut self.rows[i].cells[j];
                    (c.merged, c.cols, c.rows) = (true, 1, 1);
                    continue;
                }
                let c = &mut self.rows[i].cells[j];
                c.merged = false;
                let mut w = (c.cols.max(1) as usize).min(n - j);
                let h = (c.rows.max(1) as usize).min(m - i);
                while (j..j + w).any(|k| used[i][k]) {
                    w -= 1
                }
                (c.cols, c.rows) = (w as u16, h as u16);
                for row in &mut used[i..i + h] {
                    row[j..j + w].fill(true)
                }
            }
        }
    }
    pub fn height(&self) -> f32 {
        self.rows.iter().map(|r| r.h).sum()
    }
    /// Frame of a cell relative to the table's corner, spans included.
    pub fn cell_rect(&self, i: usize, j: usize) -> Rect {
        let c = &self.rows[i].cells[j];
        let sum = |a: usize, b: usize| self.cols[a..b.min(self.cols.len())].iter().sum::<f32>();
        let (x, w) = (sum(0, j), sum(j, j + c.cols as usize));
        let y: f32 = self.rows[..i].iter().map(|r| r.h).sum();
        let h: f32 = self.rows[i..(i + c.rows as usize).min(self.rows.len())]
            .iter()
            .map(|r| r.h)
            .sum();
        let x = if self.rtl {
            sum(0, self.cols.len()) - x - w
        } else {
            x
        };
        rect(x, y, w, h)
    }
    /// Cell at a point relative to the table's corner.
    pub fn hit(&self, p: Point) -> Option<(usize, usize)> {
        (0..self.rows.len()).find_map(|i| {
            (0..self.cols.len())
                .find(|&j| !self.rows[i].cells[j].merged && self.cell_rect(i, j).contains(p))
                .map(|j| (i, j))
        })
    }
    pub fn cell_fill(&self, i: usize, j: usize) -> Fill {
        let c = &self.rows[i].cells[j];
        if let Some(f) = &c.fill {
            return f.clone();
        }
        let l = &self.look;
        let first = self.header as usize;
        let c = if self.header && i == 0 {
            l.header
        } else if self.band && (i - first).is_multiple_of(2) {
            l.band.or(l.fill)
        } else {
            l.fill
        };
        c.map_or(Fill::None, Fill::Solid)
    }
}

// ---- slides ----
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Trans {
    #[default]
    None,
    Fade,
    Push,
    Wipe,
    Zoom,
    Cover,
}
pub const TRANS: [(Trans, &str, &str, &str); 6] = [
    (Trans::None, "none", "None", "بلا"),
    (Trans::Fade, "fade", "Fade", "تلاشي"),
    (Trans::Push, "push", "Push", "دفع"),
    (Trans::Wipe, "wipe", "Wipe", "مسح"),
    (Trans::Zoom, "zoom", "Zoom", "تقريب"),
    (Trans::Cover, "cover", "Cover", "تغطية"),
];
/// The parsed part behind a slide, layout or master.
#[derive(Debug)]
pub struct Source {
    pub part: Arc<str>,
    pub root: Node,
}
#[derive(Clone, Debug)]
pub struct Slide {
    /// Unique in the deck, kept by undo.
    pub id: u64,
    /// Index in [`Deck::layouts`].
    pub layout: usize,
    /// None uses the layout's background.
    pub bg: Option<Fill>,
    pub notes: String,
    pub trans: Trans,
    pub hide: bool,
    /// Hides the artwork of the layout and master.
    pub plain: bool,
    pub objs: Vec<Arc<Obj>>,
    pub src: Option<Arc<Source>>,
    /// The slide as parsed. An equal slide is saved byte for byte.
    pub orig: Option<Arc<Slide>>,
}
impl PartialEq for Slide {
    fn eq(&self, o: &Slide) -> bool {
        self.layout == o.layout
            && self.bg == o.bg
            && self.notes == o.notes
            && self.trans == o.trans
            && self.hide == o.hide
            && self.plain == o.plain
            && self.objs == o.objs
    }
}
impl Slide {
    pub fn next_id(&self) -> u32 {
        fn max(v: &[Arc<Obj>]) -> u32 {
            v.iter().fold(1, |m, o| {
                m.max(o.id).max(match &o.kind {
                    Kind::Group(c) => max(c),
                    _ => 0,
                })
            })
        }
        max(&self.objs).saturating_add(1)
    }
    pub fn find(&self, id: u32) -> Option<&Arc<Obj>> {
        self.objs.iter().find(|o| o.id == id)
    }
    pub fn title(&self) -> String {
        let pick = |o: &Arc<Obj>| {
            o.body()
                .map(|b| b.flow.text().replace(['\n', BREAK], " "))
                .filter(|s| !s.trim().is_empty())
        };
        self.objs
            .iter()
            .filter(|o| o.is_role(PhRole::Title))
            .find_map(pick)
            .or_else(|| self.objs.iter().find_map(pick))
            .unwrap_or_default()
            .trim()
            .chars()
            .take(120)
            .collect()
    }
    /// Keeps attached line ends on their shapes.
    pub fn reconnect(&mut self) {
        let mut moves = vec![];
        for (i, o) in self.objs.iter().enumerate() {
            let Kind::Wire(w) = &o.kind else { continue };
            if w.from.is_none() && w.to.is_none() {
                continue;
            }
            let (a, b) = o.ends();
            let at = |j: Option<Joint>, p: Point| match j {
                Some(j) => self.find(j.obj).map_or(p, |t| t.site(j.site)),
                None => p,
            };
            let (na, nb) = (at(w.from, a), at(w.to, b));
            let far = |a: Point, b: Point| (a.x - b.x).abs() + (a.y - b.y).abs() > 0.05;
            if far(a, na) || far(b, nb) {
                moves.push((i, na, nb))
            }
        }
        for (i, a, b) in moves {
            Arc::make_mut(&mut self.objs[i]).set_ends(a, b)
        }
        let gone = |j: Option<Joint>, s: &Slide| j.filter(|j| s.find(j.obj).is_some());
        for i in 0..self.objs.len() {
            if let Kind::Wire(w) = &self.objs[i].kind {
                let (f, t) = (gone(w.from, self), gone(w.to, self));
                if (f, t) != (w.from, w.to) {
                    if let Kind::Wire(w) = &mut Arc::make_mut(&mut self.objs[i]).kind {
                        (w.from, w.to) = (f, t)
                    }
                }
            }
        }
    }
}
#[derive(Clone, Debug)]
pub struct Master {
    pub pal: Palette,
    pub bg: Fill,
    pub deco: Deco,
    /// Drawn behind every slide. Does not include the theme decoration.
    pub objs: Vec<Arc<Obj>>,
    pub src: Option<Arc<Source>>,
    pub theme_part: Option<Arc<str>>,
    pub orig: Option<Arc<Master>>,
}
impl PartialEq for Master {
    fn eq(&self, o: &Master) -> bool {
        self.pal == o.pal && self.bg == o.bg && self.deco == o.deco && self.objs == o.objs
    }
}
#[derive(Clone, Debug)]
pub struct Layout {
    /// Built-in layout key, or empty for one from a file.
    pub key: &'static str,
    pub name: String,
    pub master: usize,
    pub bg: Option<Fill>,
    /// Draw the master's shapes.
    pub show_master: bool,
    /// Placeholders and fixed artwork.
    pub objs: Vec<Arc<Obj>>,
    pub src: Option<Arc<Source>>,
    pub orig: Option<Arc<Layout>>,
}
impl PartialEq for Layout {
    fn eq(&self, o: &Layout) -> bool {
        self.bg == o.bg && self.objs == o.objs && self.name == o.name && self.master == o.master
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footer {
    pub numbers: bool,
    pub text: String,
    pub first: bool,
}
#[derive(Clone, Debug)]
pub struct Deck {
    pub w: f32,
    pub h: f32,
    pub rtl: bool,
    pub masters: Vec<Arc<Master>>,
    pub layouts: Vec<Arc<Layout>>,
    pub slides: Vec<Arc<Slide>>,
    pub footer: Footer,
    /// The opened file. Parts this editor does not know stay in it.
    pub source: Option<Arc<Package>>,
    pub losses: Arc<Vec<(String, String)>>,
}
impl PartialEq for Deck {
    fn eq(&self, o: &Deck) -> bool {
        (self.w, self.h, self.rtl) == (o.w, o.h, o.rtl)
            && self.footer == o.footer
            && self.masters == o.masters
            && self.layouts == o.layouts
            && self.slides == o.slides
    }
}
impl Deck {
    pub fn layout(&self, s: &Slide) -> &Layout {
        &self.layouts[s.layout.min(self.layouts.len() - 1)]
    }
    pub fn master(&self, s: &Slide) -> &Master {
        &self.masters[self.layout(s).master.min(self.masters.len() - 1)]
    }
    pub fn pal(&self, s: &Slide) -> &Palette {
        &self.master(s).pal
    }
    pub fn background<'a>(&'a self, s: &'a Slide) -> &'a Fill {
        s.bg.as_ref()
            .or(self.layout(s).bg.as_ref())
            .unwrap_or(&self.master(s).bg)
    }
    pub fn new_slide_id(&self) -> u64 {
        self.slides.iter().map(|s| s.id).max().unwrap_or(0) + 1
    }
    pub fn words(&self) -> usize {
        let mut n = 0;
        for s in &self.slides {
            for o in &s.objs {
                o.each_body(&mut |_, _, b| {
                    n += b
                        .flow
                        .paras
                        .iter()
                        .map(|p| warraq_ui::edit::word_count(&p.text))
                        .sum::<usize>()
                })
            }
        }
        n
    }
    /// Shape of the theme decoration, if the master has one.
    pub fn deco_rect(&self, d: Deco) -> Option<Rect> {
        match d {
            Deco::None => None,
            Deco::Side if self.rtl => Some(rect(self.w - 16., 0., 16., self.h)),
            Deco::Side => Some(rect(0., 0., 16., self.h)),
            Deco::Top => Some(rect(0., 0., self.w, 12.)),
            Deco::Band => Some(rect(0., self.h - 14., self.w, 14.)),
        }
    }
}

// ---- making objects ----
pub fn text_box(r: Rect, text: &str, size: f32) -> Obj {
    let mut b = Body::new(text, style(size), ParaFmt::default());
    b.fit = Fit::Grow;
    Obj::new(
        "Text box",
        r,
        Kind::Shape(Shape {
            geom: "rect".into(),
            adj: None,
            path: None,
            fill: Fill::None,
            line: None,
            text_box: true,
            body: b,
        }),
    )
}
pub fn shape(geom: &str, r: Rect) -> Obj {
    let mut s = style(20.);
    s.color = Some(Color::WHITE);
    let mut b = Body::new(
        "",
        s,
        ParaFmt {
            align: Align::Center,
            ..Default::default()
        },
    );
    b.anchor = Anchor::Middle;
    Obj::new(
        "Shape",
        r,
        Kind::Shape(Shape {
            geom: geom.into(),
            adj: None,
            path: None,
            fill: Fill::Solid(slot(ACCENT)),
            line: None,
            text_box: false,
            body: b,
        }),
    )
}
pub fn wire(a: Point, b: Point, route: Route, start: Tip, end: Tip) -> Obj {
    let mut o = Obj::new(
        "Line",
        rect(0., 0., 0., 0.),
        Kind::Wire(Wire {
            line: Stroke {
                color: slot(INK),
                width: 3.,
                dash: Dash::Solid,
            },
            route,
            start,
            end,
            from: None,
            to: None,
        }),
    );
    o.set_ends(a, b);
    o
}
pub fn picture(r: Rect, media: Arc<Media>) -> Obj {
    Obj::new(
        "Picture",
        r,
        Kind::Picture(Picture {
            media: Some(media),
            crop: [0.; 4],
            mask: Mask::Rect,
            line: None,
        }),
    )
}
/// Crop that fills a frame without distortion.
pub fn cover_crop(iw: f32, ih: f32, fw: f32, fh: f32) -> [f32; 4] {
    let (ir, fr) = (iw / ih.max(1e-3), fw / fh.max(1e-3));
    if (ir - fr).abs() < 0.01 || !ir.is_finite() || !fr.is_finite() {
        [0.; 4]
    } else if ir > fr {
        let k = (1. - fr / ir) / 2.;
        [k, 0., k, 0.]
    } else {
        let k = (1. - ir / fr) / 2.;
        [0., k, 0., k]
    }
}
