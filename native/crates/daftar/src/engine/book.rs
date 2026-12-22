//! The workbook: sheets, names, tables and properties. Copies are cheap because everything large is shared.
use super::sheet::*;
use super::style::*;
use super::value::*;
use std::collections::BTreeMap;
use std::sync::Arc;
use warraq_chart::numfmt;

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub name: Arc<str>,
    /// The sheet it belongs to, or None for the whole workbook.
    pub scope: Option<u32>,
    pub text: Arc<str>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: Arc<str>,
    pub sheet: u32,
    pub range: Range,
    pub headers: bool,
    pub totals: bool,
    /// A built-in style such as TableStyleMedium2.
    pub style: Arc<str>,
    pub stripes: bool,
    pub col_stripes: bool,
    pub first: bool,
    pub last: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub description: String,
    pub modified_by: String,
    pub created: String,
    pub modified: String,
    pub application: String,
    pub company: String,
}
pub type Names = BTreeMap<(Option<u32>, String), Name>;

#[derive(Clone)]
pub struct Book {
    pub sheets: Vec<Arc<Sheet>>,
    pub active: usize,
    pub styles: Styles,
    pub names: Arc<Names>,
    pub tables: Arc<Vec<Table>>,
    pub props: Arc<Props>,
    pub day_first: bool,
    /// The font and half-point size of unstyled cells.
    pub font: Option<Arc<str>>,
    pub size: u16,
    /// Theme colours in the order files number them.
    pub theme: Arc<[u32; 12]>,
    pub next: u32,
    /// The theme part of the opened file, written back unchanged.
    pub theme_part: Option<Arc<[u8]>>,
    /// What the opened file held that this editor leaves out, in English and Arabic.
    pub lost: Arc<Vec<[&'static str; 2]>>,
}
pub const THEME: [u32; 12] = [
    0xFFFFFF, 0, 0xE7E6E6, 0x44546A, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47,
    0x0563C1, 0x954F72,
];

impl Default for Book {
    fn default() -> Self {
        Book::new("Sheet1")
    }
}
impl Book {
    pub fn empty() -> Book {
        Book {
            sheets: vec![],
            active: 0,
            styles: Styles::default(),
            names: Default::default(),
            tables: Default::default(),
            props: Default::default(),
            day_first: false,
            font: None,
            size: 22,
            theme: Arc::new(THEME),
            next: 1,
            theme_part: None,
            lost: Default::default(),
        }
    }
    pub fn new(first: &str) -> Book {
        let mut b = Book::empty();
        b.push_sheet(first);
        b
    }
    pub fn push_sheet(&mut self, name: &str) -> usize {
        let s = Sheet::new(self.new_id(), name);
        self.sheets.push(Arc::new(s));
        self.sheets.len() - 1
    }
    pub fn new_id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    pub fn sheet(&self) -> &Sheet {
        &self.sheets[self.active.min(self.sheets.len() - 1)]
    }
    pub fn sheet_mut(&mut self, i: usize) -> &mut Sheet {
        Arc::make_mut(&mut self.sheets[i])
    }
    pub fn active_mut(&mut self) -> &mut Sheet {
        let i = self.active.min(self.sheets.len() - 1);
        self.sheet_mut(i)
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.sheets.iter().position(|s| eq_text(&s.name, name))
    }
    pub fn by_id(&self, id: u32) -> Option<usize> {
        self.sheets.iter().position(|s| s.id == id)
    }
    pub fn free_name(&self, base: &str) -> String {
        (self.sheets.len() + 1..)
            .map(|i| format!("{base}{i}"))
            .find(|n| self.find(n).is_none())
            .unwrap_or_default()
    }
    /// A defined name seen from a sheet: its own names first, then the workbook's.
    pub fn name(&self, name: &str, sheet: u32) -> Option<&Name> {
        if self.names.is_empty() {
            return None;
        }
        let u = name.to_uppercase();
        self.names
            .get(&(Some(sheet), u.clone()))
            .or_else(|| self.names.get(&(None, u)))
    }
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| eq_text(&t.name, name))
    }
    pub fn table_at(&self, sheet: u32, r: u32, c: u32) -> Option<&Table> {
        self.tables
            .iter()
            .find(|t| t.sheet == sheet && t.range.has(r, c))
    }
    pub fn style_at(&self, s: &Sheet, r: u32, c: u32) -> Arc<Style> {
        self.styles.get(s.style(r, c))
    }
    /// The text a cell shows, with its number format.
    pub fn shown(&self, s: &Sheet, r: u32, c: u32, o: &numfmt::Options) -> numfmt::Shown {
        let v = s.value(r, c);
        if v.is_empty() {
            return plain(String::new());
        }
        show(&v, self.style_at(s, r, c).code(), o)
    }
    pub fn text(&self, s: &Sheet, r: u32, c: u32) -> String {
        self.shown(s, r, c, &numfmt::Options::default()).text
    }
}
fn plain(text: String) -> numfmt::Shown {
    numfmt::Shown {
        text,
        color: None,
        error: false,
        fill: None,
    }
}
pub fn show(v: &Value, code: &str, o: &numfmt::Options) -> numfmt::Shown {
    match v {
        Value::Empty => plain(String::new()),
        Value::Num(n) => numfmt::number_text(*n, code, o),
        Value::Text(t) if code == "General" || code == "@" => plain(t.to_string()),
        Value::Text(t) => numfmt::string_text(t, code),
        v => plain(v.text().to_string()),
    }
}
