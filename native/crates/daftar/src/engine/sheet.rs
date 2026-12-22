//! One sheet. Cells live in columns of 256-row chunks that undo steps share until they change.
use super::style::Overlay;
use super::value::*;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

const N: usize = 256;

pub struct Formula {
    /// The text without the equals sign.
    pub text: Box<str>,
    parsed: OnceLock<super::parse::Parsed>,
}
impl Formula {
    pub fn new(text: &str) -> Arc<Formula> {
        Arc::new(Formula {
            text: text.into(),
            parsed: OnceLock::new(),
        })
    }
    pub fn with(text: String, parsed: super::parse::Parsed) -> Arc<Formula> {
        let f = Formula {
            text: text.into(),
            parsed: OnceLock::new(),
        };
        let _ = f.parsed.set(parsed);
        Arc::new(f)
    }
    pub fn parsed(&self) -> &super::parse::Parsed {
        self.parsed
            .get_or_init(|| super::parse::Parsed::new(&self.text))
    }
}
impl std::fmt::Debug for Formula {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "={}", self.text)
    }
}

#[derive(Clone)]
enum Vals {
    /// Not-a-number marks an empty cell.
    Nums(Box<[f64; N]>),
    Any(Box<[Value]>),
}
type Formulas = Box<[Option<Arc<Formula>>]>;
#[derive(Clone)]
pub struct Chunk {
    vals: Vals,
    styles: Option<Box<[u32; N]>>,
    formulas: Option<Formulas>,
}
impl Chunk {
    fn new() -> Chunk {
        Chunk {
            vals: Vals::Nums(Box::new([f64::NAN; N])),
            styles: None,
            formulas: None,
        }
    }
    fn value(&self, i: usize) -> Value {
        match &self.vals {
            Vals::Nums(n) if n[i].is_nan() => Value::Empty,
            Vals::Nums(n) => Value::Num(n[i]),
            Vals::Any(v) => v[i].clone(),
        }
    }
    fn is_empty(&self, i: usize) -> bool {
        match &self.vals {
            Vals::Nums(n) => n[i].is_nan(),
            Vals::Any(v) => v[i].is_empty(),
        }
    }
    fn set(&mut self, i: usize, v: Value) {
        let v = match v {
            Value::Num(n) if !n.is_finite() => Value::Err(Error::Num),
            v => v,
        };
        match (&mut self.vals, v) {
            (Vals::Nums(n), Value::Num(x)) => n[i] = x,
            (Vals::Nums(n), Value::Empty) => n[i] = f64::NAN,
            (Vals::Any(a), v) => a[i] = v,
            (Vals::Nums(n), v) => {
                let mut a: Vec<Value> = n
                    .iter()
                    .map(|x| {
                        if x.is_nan() {
                            Value::Empty
                        } else {
                            Value::Num(*x)
                        }
                    })
                    .collect();
                a[i] = v;
                self.vals = Vals::Any(a.into());
            }
        }
    }
    fn style(&self, i: usize) -> u32 {
        self.styles.as_ref().map_or(0, |s| s[i])
    }
    fn formula(&self, i: usize) -> Option<&Arc<Formula>> {
        self.formulas.as_ref()?[i].as_ref()
    }
    fn holds(&self, i: usize) -> bool {
        !self.is_empty(i) || self.style(i) != 0 || self.formula(i).is_some()
    }
}
#[derive(Clone, Default)]
pub struct Column {
    chunks: Vec<Option<Arc<Chunk>>>,
}

/// The last used cell, remembered until a change may have shrunk it.
struct Extent(AtomicU64);
impl Clone for Extent {
    fn clone(&self) -> Self {
        Extent(AtomicU64::new(self.0.load(Relaxed)))
    }
}
const UNKNOWN: u64 = u64::MAX;

/// Sizes of rows or columns: a default and exceptions, with fast position lookups.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes {
    pub default: f32,
    pub count: u32,
    keys: Vec<u32>,
    vals: Vec<Size>,
    pre: Vec<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub size: f32,
    /// Hidden by the person.
    pub hidden: bool,
    /// Hidden by a filter.
    pub filtered: bool,
    /// Set by the person rather than by fitting the content.
    pub fixed: bool,
}
impl Sizes {
    pub fn new(default: f32, count: u32) -> Sizes {
        Sizes {
            default,
            count,
            keys: vec![],
            vals: vec![],
            pre: vec![0.],
        }
    }
    pub fn full(&self, i: u32) -> Size {
        match self.keys.binary_search(&i) {
            Ok(k) => self.vals[k],
            Err(_) => Size {
                size: self.default,
                hidden: false,
                filtered: false,
                fixed: false,
            },
        }
    }
    pub fn get(&self, i: u32) -> f32 {
        let s = self.full(i);
        if s.hidden || s.filtered {
            0.
        } else {
            s.size
        }
    }
    pub fn hidden(&self, i: u32) -> bool {
        let s = self.full(i);
        s.hidden || s.filtered
    }
    pub fn entries(&self) -> impl Iterator<Item = (u32, Size)> + '_ {
        self.keys.iter().copied().zip(self.vals.iter().copied())
    }
    pub fn from_entries(
        default: f32,
        count: u32,
        it: impl IntoIterator<Item = (u32, Size)>,
    ) -> Sizes {
        let mut s = Sizes::new(default, count);
        let m: BTreeMap<u32, Size> = it.into_iter().filter(|x| x.0 < count).collect();
        for (k, v) in m {
            if v.size != default || v.hidden || v.filtered || v.fixed {
                s.keys.push(k);
                s.vals.push(v);
            }
        }
        s.index();
        s
    }
    fn index(&mut self) {
        self.pre.clear();
        self.pre.push(0.);
        let mut sum = 0.;
        for v in &self.vals {
            sum += if v.hidden || v.filtered {
                0.
            } else {
                v.size as f64
            } - self.default as f64;
            self.pre.push(sum);
        }
    }
    pub fn set_default(&mut self, d: f32) {
        self.default = d;
        self.index();
    }
    pub fn edit(&mut self, items: impl IntoIterator<Item = u32>, f: impl Fn(u32, &mut Size)) {
        let mut m: BTreeMap<u32, Size> = self.entries().collect();
        for i in items {
            let mut v = self.full(i);
            f(i, &mut v);
            m.insert(i, v);
        }
        *self = Sizes::from_entries(self.default, self.count, m);
    }
    /// Distance from the first item to the start of item `i`.
    pub fn offset(&self, i: u32) -> f64 {
        let below = self.keys.partition_point(|k| *k < i);
        i as f64 * self.default as f64 + self.pre[below]
    }
    pub fn total(&self) -> f64 {
        self.offset(self.count)
    }
    /// The visible item that covers position `y`.
    pub fn at(&self, y: f64) -> u32 {
        let (mut lo, mut hi) = (0, self.count - 1);
        if y > 0. {
            while lo < hi {
                let m = lo + (hi - lo).div_ceil(2);
                if self.offset(m) <= y {
                    lo = m
                } else {
                    hi = m - 1
                }
            }
        }
        while lo + 1 < self.count && self.hidden(lo) {
            lo += 1;
        }
        lo
    }
    pub fn next_visible(&self, i: u32) -> Option<u32> {
        (i + 1..self.count).find(|&i| !self.hidden(i))
    }
    pub fn prev_visible(&self, i: u32) -> Option<u32> {
        (0..i).rev().find(|&i| !self.hidden(i))
    }
    pub fn shifted(&self, map: impl Fn(u32) -> Option<u32>) -> Sizes {
        Sizes::from_entries(
            self.default,
            self.count,
            self.entries().filter_map(|(k, v)| map(k).map(|k| (k, v))),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// A web address, or "#Sheet!A1" inside the workbook.
    pub url: Arc<str>,
    pub tip: Arc<str>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Note {
    pub text: Arc<str>,
    pub author: Arc<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FilterBy {
    /// Shown texts that are hidden.
    Hide(HashSet<Arc<str>>),
    Cond {
        op: FilterOp,
        a: String,
        b: String,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterOp {
    Equal,
    NotEqual,
    Contains,
    NotContains,
    Begins,
    Ends,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    Between,
    Blank,
    NotBlank,
    Top,
    Bottom,
    Above,
    Below,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub range: Range,
    pub cols: BTreeMap<u32, FilterBy>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Between,
    NotBetween,
    Equal,
    NotEqual,
    Greater,
    Less,
    GreaterEqual,
    LessEqual,
}
impl Cmp {
    pub const ALL: [(Cmp, &'static str); 8] = [
        (Cmp::Between, "between"),
        (Cmp::NotBetween, "notBetween"),
        (Cmp::Equal, "equal"),
        (Cmp::NotEqual, "notEqual"),
        (Cmp::Greater, "greaterThan"),
        (Cmp::Less, "lessThan"),
        (Cmp::GreaterEqual, "greaterThanOrEqual"),
        (Cmp::LessEqual, "lessThanOrEqual"),
    ];
    pub fn name(self) -> &'static str {
        Cmp::ALL
            .iter()
            .find(|x| x.0 == self)
            .map_or("between", |x| x.1)
    }
    pub fn parse(s: &str) -> Cmp {
        Cmp::ALL
            .iter()
            .find(|x| x.1 == s)
            .map_or(Cmp::Between, |x| x.0)
    }
    pub fn needs_two(self) -> bool {
        matches!(self, Cmp::Between | Cmp::NotBetween)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CheckKind {
    #[default]
    Any,
    List,
    Whole,
    Decimal,
    Date,
    Time,
    Length,
    Custom,
}
impl CheckKind {
    pub const ALL: [(CheckKind, &'static str); 8] = [
        (CheckKind::Any, "none"),
        (CheckKind::List, "list"),
        (CheckKind::Whole, "whole"),
        (CheckKind::Decimal, "decimal"),
        (CheckKind::Date, "date"),
        (CheckKind::Time, "time"),
        (CheckKind::Length, "textLength"),
        (CheckKind::Custom, "custom"),
    ];
}
/// A data validation rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub ranges: Vec<Range>,
    pub kind: CheckKind,
    pub op: Cmp,
    pub a: String,
    pub b: String,
    pub blank: bool,
    pub dropdown: bool,
    /// Refuses the entry instead of only warning.
    pub stop: bool,
    pub error_title: String,
    pub error: String,
    pub prompt_title: String,
    pub prompt: String,
}
impl Default for Check {
    fn default() -> Self {
        Check {
            ranges: vec![],
            kind: CheckKind::Any,
            op: Cmp::Between,
            a: String::new(),
            b: String::new(),
            blank: true,
            dropdown: true,
            stop: true,
            error_title: String::new(),
            error: String::new(),
            prompt_title: String::new(),
            prompt: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub kind: PointKind,
    pub val: String,
    pub gte: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    Min,
    Max,
    Num,
    Percent,
    Percentile,
    Formula,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextOp {
    Contains,
    NotContains,
    Begins,
    Ends,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Today,
    Yesterday,
    Tomorrow,
    Last7Days,
    LastWeek,
    ThisWeek,
    NextWeek,
    LastMonth,
    ThisMonth,
    NextMonth,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Cell {
        op: Cmp,
        a: String,
        b: String,
    },
    Expr(String),
    Text {
        op: TextOp,
        text: String,
    },
    Blank(bool),
    Error(bool),
    Repeat {
        unique: bool,
    },
    Top {
        rank: u32,
        percent: bool,
        bottom: bool,
    },
    Average {
        below: bool,
    },
    When(Period),
    Scale {
        points: Vec<Point>,
        colors: Vec<u32>,
    },
    Bar {
        low: Point,
        high: Point,
        color: u32,
        show: bool,
    },
    Icons {
        set: String,
        points: Vec<Point>,
        reverse: bool,
        show: bool,
    },
}
/// A conditional format.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub ranges: Vec<Range>,
    pub test: Test,
    pub look: Overlay,
    pub priority: i32,
    pub stop: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SparkKind {
    #[default]
    Line,
    Column,
    WinLoss,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Spark {
    pub at: Cell,
    pub sheet: Option<u32>,
    pub src: Range,
    pub kind: SparkKind,
    pub color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectKind {
    Chart(Arc<warraq_chart::Chart>),
    Image {
        data: Arc<[u8]>,
        ext: Arc<str>,
        alt: Arc<str>,
    },
}
/// A chart or picture that floats above the cells.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: u32,
    pub at: Cell,
    pub dx: f32,
    pub dy: f32,
    pub w: f32,
    pub h: f32,
    pub kind: ObjectKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    A4,
    A3,
    A5,
    Letter,
    Legal,
    Tabloid,
}
impl Paper {
    /// Name, size in points and the number other programs use.
    pub const ALL: [(Paper, &'static str, f32, f32, u32); 6] = [
        (Paper::A4, "A4", 595.28, 841.89, 9),
        (Paper::A3, "A3", 841.89, 1190.55, 8),
        (Paper::A5, "A5", 419.53, 595.28, 11),
        (Paper::Letter, "Letter", 612., 792., 1),
        (Paper::Legal, "Legal", 612., 1008., 5),
        (Paper::Tabloid, "Tabloid", 792., 1224., 3),
    ];
    pub fn info(self) -> (Paper, &'static str, f32, f32, u32) {
        Paper::ALL
            .into_iter()
            .find(|p| p.0 == self)
            .unwrap_or(Paper::ALL[0])
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Scale(u16),
    /// Pages across and down. Zero is as many as needed.
    Pages(u16, u16),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub area: Option<Range>,
    pub paper: Paper,
    pub landscape: bool,
    pub fit: Fit,
    pub grid: bool,
    pub headings: bool,
    /// Left, top, right and bottom, in inches.
    pub margins: [f32; 4],
    pub title_rows: Option<(u32, u32)>,
    pub title_cols: Option<(u32, u32)>,
    pub center: bool,
    pub header: String,
    pub footer: String,
}
impl Default for Page {
    fn default() -> Self {
        Page {
            area: None,
            paper: Paper::A4,
            landscape: false,
            fit: Fit::Pages(1, 0),
            grid: false,
            headings: false,
            margins: [0.7, 0.75, 0.7, 0.75],
            title_rows: None,
            title_cols: None,
            center: false,
            header: String::new(),
            footer: String::new(),
        }
    }
}

/// Cells filled by array formulas.
#[derive(Clone, Default)]
pub struct Spills {
    /// Formula cell to the size of its result and whether something is in the way.
    pub anchors: BTreeMap<Cell, (u32, u32, bool)>,
}

#[derive(Clone)]
pub struct Sheet {
    pub id: u32,
    pub name: Arc<str>,
    cols: Vec<Option<Arc<Column>>>,
    extent: Extent,
    pub widths: Arc<Sizes>,
    pub heights: Arc<Sizes>,
    pub col_styles: Arc<BTreeMap<u32, u32>>,
    pub row_styles: Arc<BTreeMap<u32, u32>>,
    pub merges: Arc<Vec<Range>>,
    pub freeze: Cell,
    pub rtl: bool,
    pub grid: bool,
    pub headings: bool,
    pub tab: Option<u32>,
    pub zoom: f32,
    pub hidden: bool,
    pub filter: Option<Arc<Filter>>,
    pub rules: Arc<Vec<Rule>>,
    pub checks: Arc<Vec<Check>>,
    pub objects: Arc<Vec<Object>>,
    pub pivot: Option<Arc<super::pivot::Pivot>>,
    pub sparks: Arc<Vec<Spark>>,
    pub links: Arc<BTreeMap<Cell, Link>>,
    pub notes: Arc<BTreeMap<Cell, Note>>,
    pub row_groups: Arc<BTreeMap<u32, u8>>,
    pub col_groups: Arc<BTreeMap<u32, u8>>,
    pub page: Arc<Page>,
    pub spills: Arc<Spills>,
}

impl Sheet {
    pub fn new(id: u32, name: &str) -> Sheet {
        Sheet {
            id,
            name: name.into(),
            cols: vec![],
            extent: Extent(AtomicU64::new(0)),
            widths: Arc::new(Sizes::new(104., MAX_COLS)),
            heights: Arc::new(Sizes::new(26., MAX_ROWS)),
            col_styles: Default::default(),
            row_styles: Default::default(),
            merges: Default::default(),
            freeze: cell(0, 0),
            rtl: false,
            grid: true,
            headings: true,
            tab: None,
            zoom: 1.,
            hidden: false,
            filter: None,
            rules: Default::default(),
            checks: Default::default(),
            objects: Default::default(),
            pivot: None,
            sparks: Default::default(),
            links: Default::default(),
            notes: Default::default(),
            row_groups: Default::default(),
            col_groups: Default::default(),
            page: Default::default(),
            spills: Default::default(),
        }
    }
    fn chunk(&self, r: u32, c: u32) -> Option<&Chunk> {
        self.cols
            .get(c as usize)?
            .as_ref()?
            .chunks
            .get(r as usize / N)?
            .as_deref()
    }
    fn chunk_mut(&mut self, r: u32, c: u32) -> &mut Chunk {
        let c = c as usize;
        if self.cols.len() <= c {
            self.cols.resize(c + 1, None);
        }
        let col = Arc::make_mut(self.cols[c].get_or_insert_with(Default::default));
        let k = r as usize / N;
        if col.chunks.len() <= k {
            col.chunks.resize(k + 1, None);
        }
        Arc::make_mut(col.chunks[k].get_or_insert_with(|| Arc::new(Chunk::new())))
    }
    pub fn value(&self, r: u32, c: u32) -> Value {
        self.chunk(r, c)
            .map_or(Value::Empty, |k| k.value(r as usize % N))
    }
    pub fn formula(&self, r: u32, c: u32) -> Option<&Arc<Formula>> {
        self.chunk(r, c)?.formula(r as usize % N)
    }
    /// The style of the cell itself, or zero when it follows its row or column.
    pub fn own_style(&self, r: u32, c: u32) -> u32 {
        self.chunk(r, c).map_or(0, |k| k.style(r as usize % N))
    }
    pub fn style(&self, r: u32, c: u32) -> u32 {
        match self.own_style(r, c) {
            0 => self.line_style(r, c),
            s => s,
        }
    }
    pub fn line_style(&self, r: u32, c: u32) -> u32 {
        self.row_styles
            .get(&r)
            .or_else(|| self.col_styles.get(&c))
            .copied()
            .unwrap_or(0)
    }
    /// True when nothing was typed or calculated here.
    pub fn is_empty_at(&self, r: u32, c: u32) -> bool {
        self.chunk(r, c)
            .is_none_or(|k| k.is_empty(r as usize % N) && k.formula(r as usize % N).is_none())
    }
    fn grew(&mut self, r: u32, c: u32) {
        let x = self.extent.0.load(Relaxed);
        if x != UNKNOWN {
            let (er, ec) = ((x >> 32) as u32, x as u32);
            self.extent.0.store(
                ((er.max(r + 1) as u64) << 32) | ec.max(c + 1) as u64,
                Relaxed,
            );
        }
    }
    fn shrank(&mut self, r: u32, c: u32) {
        let x = self.extent.0.load(Relaxed);
        if (x >> 32) as u32 == r + 1 || x as u32 == c + 1 {
            self.extent.0.store(UNKNOWN, Relaxed);
        }
    }
    pub fn set_value(&mut self, r: u32, c: u32, v: Value) {
        if v.is_empty() {
            if self.chunk(r, c).is_none_or(|k| k.is_empty(r as usize % N)) {
                return;
            }
            self.chunk_mut(r, c).set(r as usize % N, v);
            self.shrank(r, c);
        } else {
            self.chunk_mut(r, c).set(r as usize % N, v);
            self.grew(r, c);
        }
    }
    pub fn set_formula(&mut self, r: u32, c: u32, f: Option<Arc<Formula>>) {
        if f.is_none() && self.formula(r, c).is_none() {
            return;
        }
        let some = f.is_some();
        let k = self.chunk_mut(r, c);
        k.formulas.get_or_insert_with(|| vec![None; N].into())[r as usize % N] = f;
        if some {
            self.grew(r, c)
        } else {
            self.shrank(r, c)
        }
    }
    /// Zero makes the cell follow its row or column.
    pub fn set_own_style(&mut self, r: u32, c: u32, s: u32) {
        if self.own_style(r, c) == s {
            return;
        }
        let k = self.chunk_mut(r, c);
        k.styles.get_or_insert_with(|| Box::new([0; N]))[r as usize % N] = s;
        if s != 0 {
            self.grew(r, c)
        } else {
            self.shrank(r, c)
        }
    }
    pub fn set_style(&mut self, r: u32, c: u32, s: u32) {
        let line = self.line_style(r, c);
        let own = if s == line {
            0
        } else if s == 0 {
            super::style::PLAIN
        } else {
            s
        };
        self.set_own_style(r, c, own);
    }
    pub fn clear_cell(&mut self, r: u32, c: u32) {
        self.set_formula(r, c, None);
        self.set_value(r, c, Value::Empty);
        self.set_own_style(r, c, 0);
    }
    /// Rows and columns up to the last used cell.
    pub fn extent(&self) -> (u32, u32) {
        let x = self.extent.0.load(Relaxed);
        if x != UNKNOWN {
            return ((x >> 32) as u32, x as u32);
        }
        let (mut rows, mut cols) = (0u32, 0u32);
        for (c, col) in self.cols.iter().enumerate() {
            let Some(col) = col else { continue };
            for (k, ch) in col.chunks.iter().enumerate().rev() {
                let Some(ch) = ch else { continue };
                if let Some(i) = (0..N).rev().find(|&i| ch.holds(i)) {
                    rows = rows.max((k * N + i + 1) as u32);
                    cols = cols.max(c as u32 + 1);
                    break;
                }
            }
        }
        self.extent
            .0
            .store(((rows as u64) << 32) | cols as u64, Relaxed);
        (rows, cols)
    }
    pub fn used(&self) -> Option<Range> {
        let (r, c) = self.extent();
        (r > 0 && c > 0).then(|| range(0, 0, r - 1, c - 1))
    }
    /// The part of a range that can hold anything.
    pub fn clamp(&self, g: Range) -> Option<Range> {
        self.used()?.intersect(&g)
    }
    /// Visits every cell with a value, column by column.
    pub fn each_value(&self, g: Range, mut f: impl FnMut(u32, u32, &Value) -> bool) {
        for c in g.c1..=g.c2 {
            if c as usize >= self.cols.len() {
                break;
            }
            let Some(col) = &self.cols[c as usize] else {
                continue;
            };
            for k in g.r1 as usize / N..=(g.r2 as usize / N).min(col.chunks.len().saturating_sub(1))
            {
                let Some(Some(ch)) = col.chunks.get(k) else {
                    continue;
                };
                let base = (k * N) as u32;
                let lo = g.r1.saturating_sub(base) as usize;
                let hi = ((g.r2 - base) as usize).min(N - 1);
                match &ch.vals {
                    Vals::Nums(n) => {
                        for (i, x) in n.iter().enumerate().take(hi + 1).skip(lo) {
                            if !x.is_nan() && !f(base + i as u32, c, &Value::Num(*x)) {
                                return;
                            }
                        }
                    }
                    Vals::Any(v) => {
                        for (i, x) in v.iter().enumerate().take(hi + 1).skip(lo) {
                            if !x.is_empty() && !f(base + i as u32, c, x) {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }
    /// Every cell in a range that has a value, a formula or a style of its own, column by column.
    pub fn each_cell(&self, g: Range, mut f: impl FnMut(u32, u32)) {
        for c in g.c1..=g.c2.min((self.cols.len() as u32).saturating_sub(1)) {
            let Some(Some(col)) = self.cols.get(c as usize) else {
                continue;
            };
            for k in g.r1 as usize / N..=(g.r2 as usize / N).min(col.chunks.len().saturating_sub(1))
            {
                let Some(Some(ch)) = col.chunks.get(k) else {
                    continue;
                };
                let base = (k * N) as u32;
                for i in g.r1.saturating_sub(base) as usize..=((g.r2 - base) as usize).min(N - 1) {
                    if ch.holds(i) {
                        f(base + i as u32, c);
                    }
                }
            }
        }
    }
    pub fn cells_in(&self, g: Range) -> Vec<(u32, u32)> {
        let mut v = vec![];
        self.each_cell(g, |r, c| v.push((r, c)));
        v
    }
    /// Visits every formula of the sheet.
    pub fn each_formula(&self, mut f: impl FnMut(u32, u32, &Arc<Formula>)) {
        for (c, col) in self.cols.iter().enumerate() {
            let Some(col) = col else { continue };
            for (k, ch) in col.chunks.iter().enumerate() {
                let Some(fs) = ch.as_ref().and_then(|c| c.formulas.as_ref()) else {
                    continue;
                };
                for (i, x) in fs.iter().enumerate() {
                    if let Some(x) = x {
                        f((k * N + i) as u32, c as u32, x);
                    }
                }
            }
        }
    }
    /// Cells whose value or formula differs from an earlier copy of the same sheet. Shared chunks cost nothing.
    pub fn changes(&self, old: &Sheet, mut f: impl FnMut(u32, u32)) {
        let blank = Chunk::new();
        for c in 0..self.cols.len().max(old.cols.len()) {
            let (a, b) = (
                self.cols.get(c).and_then(Option::as_ref),
                old.cols.get(c).and_then(Option::as_ref),
            );
            let same = match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if same {
                continue;
            }
            let n = |x: Option<&Arc<Column>>| x.map_or(0, |x| x.chunks.len());
            for k in 0..n(a).max(n(b)) {
                let get =
                    |x: Option<&'_ Arc<Column>>| x.and_then(|x| x.chunks.get(k).cloned().flatten());
                let (x, y) = (get(a), get(b));
                if let (Some(x), Some(y)) = (&x, &y) {
                    if Arc::ptr_eq(x, y) {
                        continue;
                    }
                }
                let (x, y) = (
                    x.as_deref().unwrap_or(&blank),
                    y.as_deref().unwrap_or(&blank),
                );
                for i in 0..N {
                    let same_formula = match (x.formula(i), y.formula(i)) {
                        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.text == b.text,
                        (None, None) => true,
                        _ => false,
                    };
                    let same_value = match (&x.vals, &y.vals) {
                        (Vals::Nums(a), Vals::Nums(b)) => {
                            a[i] == b[i] || (a[i].is_nan() && b[i].is_nan())
                        }
                        (Vals::Any(a), Vals::Any(b)) => a[i] == b[i],
                        _ => x.value(i) == y.value(i),
                    };
                    if !same_formula || !same_value {
                        f((k * N + i) as u32, c as u32);
                    }
                }
            }
        }
    }
    /// The array formula whose result fills a cell. The formula cell itself is not included.
    pub fn spill_owner(&self, r: u32, c: u32) -> Option<Cell> {
        let hit = |(at, x): (&Cell, &(u32, u32, bool))| {
            !x.2 && (at.r..at.r + x.0).contains(&r)
                && (at.c..at.c + x.1).contains(&c)
                && *at != cell(r, c)
        };
        self.spills.anchors.iter().find(|x| hit(*x)).map(|x| *x.0)
    }
    /// Forgets every spilled result, so cells can move freely before the next calculation.
    pub fn drop_spills(&mut self) {
        for (at, (rows, cols, blocked)) in
            std::mem::take(&mut Arc::make_mut(&mut self.spills).anchors)
        {
            if blocked {
                self.set_value(at.r, at.c, Value::Empty);
                continue;
            }
            for (r, c) in range(at.r, at.c, at.r + rows - 1, at.c + cols - 1).cells() {
                self.set_value(r, c, Value::Empty);
            }
        }
    }
    pub fn merge_at(&self, r: u32, c: u32) -> Option<Range> {
        self.merges.iter().find(|m| m.has(r, c)).copied()
    }
    /// The merged block at a cell, or the cell alone.
    pub fn block(&self, r: u32, c: u32) -> Range {
        self.merge_at(r, c).unwrap_or(range(r, c, r, c))
    }
    /// Grows a range until it cuts through no merged block.
    pub fn expand(&self, mut g: Range) -> Range {
        loop {
            let before = g;
            for m in self.merges.iter() {
                if m.meets(&g) {
                    g = g.union(m);
                }
            }
            if g == before {
                return g;
            }
        }
    }
    /// Moves whole rows or columns. `map` gives the new place of a line, or None when it is deleted.
    pub fn move_lines(&mut self, rows: bool, map: impl Fn(u32) -> Option<u32>) {
        if rows {
            let old = std::mem::take(&mut self.cols);
            self.extent = Extent(AtomicU64::new(0));
            for (c, col) in old.into_iter().enumerate() {
                let Some(col) = col else { continue };
                let c = c as u32;
                for (k, ch) in col.chunks.iter().enumerate() {
                    let Some(ch) = ch else { continue };
                    let base = (k * N) as u32;
                    // Chunks that did not move stay shared with the undo history.
                    if (0..N as u32).all(|i| map(base + i) == Some(base + i)) {
                        self.put_chunk(k, c, ch.clone());
                        continue;
                    }
                    for i in 0..N {
                        if !ch.holds(i) {
                            continue;
                        }
                        let Some(r) = map(base + i as u32).filter(|r| *r < MAX_ROWS) else {
                            continue;
                        };
                        self.set_value(r, c, ch.value(i));
                        self.set_formula(r, c, ch.formula(i).cloned());
                        self.set_own_style(r, c, ch.style(i));
                    }
                }
            }
        } else {
            let old = std::mem::take(&mut self.cols);
            for (c, col) in old.into_iter().enumerate() {
                let (Some(col), Some(to)) = (col, map(c as u32).filter(|c| *c < MAX_COLS)) else {
                    continue;
                };
                let to = to as usize;
                if self.cols.len() <= to {
                    self.cols.resize(to + 1, None);
                }
                self.cols[to] = Some(col);
            }
        }
        self.extent.0.store(UNKNOWN, Relaxed);
    }
    fn put_chunk(&mut self, k: usize, c: u32, ch: Arc<Chunk>) {
        let c = c as usize;
        if self.cols.len() <= c {
            self.cols.resize(c + 1, None);
        }
        let col = Arc::make_mut(self.cols[c].get_or_insert_with(Default::default));
        if col.chunks.len() <= k {
            col.chunks.resize(k + 1, None);
        }
        col.chunks[k] = Some(ch);
    }
    /// Bytes used by cells, for the size report.
    pub fn cell_bytes(&self) -> usize {
        let mut n = 0;
        for col in self.cols.iter().flatten() {
            n += col.chunks.len() * 8;
            for ch in col.chunks.iter().flatten() {
                n +=
                    64 + match &ch.vals {
                        Vals::Nums(_) => N * 8,
                        Vals::Any(_) => N * std::mem::size_of::<Value>(),
                    } + ch.styles.as_ref().map_or(0, |_| N * 4)
                        + ch.formulas.as_ref().map_or(0, |_| N * 8);
            }
        }
        n
    }
}
