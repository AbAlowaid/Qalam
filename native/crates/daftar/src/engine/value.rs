//! Cell values, errors, coercion and A1 addresses.
use std::cmp::Ordering;
use std::sync::Arc;
use warraq_chart::{date, numfmt};

pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Error {
    Div0,
    Value,
    Ref,
    Name,
    Num,
    Na,
    Null,
    Spill,
    Calc,
    Circ,
}
impl Error {
    pub const ALL: [Error; 10] = [
        Error::Div0,
        Error::Value,
        Error::Ref,
        Error::Name,
        Error::Num,
        Error::Na,
        Error::Null,
        Error::Spill,
        Error::Calc,
        Error::Circ,
    ];
    pub fn code(self) -> &'static str {
        match self {
            Error::Div0 => "#DIV/0!",
            Error::Value => "#VALUE!",
            Error::Ref => "#REF!",
            Error::Name => "#NAME?",
            Error::Num => "#NUM!",
            Error::Na => "#N/A",
            Error::Null => "#NULL!",
            Error::Spill => "#SPILL!",
            Error::Calc => "#CALC!",
            Error::Circ => "#CIRC!",
        }
    }
    pub fn parse(s: &str) -> Option<Error> {
        Error::ALL
            .into_iter()
            .find(|e| e.code().eq_ignore_ascii_case(s))
    }
    pub fn explain(self, ar: bool) -> &'static str {
        let (en, a) = match self {
            Error::Div0 => ("Division by zero", "قسمة على صفر"),
            Error::Value => ("Wrong type of value", "نوع القيمة غير مناسب"),
            Error::Ref => ("Invalid reference", "مرجع غير صالح"),
            Error::Name => ("Unknown name or function", "اسم أو دالة غير معروفة"),
            Error::Num => ("Invalid number", "رقم غير صالح"),
            Error::Na => ("Value not available", "القيمة غير متاحة"),
            Error::Null => ("Empty intersection", "تقاطع فارغ"),
            Error::Spill => (
                "The result needs empty cells beside it",
                "تحتاج النتيجة إلى خلايا فارغة بجوارها",
            ),
            Error::Calc => ("Calculation error", "خطأ في الحساب"),
            Error::Circ => ("Circular reference", "مرجع دائري"),
        };
        if ar {
            a
        } else {
            en
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    #[default]
    Empty,
    Num(f64),
    Bool(bool),
    Text(Arc<str>),
    Err(Error),
}
impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::Num(n)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}
impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Text(s.into())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::Text(s.into())
    }
}
impl From<Error> for Value {
    fn from(e: Error) -> Value {
        Value::Err(e)
    }
}
impl From<Result<f64, Error>> for Value {
    fn from(r: Result<f64, Error>) -> Value {
        match r {
            Ok(n) => Value::finite(n),
            Err(e) => Value::Err(e),
        }
    }
}

impl Value {
    pub fn finite(n: f64) -> Value {
        if n.is_finite() {
            Value::Num(n)
        } else {
            Value::Err(Error::Num)
        }
    }
    pub fn is_empty(&self) -> bool {
        matches!(self, Value::Empty)
    }
    /// Empty, or text without characters.
    pub fn is_blank(&self) -> bool {
        match self {
            Value::Empty => true,
            Value::Text(t) => t.is_empty(),
            _ => false,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn error(&self) -> Option<Error> {
        match self {
            Value::Err(e) => Some(*e),
            _ => None,
        }
    }
    pub fn to_num(&self) -> Result<f64, Error> {
        match self {
            Value::Num(n) => Ok(*n),
            Value::Empty => Ok(0.),
            Value::Bool(b) => Ok(*b as u8 as f64),
            Value::Err(e) => Err(*e),
            Value::Text(t) if t.is_empty() => Ok(0.),
            Value::Text(t) => parse_number(t)
                .or_else(|| parse_date(t, false))
                .ok_or(Error::Value),
        }
    }
    pub fn to_bool(&self) -> Result<bool, Error> {
        match self {
            Value::Bool(b) => Ok(*b),
            Value::Num(n) => Ok(*n != 0.),
            Value::Empty => Ok(false),
            Value::Err(e) => Err(*e),
            Value::Text(t) if t.is_empty() => Ok(false),
            Value::Text(t) if t.eq_ignore_ascii_case("true") => Ok(true),
            Value::Text(t) if t.eq_ignore_ascii_case("false") => Ok(false),
            Value::Text(_) => Err(Error::Value),
        }
    }
    /// The plain text of a value. Errors give their code.
    pub fn text(&self) -> Arc<str> {
        match self {
            Value::Empty => "".into(),
            Value::Num(n) => numfmt::num_to_str(*n).into(),
            Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
            Value::Text(t) => t.clone(),
            Value::Err(e) => e.code().into(),
        }
    }
    fn rank(&self) -> u8 {
        match self {
            Value::Num(_) => 1,
            Value::Text(_) => 2,
            Value::Bool(_) => 3,
            Value::Empty => 4,
            Value::Err(_) => 5,
        }
    }
    pub fn same_type(&self, o: &Value) -> bool {
        self.rank() == o.rank()
    }
}

/// Case-insensitive text order.
pub fn cmp_text(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        let x = a.bytes().map(|c| c.to_ascii_lowercase());
        return x.cmp(b.bytes().map(|c| c.to_ascii_lowercase()));
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}
pub fn eq_text(a: &str, b: &str) -> bool {
    cmp_text(a, b) == Ordering::Equal
}

/// Numbers come before text and text before booleans. A blank takes the type of the other side.
pub fn compare(a: &Value, b: &Value) -> Ordering {
    fn blank(like: &Value) -> Value {
        match like {
            Value::Text(_) => "".into(),
            Value::Bool(_) => false.into(),
            _ => 0f64.into(),
        }
    }
    match (a, b) {
        (Value::Empty, Value::Empty) => Ordering::Equal,
        (Value::Empty, _) => compare(&blank(b), b),
        (_, Value::Empty) => compare(a, &blank(a)),
        (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Value::Text(x), Value::Text(y)) => cmp_text(x, y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => a.rank().cmp(&b.rank()),
    }
}

// ---- text to numbers ------------------------------------------------------------------------------------

/// Arabic and Persian digits and separators become their Latin forms.
pub fn latin_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
            '۰'..='۹' => (b'0' + (c as u32 - '۰' as u32) as u8) as char,
            '٫' => '.',
            '٬' => ',',
            '٪' => '%',
            c => c,
        })
        .collect()
}

fn plain_number(s: &str) -> Option<f64> {
    // Accepts 12, 12., .5, 1.5e-3 and nothing else.
    let b = s.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1
        }
        *i - s
    };
    let whole = digits(&mut i);
    let mut frac = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        frac = digits(&mut i);
    }
    if whole + frac == 0 {
        return None;
    }
    if i < b.len() && (b[i] | 32) == b'e' {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return None;
        }
    }
    (i == b.len())
        .then(|| s.parse().ok())
        .flatten()
        .filter(|n: &f64| n.is_finite())
}

/// Reads "1,234.5", "(12)", "12%", "$5" and "1e3" the way typing in a cell does.
pub fn parse_number(text: &str) -> Option<f64> {
    let t = text.trim();
    let first = t.chars().next()?;
    if first.is_ascii_digit() {
        if let Some(n) = plain_number(t) {
            return Some(n);
        }
    } else if first.is_ascii_alphabetic()
        && !["SAR", "USD", "EUR", "AED"]
            .iter()
            .any(|p| t.get(..3).is_some_and(|x| x.eq_ignore_ascii_case(p)))
    {
        return None;
    }
    let s = latin_digits(t);
    let mut s = s.trim();
    let (mut neg, mut pct) = (false, false);
    if s.len() >= 2 && s.starts_with('(') && s.ends_with(')') {
        neg = true;
        s = s[1..s.len() - 1].trim();
    }
    if let Some(r) = s.strip_suffix('%') {
        pct = true;
        s = r.trim();
    }
    s = s.strip_prefix('+').unwrap_or(s);
    if let Some(r) = s.strip_prefix('-') {
        neg = !neg;
        s = r.trim();
    }
    for p in [
        "$", "€", "£", "¥", "﷼", "SAR", "USD", "EUR", "AED", "ر.س.", "ر.س",
    ] {
        if s.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p)) {
            s = s[p.len()..].trim_start();
            break;
        }
    }
    for p in ["SAR", "ر.س.", "ر.س", "﷼"] {
        if s.len() > p.len()
            && s.get(s.len() - p.len()..)
                .is_some_and(|x| x.eq_ignore_ascii_case(p))
        {
            s = s[..s.len() - p.len()].trim_end();
            break;
        }
    }
    let n = if s.contains(',') {
        plain_number(&ungroup(s)?)
    } else {
        plain_number(s)
    }?;
    let n = if pct { n / 100. } else { n };
    Some(if neg { -n } else { n })
}
/// Removes thousands separators when they are placed correctly.
pub fn ungroup(s: &str) -> Option<String> {
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    let mut parts = whole.split(',');
    let head = parts.next()?;
    let ok = (1..=3).contains(&head.len())
        && head.bytes().all(|c| c.is_ascii_digit())
        && parts.clone().count() > 0;
    if !ok
        || !parts.all(|p| p.len() == 3 && p.bytes().all(|c| c.is_ascii_digit()))
        || !frac.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some(s.replace(',', ""))
}

pub fn parse_time(text: &str) -> Option<f64> {
    let s = latin_digits(text.trim());
    if !s.contains(':') || s.len() > 40 {
        return None;
    }
    let lower = s.to_lowercase();
    let (body, half) = if let Some(b) = lower.strip_suffix("am").or(lower.strip_suffix('ص')) {
        (b.trim(), Some(false))
    } else if let Some(b) = lower.strip_suffix("pm").or(lower.strip_suffix('م')) {
        (b.trim(), Some(true))
    } else {
        (lower.as_str(), None)
    };
    let mut p = body.split(':');
    let num = |s: &str, lens: std::ops::RangeInclusive<usize>| {
        (lens.contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let mut h = num(p.next()?, 1..=2)?;
    let m = num(p.next()?, 2..=2)?;
    let (mut sec, mut part) = (0, 0.);
    if let Some(x) = p.next() {
        let (a, b) = x.split_once('.').unwrap_or((x, ""));
        sec = num(a, 2..=2)?;
        if !b.is_empty() {
            part = format!("0.{b}").parse().ok()?;
        }
    }
    if p.next().is_some() || m > 59 || sec > 59 {
        return None;
    }
    if let Some(pm) = half {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if pm { 12 } else { 0 };
    }
    Some((h as f64 * 3600. + m as f64 * 60. + sec as f64 + part) / 86400.)
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Reads a typed date, with an optional time after it, as a serial number.
pub fn parse_date(text: &str, day_first: bool) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() || t.len() > 60 || !t.chars().any(|c| c.is_numeric()) {
        return None;
    }
    let s = latin_digits(t);
    let mut s = s.as_str();
    let mut time = 0.;
    if s.contains(':') {
        let c = s.find(':')?;
        let cut = s[..c].rfind([' ', 'T', '\t']);
        match cut {
            None => return parse_time(s),
            Some(i) => {
                time = parse_time(&s[i + 1..])?;
                s = s[..i].trim();
            }
        }
    }
    let year = |s: &str| -> Option<i32> {
        let y: i32 = s.parse().ok()?;
        match s.len() {
            2 | 3 => Some(if y < 30 {
                y + 2000
            } else if y < 100 {
                y + 1900
            } else {
                y
            }),
            4 => Some(y),
            _ => None,
        }
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let p: Vec<&str> = s
        .split(['-', '/', '.', ' ', ','])
        .filter(|x| !x.is_empty())
        .collect();
    if p.len() != 3 {
        return None;
    }
    let small = |s: &str| {
        (s.len() <= 2 && digits(s))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let month = |s: &str| {
        let l = s.to_ascii_lowercase();
        (l.len() >= 3 && l.is_ascii() && l.bytes().all(|c| c.is_ascii_alphabetic()))
            .then(|| MONTHS.iter().position(|m| l.starts_with(m)))
            .flatten()
            .map(|i| i as u32 + 1)
    };
    let (y, m, d);
    if digits(p[0]) && p[0].len() == 4 {
        if s.contains([' ', ',']) {
            return None;
        }
        (y, m, d) = (p[0].parse().ok()?, small(p[1])?, small(p[2])?);
    } else if let (Some(a), Some(b)) = (small(p[0]), small(p[1])) {
        if s.contains([' ', ',']) || !digits(p[2]) {
            return None;
        }
        let (mut mm, mut dd) = if day_first { (b, a) } else { (a, b) };
        if mm > 12 && dd <= 12 {
            std::mem::swap(&mut mm, &mut dd);
        }
        (y, m, d) = (year(p[2])?, mm, dd);
    } else if let (Some(a), Some(b)) = (small(p[0]), month(p[1])) {
        (y, m, d) = (digits(p[2]).then(|| year(p[2])).flatten()?, b, a);
    } else {
        let day = p[1].trim_end_matches(|c: char| c.is_ascii_alphabetic());
        (y, m, d) = (
            digits(p[2]).then(|| year(p[2])).flatten()?,
            month(p[0])?,
            small(day)?,
        );
    }
    if !(1..=12).contains(&m) || d < 1 || !(1900..=9999).contains(&y) || d > date::month_days(y, m)
    {
        return None;
    }
    Some(date::serial(y as i64, m as i64, d as i64) + time)
}

pub fn now() -> f64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    date::serial(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
        + ((t.wHour as f64 * 60. + t.wMinute as f64) * 60.
            + t.wSecond as f64
            + t.wMilliseconds as f64 / 1000.)
            / 86400.
}

// ---- addresses --------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Cell {
    pub r: u32,
    pub c: u32,
}
pub fn cell(r: u32, c: u32) -> Cell {
    Cell { r, c }
}
/// A rectangle of cells with inclusive edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range {
    pub r1: u32,
    pub c1: u32,
    pub r2: u32,
    pub c2: u32,
}
pub fn range(r1: u32, c1: u32, r2: u32, c2: u32) -> Range {
    Range {
        r1: r1.min(r2),
        c1: c1.min(c2),
        r2: r1.max(r2),
        c2: c1.max(c2),
    }
}
impl From<Cell> for Range {
    fn from(c: Cell) -> Range {
        range(c.r, c.c, c.r, c.c)
    }
}
impl Range {
    pub fn between(a: Cell, b: Cell) -> Range {
        range(a.r, a.c, b.r, b.c)
    }
    pub fn start(&self) -> Cell {
        cell(self.r1, self.c1)
    }
    pub fn end(&self) -> Cell {
        cell(self.r2, self.c2)
    }
    pub fn rows(&self) -> u32 {
        self.r2 - self.r1 + 1
    }
    pub fn cols(&self) -> u32 {
        self.c2 - self.c1 + 1
    }
    pub fn area(&self) -> u64 {
        self.rows() as u64 * self.cols() as u64
    }
    pub fn is_cell(&self) -> bool {
        self.r1 == self.r2 && self.c1 == self.c2
    }
    pub fn has(&self, r: u32, c: u32) -> bool {
        r >= self.r1 && r <= self.r2 && c >= self.c1 && c <= self.c2
    }
    pub fn covers(&self, o: &Range) -> bool {
        self.has(o.r1, o.c1) && self.has(o.r2, o.c2)
    }
    pub fn meets(&self, o: &Range) -> bool {
        self.r1 <= o.r2 && self.r2 >= o.r1 && self.c1 <= o.c2 && self.c2 >= o.c1
    }
    pub fn intersect(&self, o: &Range) -> Option<Range> {
        self.meets(o).then(|| Range {
            r1: self.r1.max(o.r1),
            c1: self.c1.max(o.c1),
            r2: self.r2.min(o.r2),
            c2: self.c2.min(o.c2),
        })
    }
    pub fn union(&self, o: &Range) -> Range {
        Range {
            r1: self.r1.min(o.r1),
            c1: self.c1.min(o.c1),
            r2: self.r2.max(o.r2),
            c2: self.c2.max(o.c2),
        }
    }
    pub fn whole_cols(&self) -> bool {
        self.r1 == 0 && self.r2 == MAX_ROWS - 1
    }
    pub fn whole_rows(&self) -> bool {
        self.c1 == 0 && self.c2 == MAX_COLS - 1
    }
    pub fn cells(self) -> impl Iterator<Item = (u32, u32)> {
        (self.r1..=self.r2).flat_map(move |r| (self.c1..=self.c2).map(move |c| (r, c)))
    }
    pub fn name(&self) -> String {
        if self.is_cell() {
            cell_name(self.r1, self.c1)
        } else if self.whole_cols() {
            format!("{}:{}", col_name(self.c1), col_name(self.c2))
        } else if self.whole_rows() {
            format!("{}:{}", self.r1 + 1, self.r2 + 1)
        } else {
            format!(
                "{}:{}",
                cell_name(self.r1, self.c1),
                cell_name(self.r2, self.c2)
            )
        }
    }
    /// The name with dollar signs, for ranges stored in charts and defined names.
    pub fn abs_name(&self) -> String {
        if self.is_cell() {
            format!("${}${}", col_name(self.c1), self.r1 + 1)
        } else if self.whole_cols() {
            format!("${}:${}", col_name(self.c1), col_name(self.c2))
        } else if self.whole_rows() {
            format!("${}:${}", self.r1 + 1, self.r2 + 1)
        } else {
            format!(
                "${}${}:${}${}",
                col_name(self.c1),
                self.r1 + 1,
                col_name(self.c2),
                self.r2 + 1
            )
        }
    }
}

pub fn col_name(c: u32) -> String {
    let mut c = c + 1;
    let mut b = Vec::with_capacity(3);
    while c > 0 {
        let m = (c - 1) % 26;
        b.push(b'A' + m as u8);
        c = (c - m) / 26;
    }
    b.reverse();
    String::from_utf8(b).unwrap_or_default()
}
pub fn cell_name(r: u32, c: u32) -> String {
    format!("{}{}", col_name(c), r + 1)
}
pub fn col_index(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 {
        return None;
    }
    let mut n = 0;
    for b in s.bytes() {
        if !b.is_ascii_alphabetic() {
            return None;
        }
        n = n * 26 + (b & 31) as u32;
    }
    (n <= MAX_COLS).then(|| n - 1)
}
fn row_index(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 7 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u32>()
        .ok()
        .filter(|n| (1..=MAX_ROWS).contains(n))
        .map(|n| n - 1)
}
pub fn parse_cell(s: &str) -> Option<Cell> {
    let s = s.trim();
    let s = s.strip_prefix('$').unwrap_or(s);
    let i = s.find(|c: char| !c.is_ascii_alphabetic())?;
    let (a, b) = s.split_at(i);
    Some(cell(
        row_index(b.strip_prefix('$').unwrap_or(b))?,
        col_index(a)?,
    ))
}
/// "A1", "A1:B7", "A:C" or "3:9".
pub fn parse_range(s: &str) -> Option<Range> {
    let s = s.trim();
    let Some((a, b)) = s.split_once(':') else {
        return parse_cell(s).map(Range::from);
    };
    if let (Some(a), Some(b)) = (parse_cell(a), parse_cell(b)) {
        return Some(Range::between(a, b));
    }
    let bare = |s: &str| s.strip_prefix('$').unwrap_or(s).to_string();
    let (a, b) = (bare(a), bare(b));
    if let (Some(a), Some(b)) = (col_index(&a), col_index(&b)) {
        return Some(range(0, a, MAX_ROWS - 1, b));
    }
    Some(range(row_index(&a)?, 0, row_index(&b)?, MAX_COLS - 1))
}

/// Letters that can appear in names besides ASCII ones.
pub fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
        || c == '_'
        || ('\u{600}'..='\u{6FF}').contains(&c)
        || ('\u{C0}'..='\u{24F}').contains(&c)
}
pub fn is_word(c: char) -> bool {
    is_letter(c) || c.is_ascii_digit() || c == '.'
}
pub fn quote_sheet(n: &str) -> String {
    let plain = n.chars().next().is_some_and(is_letter)
        && n.chars().all(is_word)
        && parse_cell(n).is_none()
        && {
            let u = n.to_ascii_uppercase();
            // R1C1 style names are ambiguous to other programs.
            !(u.starts_with('R')
                && u[1..]
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .strip_prefix('C')
                    .is_some_and(|x| x.bytes().all(|b| b.is_ascii_digit())))
                && col_index(n).is_none_or(|_| n.len() > 1)
                && !(n.starts_with(|c: char| c.is_ascii_alphabetic())
                    && n.trim_start_matches(|c: char| c.is_ascii_alphabetic())
                        .bytes()
                        .all(|b| b.is_ascii_digit())
                    && n.ends_with(|c: char| c.is_ascii_digit())
                    && n.find(|c: char| c.is_ascii_digit()).is_some_and(|i| i <= 3))
        };
    if plain {
        n.to_string()
    } else {
        format!("'{}'", n.replace('\'', "''"))
    }
}
