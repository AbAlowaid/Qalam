//! Formula text to tree and back. References remember their place in the text so a formula can be rewritten in place.
use super::func::{self, Func};
use super::value::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cell,
    Range,
    Cols,
    Rows,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub sheet: Option<Arc<str>>,
    pub kind: Kind,
    /// Corners as written, which may be in any order.
    pub r1: u32,
    pub c1: u32,
    pub r2: u32,
    pub c2: u32,
    /// Fixed parts, marked with a dollar sign: row 1, column 1, row 2, column 2.
    pub fixed: [bool; 4],
    pub start: u32,
    pub end: u32,
}
impl Ref {
    pub fn range(&self) -> Range {
        range(self.r1, self.c1, self.r2, self.c2)
    }
    pub fn of(g: Range) -> Ref {
        let kind = if g.is_cell() {
            Kind::Cell
        } else if g.whole_cols() {
            Kind::Cols
        } else if g.whole_rows() {
            Kind::Rows
        } else {
            Kind::Range
        };
        Ref {
            sheet: None,
            kind,
            r1: g.r1,
            c1: g.c1,
            r2: g.r2,
            c2: g.c2,
            fixed: [false; 4],
            start: 0,
            end: 0,
        }
    }
    pub fn text(&self) -> String {
        let d = |b: bool| if b { "$" } else { "" };
        let [fr1, fc1, fr2, fc2] = self.fixed;
        let body = match self.kind {
            Kind::Cols => format!(
                "{}{}:{}{}",
                d(fc1),
                col_name(self.c1),
                d(fc2),
                col_name(self.c2)
            ),
            Kind::Rows => format!("{}{}:{}{}", d(fr1), self.r1 + 1, d(fr2), self.r2 + 1),
            _ => {
                let a = format!("{}{}{}{}", d(fc1), col_name(self.c1), d(fr1), self.r1 + 1);
                if self.kind == Kind::Range {
                    format!(
                        "{a}:{}{}{}{}",
                        d(fc2),
                        col_name(self.c2),
                        d(fr2),
                        self.r2 + 1
                    )
                } else {
                    a
                }
            }
        };
        match &self.sheet {
            Some(s) => format!("{}!{body}", quote_sheet(s)),
            None => body,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Join,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}
#[derive(Clone, Debug)]
pub enum Expr {
    Val(Value),
    /// An argument left out between commas.
    Missing,
    Ref(Ref),
    Name {
        name: Arc<str>,
        sheet: Option<Arc<str>>,
    },
    Table {
        table: Arc<str>,
        spec: Arc<str>,
    },
    Spill(Box<Expr>),
    /// `@`: one value from the formula's own row or column.
    One(Box<Expr>),
    Percent(Box<Expr>),
    Neg(Box<Expr>),
    Plus(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    /// Two references joined with a colon.
    Span(Box<Expr>, Box<Expr>),
    Array {
        rows: u32,
        cols: u32,
        data: Arc<[Value]>,
    },
    Call {
        name: Arc<str>,
        func: Option<&'static Func>,
        args: Vec<Expr>,
    },
    Invoke(Box<Expr>, Vec<Expr>),
}
impl Expr {
    pub fn walk(&self, f: &mut dyn FnMut(&Expr)) {
        f(self);
        match self {
            Expr::Spill(e) | Expr::One(e) | Expr::Percent(e) | Expr::Neg(e) | Expr::Plus(e) => {
                e.walk(f)
            }
            Expr::Bin(_, a, b) | Expr::Span(a, b) => {
                a.walk(f);
                b.walk(f);
            }
            Expr::Call { args, .. } => args.iter().for_each(|a| a.walk(f)),
            Expr::Invoke(e, args) => {
                e.walk(f);
                args.iter().for_each(|a| a.walk(f));
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxError {
    pub at: usize,
    pub what: Wrong,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Wrong {
    Unexpected(String),
    Expected(char),
    OpenText,
    OpenArray,
    End,
    Deep,
}
impl SyntaxError {
    pub fn text(&self, ar: bool) -> String {
        let t = |a: &str, b: &str| if ar { b.to_string() } else { a.to_string() };
        match &self.what {
            Wrong::Unexpected(s) => format!(
                "{} “{s}”",
                t("There is an unexpected", "يوجد رمز غير متوقع")
            ),
            Wrong::Expected(c) => format!("{} “{c}”", t("The formula is missing", "ينقص الصيغة")),
            Wrong::OpenText => t(
                "A text value is missing its closing quote",
                "نص تنقصه علامة الاقتباس الأخيرة",
            ),
            Wrong::OpenArray => t(
                "An array is missing its closing brace",
                "مصفوفة ينقصها قوس الإغلاق",
            ),
            Wrong::End => t("The formula is not complete", "الصيغة غير مكتملة"),
            Wrong::Deep => t(
                "The formula is nested too deeply",
                "الصيغة متداخلة أكثر من اللازم",
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Text(String),
    Bool(bool),
    Err(Error),
    Ref(Ref),
    Name(Arc<str>, Option<Arc<str>>),
    Table(Arc<str>, Arc<str>),
    Func(String),
    Op(&'static str),
}
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
}

const OPS: [&str; 21] = [
    "<=", ">=", "<>", "+", "-", "*", "/", "^", "&", "=", "<", ">", "%", ":", ",", ";", "(", ")",
    "{", "}", "@",
];

/// Reads one reference body such as `$A$1:B7`, `A:C` or `3:5` and returns it with its length.
fn ref_body(s: &str) -> Option<(Ref, usize)> {
    let b = s.as_bytes();
    let part = |mut i: usize| -> (bool, usize, usize, bool, usize, usize) {
        // column dollar, letters from..to, row dollar, digits from..to
        let d1 = b.get(i) == Some(&b'$');
        i += d1 as usize;
        let a = i;
        while i < b.len() && b[i].is_ascii_alphabetic() {
            i += 1
        }
        let e = i;
        let d2 = b.get(i) == Some(&b'$') && e > a;
        i += d2 as usize;
        let c = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1
        }
        (d1, a, e, d2, c, i)
    };
    let row = |x: &str| {
        x.parse::<u32>()
            .ok()
            .filter(|n| (1..=MAX_ROWS).contains(n))
            .map(|n| n - 1)
    };
    let ends = |i: usize| {
        s[i..]
            .chars()
            .next()
            .is_none_or(|c| !is_word(c) && c != '(' && c != '!')
    };
    let (d1, a1, e1, d2, r1, end1) = part(0);
    let full = e1 > a1 && end1 > r1;
    let two = b.get(end1) == Some(&b':');
    if full {
        let (c, r) = (col_index(&s[a1..e1])?, row(&s[r1..end1])?);
        let one = Ref {
            sheet: None,
            kind: Kind::Cell,
            r1: r,
            c1: c,
            r2: r,
            c2: c,
            fixed: [d2, d1, d2, d1],
            start: 0,
            end: 0,
        };
        if two {
            let (x1, a, e, x2, d, end) = part(end1 + 1);
            if e > a && end > d && ends(end) {
                let (c2, r2) = (col_index(&s[a..e])?, row(&s[d..end])?);
                return Some((
                    Ref {
                        kind: Kind::Range,
                        r2,
                        c2,
                        fixed: [d2, d1, x2, x1],
                        ..one
                    },
                    end,
                ));
            }
        }
        return ends(end1).then_some((one, end1));
    }
    if !two {
        return None;
    }
    let (x1, a, e, x2, d, end) = part(end1 + 1);
    if !ends(end) || d2 || x2 {
        return None;
    }
    if e1 > a1 && end1 == e1 && e > a && end == e {
        let (c1, c2) = (col_index(&s[a1..e1])?, col_index(&s[a..e])?);
        return Some((
            Ref {
                sheet: None,
                kind: Kind::Cols,
                r1: 0,
                c1,
                r2: MAX_ROWS - 1,
                c2,
                fixed: [true, d1, true, x1],
                start: 0,
                end: 0,
            },
            end,
        ));
    }
    if e1 == a1 && end1 > r1 && e == a && end > d {
        let (y1, y2) = (row(&s[r1..end1])?, row(&s[d..end])?);
        return Some((
            Ref {
                sheet: None,
                kind: Kind::Rows,
                r1: y1,
                c1: 0,
                r2: y2,
                c2: MAX_COLS - 1,
                fixed: [d1, true, x1, true],
                start: 0,
                end: 0,
            },
            end,
        ));
    }
    None
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, SyntaxError> {
    let mut out = vec![];
    let mut i = 0;
    let err = |at: usize, what: Wrong| Err(SyntaxError { at, what });
    let word = |i: usize| {
        i + src[i..]
            .find(|c: char| !is_word(c))
            .unwrap_or(src.len() - i)
    };
    let brackets = |i: usize| {
        let mut depth = 0;
        for (k, c) in src[i..].char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return i + k + 1;
                    }
                }
                _ => {}
            }
        }
        src.len()
    };
    while let Some(ch) = src[i..].chars().next() {
        let start = i;
        let mut push = |tok: Tok, end: usize| {
            out.push(Token { tok, start, end });
            end
        };
        if ch.is_whitespace() || matches!(ch, '\u{200e}' | '\u{200f}') {
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' {
            let mut s = String::new();
            let mut k = i + 1;
            loop {
                let Some(q) = src[k..].find('"') else {
                    return err(start, Wrong::OpenText);
                };
                s.push_str(&src[k..k + q]);
                k += q + 1;
                if src[k..].starts_with('"') {
                    s.push('"');
                    k += 1;
                } else {
                    break;
                }
            }
            i = push(Tok::Text(s), k);
            continue;
        }
        if ch == '#' {
            let e = Error::ALL.into_iter().find(|e| {
                src[i..]
                    .get(..e.code().len())
                    .is_some_and(|x| x.eq_ignore_ascii_case(e.code()))
            });
            i = match e {
                Some(e) => push(Tok::Err(e), i + e.code().len()),
                None => push(Tok::Op("#"), i + 1),
            };
            continue;
        }
        if ch.is_ascii_digit()
            || (ch == '.' && src[i + 1..].starts_with(|c: char| c.is_ascii_digit()))
        {
            if let Some((mut r, n)) = ref_body(&src[i..]).filter(|_| ch != '.') {
                (r.start, r.end) = (i as u32, (i + n) as u32);
                i = push(Tok::Ref(r), i + n);
                continue;
            }
            let b = src.as_bytes();
            let mut k = i;
            let digits = |mut k: usize| {
                while k < b.len() && b[k].is_ascii_digit() {
                    k += 1
                }
                k
            };
            k = digits(k);
            if b.get(k) == Some(&b'.') {
                k = digits(k + 1);
            }
            if b.get(k).is_some_and(|c| c | 32 == b'e') {
                let s = k + 1 + b.get(k + 1).is_some_and(|c| matches!(c, b'+' | b'-')) as usize;
                let e = digits(s);
                if e > s {
                    k = e;
                }
            }
            let n = src[i..k].parse().unwrap_or(f64::INFINITY);
            i = push(Tok::Num(n), k);
            continue;
        }
        if ch == '\'' || ch == '$' || ch == '\\' || is_letter(ch) {
            // A sheet name before an exclamation mark.
            let mut at = i;
            let mut sheet = None;
            if ch == '\'' {
                let mut k = i + 1;
                let mut name = String::new();
                loop {
                    let Some(q) = src[k..].find('\'') else {
                        return err(start, Wrong::Unexpected("'".into()));
                    };
                    name.push_str(&src[k..k + q]);
                    k += q + 1;
                    if src[k..].starts_with('\'') {
                        name.push('\'');
                        k += 1;
                    } else {
                        break;
                    }
                }
                if !src[k..].starts_with('!') || name.is_empty() {
                    return err(start, Wrong::Unexpected("'".into()));
                }
                sheet = Some(Arc::<str>::from(name));
                at = k + 1;
            } else if is_letter(ch) {
                let k = word(i);
                if src[k..].starts_with('!') {
                    sheet = Some(src[i..k].into());
                    at = k + 1;
                }
            }
            if let Some((mut r, n)) = ref_body(&src[at..]) {
                (r.start, r.end) = (i as u32, (at + n) as u32);
                r.sheet = sheet;
                i = push(Tok::Ref(r), at + n);
                continue;
            }
            if sheet.is_some() && src[at..].starts_with("#REF!") {
                i = push(Tok::Err(Error::Ref), at + 5);
                continue;
            }
            let first = src[at..].chars().next();
            if !first.is_some_and(|c| is_letter(c) || c == '\\') {
                return err(
                    at,
                    Wrong::Unexpected(first.map(String::from).unwrap_or_default()),
                );
            }
            let k = word(at + first.map_or(0, char::len_utf8));
            let mut w = &src[at..k];
            for p in ["_xlfn.", "_xlws.", "_xlpm."] {
                if w.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p)) {
                    w = &w[p.len()..];
                }
            }
            let rest = &src[k..];
            i = if rest.starts_with('(') {
                push(Tok::Func(w.to_uppercase()), k)
            } else if rest.starts_with('[') {
                let e = brackets(k);
                push(Tok::Table(w.into(), src[k..e].into()), e)
            } else if sheet.is_none() && w.eq_ignore_ascii_case("true") {
                push(Tok::Bool(true), k)
            } else if sheet.is_none() && w.eq_ignore_ascii_case("false") {
                push(Tok::Bool(false), k)
            } else {
                push(Tok::Name(w.into(), sheet), k)
            };
            continue;
        }
        if ch == '[' {
            let e = brackets(i);
            i = push(Tok::Table("".into(), src[i..e].into()), e);
            continue;
        }
        // Arabic keyboards type these separators.
        let alt = match ch {
            '،' => Some(","),
            '؛' => Some(";"),
            '×' => Some("*"),
            '÷' => Some("/"),
            '−' => Some("-"),
            '≤' => Some("<="),
            '≥' => Some(">="),
            '≠' => Some("<>"),
            _ => None,
        };
        let op = OPS
            .iter()
            .find(|o| alt.map_or(src[i..].starts_with(**o), |a| a == **o));
        match op {
            Some(o) => {
                i = push(
                    Tok::Op(o),
                    i + if alt.is_some() {
                        ch.len_utf8()
                    } else {
                        o.len()
                    },
                )
            }
            None => return err(i, Wrong::Unexpected(ch.to_string())),
        }
    }
    Ok(out)
}

struct Parser<'a> {
    toks: &'a [Token],
    p: usize,
    end: usize,
    depth: u32,
}
impl Parser<'_> {
    fn op(&self) -> Option<&'static str> {
        match self.toks.get(self.p)?.tok {
            Tok::Op(o) => Some(o),
            _ => None,
        }
    }
    fn fail<T>(&self, what: Wrong) -> Result<T, SyntaxError> {
        Err(SyntaxError {
            at: self.toks.get(self.p).map_or(self.end, |t| t.start),
            what,
        })
    }
    fn expect(&mut self, o: &str) -> Result<(), SyntaxError> {
        if self.op() == Some(o) {
            self.p += 1;
            return Ok(());
        }
        self.fail(Wrong::Expected(o.chars().next().unwrap_or(' ')))
    }
    fn args(&mut self) -> Result<Vec<Expr>, SyntaxError> {
        self.expect("(")?;
        let mut v = vec![];
        if self.op() == Some(")") {
            self.p += 1;
            return Ok(v);
        }
        loop {
            v.push(if matches!(self.op(), Some("," | ";" | ")")) {
                Expr::Missing
            } else {
                self.expr(0)?
            });
            // Some regions separate arguments with semicolons.
            if matches!(self.op(), Some("," | ";")) {
                self.p += 1;
            } else {
                self.expect(")")?;
                return Ok(v);
            }
        }
    }
    fn array(&mut self) -> Result<Expr, SyntaxError> {
        let (mut rows, mut cur): (Vec<Vec<Value>>, Vec<Value>) = (vec![], vec![]);
        loop {
            let mut sign = 1.;
            if let Some(o @ ("-" | "+")) = self.op() {
                sign = if o == "-" { -1. } else { 1. };
                self.p += 1;
            }
            let Some(t) = self.toks.get(self.p) else {
                return self.fail(Wrong::OpenArray);
            };
            cur.push(match &t.tok {
                Tok::Num(n) => Value::finite(n * sign),
                Tok::Text(s) => s.as_str().into(),
                Tok::Bool(b) => (*b).into(),
                Tok::Err(e) => (*e).into(),
                _ => return self.fail(Wrong::OpenArray),
            });
            self.p += 1;
            match self.op() {
                Some(",") => {}
                Some(";") => rows.push(std::mem::take(&mut cur)),
                Some("}") => break,
                _ => return self.fail(Wrong::OpenArray),
            }
            self.p += 1;
        }
        self.p += 1;
        rows.push(cur);
        let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
        let data: Vec<Value> = rows
            .iter()
            .flat_map(|r| (0..cols).map(|i| r.get(i).cloned().unwrap_or(Value::Err(Error::Na))))
            .collect();
        Ok(Expr::Array {
            rows: rows.len() as u32,
            cols: cols as u32,
            data: data.into(),
        })
    }
    fn primary(&mut self) -> Result<Expr, SyntaxError> {
        let Some(t) = self.toks.get(self.p) else {
            return self.fail(Wrong::End);
        };
        self.p += 1;
        let e = match &t.tok {
            Tok::Num(n) => Expr::Val(Value::finite(*n)),
            Tok::Text(s) => Expr::Val(s.as_str().into()),
            Tok::Bool(b) => Expr::Val((*b).into()),
            Tok::Err(e) => Expr::Val((*e).into()),
            Tok::Ref(r) => Expr::Ref(r.clone()),
            Tok::Name(n, s) => Expr::Name {
                name: n.clone(),
                sheet: s.clone(),
            },
            Tok::Table(t, s) => Expr::Table {
                table: t.clone(),
                spec: s.clone(),
            },
            Tok::Func(n) => {
                let args = self.args()?;
                Expr::Call {
                    func: func::find(n),
                    name: n.as_str().into(),
                    args,
                }
            }
            Tok::Op("(") => {
                let e = self.expr(0)?;
                self.expect(")")?;
                e
            }
            Tok::Op("-") => return Ok(Expr::Neg(self.expr(70)?.into())),
            Tok::Op("+") => return Ok(Expr::Plus(self.expr(70)?.into())),
            Tok::Op("@") => return Ok(Expr::One(self.expr(70)?.into())),
            Tok::Op("{") => self.array()?,
            Tok::Op(o) => {
                self.p -= 1;
                return self.fail(Wrong::Unexpected(o.to_string()));
            }
        };
        let mut e = e;
        loop {
            match self.op() {
                Some("#") if matches!(e, Expr::Ref(_)) => {
                    self.p += 1;
                    e = Expr::Spill(e.into());
                }
                Some("(") if matches!(e, Expr::Call { .. } | Expr::Invoke(..)) => {
                    e = Expr::Invoke(e.into(), self.args()?)
                }
                _ => return Ok(e),
            }
        }
    }
    fn expr(&mut self, min: u8) -> Result<Expr, SyntaxError> {
        self.depth += 1;
        if self.depth > 120 {
            return self.fail(Wrong::Deep);
        }
        let mut left = self.primary()?;
        while let Some(o) = self.op() {
            let (bp, op) = match o {
                "%" => {
                    if min > 60 {
                        break;
                    }
                    self.p += 1;
                    left = Expr::Percent(left.into());
                    continue;
                }
                ":" => {
                    if min > 80 {
                        break;
                    }
                    self.p += 1;
                    let r = self.expr(81)?;
                    left = Expr::Span(left.into(), r.into());
                    continue;
                }
                "=" => (10, Op::Eq),
                "<>" => (10, Op::Ne),
                "<" => (10, Op::Lt),
                ">" => (10, Op::Gt),
                "<=" => (10, Op::Le),
                ">=" => (10, Op::Ge),
                "&" => (20, Op::Join),
                "+" => (30, Op::Add),
                "-" => (30, Op::Sub),
                "*" => (40, Op::Mul),
                "/" => (40, Op::Div),
                "^" => (50, Op::Pow),
                _ => break,
            };
            if bp < min {
                break;
            }
            self.p += 1;
            let right = self.expr(bp + 1)?;
            left = Expr::Bin(op, left.into(), right.into());
        }
        self.depth -= 1;
        Ok(left)
    }
}

pub fn parse(src: &str) -> Result<Expr, SyntaxError> {
    if src.len() > 1 << 16 {
        return Err(SyntaxError {
            at: 0,
            what: Wrong::Deep,
        });
    }
    let toks = tokenize(src)?;
    let mut p = Parser {
        toks: &toks,
        p: 0,
        end: src.len(),
        depth: 0,
    };
    let e = p.expr(0)?;
    if let Some(t) = toks.get(p.p) {
        return p.fail(Wrong::Unexpected(src[t.start..t.end].to_string()));
    }
    Ok(e)
}

pub struct Parsed {
    pub expr: Result<Expr, SyntaxError>,
    /// Recalculates after every change.
    pub volatile: bool,
    /// Reads cells that are only known while calculating.
    pub dynamic: bool,
    /// Holds SUBTOTAL or AGGREGATE, whose results follow hidden rows.
    pub totals: bool,
}
impl Parsed {
    pub fn new(src: &str) -> Parsed {
        let expr = parse(src);
        let (mut volatile, mut dynamic, mut totals) = (false, false, false);
        if let Ok(e) = &expr {
            e.walk(&mut |x| {
                // The corners of a joined range are found while calculating, so what lies between is too.
                dynamic |= matches!(x, Expr::Span(..));
                volatile |= dynamic;
                if let Expr::Call { name, .. } = x {
                    let d = matches!(&**name, "OFFSET" | "INDIRECT");
                    dynamic |= d;
                    totals |= matches!(&**name, "SUBTOTAL" | "AGGREGATE");
                    volatile |= d
                        || matches!(
                            &**name,
                            "NOW"
                                | "TODAY"
                                | "RAND"
                                | "RANDBETWEEN"
                                | "RANDARRAY"
                                | "INFO"
                                | "CELL"
                        );
                }
            });
        }
        Parsed {
            expr,
            volatile,
            dynamic,
            totals,
        }
    }
}

/// What to do with one reference while rewriting a formula.
pub enum Change {
    Keep,
    To(Ref),
    Broken,
}
/// Rebuilds a formula's text. Returns None when nothing changed.
pub fn rewrite(src: &str, e: &Expr, mut f: impl FnMut(&Ref) -> Change) -> Option<String> {
    let mut refs = vec![];
    e.walk(&mut |x| {
        if let Expr::Ref(r) = x {
            refs.push(r.clone());
        }
    });
    refs.sort_by_key(|r| r.start);
    let (mut out, mut last) = (String::new(), 0);
    for r in &refs {
        let new = match f(r) {
            Change::Keep => continue,
            Change::To(n) => n.text(),
            Change::Broken => "#REF!".into(),
        };
        out.push_str(src.get(last..r.start as usize)?);
        out.push_str(&new);
        last = r.end as usize;
    }
    if last == 0 {
        return None;
    }
    out.push_str(src.get(last..)?);
    Some(out)
}

/// Moves relative references, as copying a formula does.
pub fn offset(src: &str, e: &Expr, dr: i64, dc: i64) -> Option<String> {
    if dr == 0 && dc == 0 {
        return None;
    }
    rewrite(src, e, |r| {
        let mv = |v: u32, d: i64, fixed: bool, max: u32| {
            let n = v as i64 + if fixed { 0 } else { d };
            (0..max as i64).contains(&n).then_some(n as u32)
        };
        let (dr, dc) = (
            if r.kind == Kind::Cols { 0 } else { dr },
            if r.kind == Kind::Rows { 0 } else { dc },
        );
        let [a, b, c, d] = r.fixed;
        match (
            mv(r.r1, dr, a, MAX_ROWS),
            mv(r.c1, dc, b, MAX_COLS),
            mv(r.r2, dr, c, MAX_ROWS),
            mv(r.c2, dc, d, MAX_COLS),
        ) {
            (Some(r1), Some(c1), Some(r2), Some(c2)) => Change::To(Ref {
                r1,
                c1,
                r2,
                c2,
                ..r.clone()
            }),
            _ => Change::Broken,
        }
    })
}
pub fn offset_text(src: &str, dr: i64, dc: i64) -> String {
    parse(src)
        .ok()
        .and_then(|e| offset(src, &e, dr, dc))
        .unwrap_or_else(|| src.to_string())
}

/// Where one line lands after inserting (`count > 0`) or deleting lines at `at`.
pub fn shift_line(p: u32, at: u32, count: i64, max: u32) -> Option<u32> {
    if p < at {
        return Some(p);
    }
    if count < 0 && ((p - at) as i64) < -count {
        return None;
    }
    let n = p as i64 + count;
    (n < max as i64).then_some(n as u32)
}
/// Shifts both edges of a span. None when all of it was deleted.
pub fn shift_span(a: u32, b: u32, at: u32, count: i64, max: u32) -> Option<(u32, u32)> {
    if count >= 0 {
        let lo = shift_line(a, at, count, max)?;
        return Some((lo, shift_line(b, at, count, max).unwrap_or(max - 1)));
    }
    let del = (-count) as u32;
    let end = at + del - 1;
    if a >= at && b <= end {
        return None;
    }
    let lo = if a > end { a - del } else { a.min(at) };
    let hi = if b > end {
        b - del
    } else {
        b.min(at.wrapping_sub(1))
    };
    (lo <= hi).then_some((lo, hi))
}
/// Follows inserted or deleted lines of `sheet` in a formula that lives on `owner`.
pub fn shift(
    src: &str,
    e: &Expr,
    owner: &str,
    sheet: &str,
    rows: bool,
    at: u32,
    count: i64,
) -> Option<String> {
    rewrite(src, e, |r| {
        if !eq_text(r.sheet.as_deref().unwrap_or(owner), sheet)
            || (rows && r.kind == Kind::Cols)
            || (!rows && r.kind == Kind::Rows)
        {
            return Change::Keep;
        }
        let (a, b, max) = if rows {
            (r.r1, r.r2, MAX_ROWS)
        } else {
            (r.c1, r.c2, MAX_COLS)
        };
        match shift_span(a.min(b), a.max(b), at, count, max) {
            None => Change::Broken,
            Some((x, y)) if (x, y) == (a.min(b), a.max(b)) => Change::Keep,
            Some((x, y)) => {
                let mut n = r.clone();
                if rows {
                    (n.r1, n.r2) = (x, y)
                } else {
                    (n.c1, n.c2) = (x, y)
                }
                Change::To(n)
            }
        }
    })
}
pub fn rename(src: &str, e: &Expr, from: &str, to: &str) -> Option<String> {
    rewrite(src, e, |r| match &r.sheet {
        Some(s) if eq_text(s, from) => Change::To(Ref {
            sheet: Some(to.into()),
            ..r.clone()
        }),
        _ => Change::Keep,
    })
}
