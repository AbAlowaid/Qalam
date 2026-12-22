//! Cell styles, stored once per workbook and named by number.
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum HAlign {
    #[default]
    Auto,
    Left,
    Center,
    Right,
    Justify,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum VAlign {
    #[default]
    Bottom,
    Middle,
    Top,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Line {
    #[default]
    Thin,
    Medium,
    Thick,
    Hair,
    Dotted,
    Dashed,
    DashDot,
    DashDotDot,
    MediumDashed,
    MediumDashDot,
    MediumDashDotDot,
    SlantDashDot,
    Double,
}
impl Line {
    pub const ALL: [(Line, &'static str); 13] = [
        (Line::Thin, "thin"),
        (Line::Medium, "medium"),
        (Line::Thick, "thick"),
        (Line::Hair, "hair"),
        (Line::Dotted, "dotted"),
        (Line::Dashed, "dashed"),
        (Line::DashDot, "dashDot"),
        (Line::DashDotDot, "dashDotDot"),
        (Line::MediumDashed, "mediumDashed"),
        (Line::MediumDashDot, "mediumDashDot"),
        (Line::MediumDashDotDot, "mediumDashDotDot"),
        (Line::SlantDashDot, "slantDashDot"),
        (Line::Double, "double"),
    ];
    pub fn name(self) -> &'static str {
        Line::ALL
            .iter()
            .find(|x| x.0 == self)
            .map_or("thin", |x| x.1)
    }
    pub fn parse(s: &str) -> Option<Line> {
        Line::ALL.iter().find(|x| x.1 == s).map(|x| x.0)
    }
    pub fn width(self) -> f32 {
        match self {
            Line::Thick => 3.,
            Line::Medium
            | Line::MediumDashed
            | Line::MediumDashDot
            | Line::MediumDashDotDot
            | Line::SlantDashDot => 2.,
            Line::Hair => 0.5,
            _ => 1.,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Border {
    pub line: Line,
    /// None follows the text colour of the page.
    pub color: Option<u32>,
}

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;
pub const TOP: usize = 2;
pub const BOTTOM: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub font: Option<Arc<str>>,
    /// Size in half points. Zero is the workbook's own size.
    pub size: u16,
    pub bold: bool,
    pub italic: bool,
    /// 1 for a single line, 2 for a double one.
    pub underline: u8,
    pub strike: bool,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    pub borders: [Option<Border>; 4],
    pub format: Option<Arc<str>>,
    pub halign: HAlign,
    pub valign: VAlign,
    pub wrap: bool,
    pub shrink: bool,
    pub indent: u8,
    /// Degrees counterclockwise, or 255 for stacked letters.
    pub rotation: i16,
    /// Some(true) reads right to left.
    pub rtl: Option<bool>,
}
impl Style {
    pub fn code(&self) -> &str {
        self.format.as_deref().unwrap_or("General")
    }
    pub fn set_format(&mut self, code: &str) {
        self.format = (!code.is_empty() && code != "General" && code.chars().count() <= 255)
            .then(|| code.into());
    }
    pub fn has_borders(&self) -> bool {
        self.borders.iter().any(Option::is_some)
    }
}

/// A style that replaces only some properties, as conditional formats do.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Overlay {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<u8>,
    pub strike: Option<bool>,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    pub borders: [Option<Border>; 4],
    pub format: Option<Arc<str>>,
}
impl Overlay {
    /// Fills the gaps of this overlay from a rule with lower priority.
    pub fn under(&mut self, o: &Overlay) {
        self.bold = self.bold.or(o.bold);
        self.italic = self.italic.or(o.italic);
        self.underline = self.underline.or(o.underline);
        self.strike = self.strike.or(o.strike);
        self.color = self.color.or(o.color);
        self.fill = self.fill.or(o.fill);
        for (a, b) in self.borders.iter_mut().zip(o.borders) {
            *a = a.or(b);
        }
        if self.format.is_none() {
            self.format.clone_from(&o.format);
        }
    }
    pub fn apply(&self, s: &mut Style) {
        s.bold = self.bold.unwrap_or(s.bold);
        s.italic = self.italic.unwrap_or(s.italic);
        s.underline = self.underline.unwrap_or(s.underline);
        s.strike = self.strike.unwrap_or(s.strike);
        s.color = self.color.or(s.color);
        s.fill = self.fill.or(s.fill);
        for (a, b) in s.borders.iter_mut().zip(self.borders) {
            *a = b.or(*a);
        }
        if self.format.is_some() {
            s.format.clone_from(&self.format);
        }
    }
}

/// Number of the default style when it must win over a row or column style.
pub const PLAIN: u32 = 1;

struct Table {
    list: Vec<Arc<Style>>,
    ids: HashMap<Arc<Style>, u32>,
}
/// Every distinct style of a workbook. It only grows, so all undo steps share it.
#[derive(Clone)]
pub struct Styles(Arc<RwLock<Table>>);
impl Default for Styles {
    fn default() -> Self {
        let d = Arc::new(Style::default());
        Styles(Arc::new(RwLock::new(Table {
            list: vec![d.clone(), d.clone()],
            ids: HashMap::from([(d, 0)]),
        })))
    }
}
impl Styles {
    pub fn get(&self, id: u32) -> Arc<Style> {
        let t = self.0.read().unwrap_or_else(|e| e.into_inner());
        t.list.get(id as usize).unwrap_or(&t.list[0]).clone()
    }
    pub fn intern(&self, s: Style) -> u32 {
        if let Some(&id) = self.0.read().unwrap_or_else(|e| e.into_inner()).ids.get(&s) {
            return id;
        }
        let mut t = self.0.write().unwrap_or_else(|e| e.into_inner());
        let id = t.list.len() as u32;
        let s = Arc::new(s);
        t.list.push(s.clone());
        t.ids.insert(s, id);
        id
    }
    pub fn all(&self) -> Vec<Arc<Style>> {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .list
            .clone()
    }
}
