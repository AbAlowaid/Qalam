//! Evaluates formula trees against a workbook.
use super::book::Book;
use super::func::{Body, Func, Lift};
use super::parse::{Expr, Op};
use super::sheet::Sheet;
use super::value::*;
use std::cell::{Cell as Slot, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub type R = Result<V, Error>;

#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    pub rows: u32,
    pub cols: u32,
    pub data: Vec<Value>,
}
impl Array {
    pub fn new(rows: u32, cols: u32, data: Vec<Value>) -> Array {
        debug_assert_eq!(rows as usize * cols as usize, data.len());
        Array { rows, cols, data }
    }
    pub fn build(rows: u32, cols: u32, mut f: impl FnMut(u32, u32) -> Value) -> Array {
        let mut data = Vec::with_capacity(rows as usize * cols as usize);
        for r in 0..rows {
            for c in 0..cols {
                data.push(f(r, c));
            }
        }
        Array { rows, cols, data }
    }
    pub fn column(data: Vec<Value>) -> Array {
        Array {
            rows: data.len() as u32,
            cols: 1,
            data,
        }
    }
    pub fn row(data: Vec<Value>) -> Array {
        Array {
            rows: 1,
            cols: data.len() as u32,
            data,
        }
    }
    pub fn get(&self, r: u32, c: u32) -> &Value {
        &self.data[r as usize * self.cols as usize + c as usize]
    }
    /// Single rows and columns repeat to fill a larger shape.
    pub fn spread(&self, r: u32, c: u32) -> Value {
        let (r, c) = (
            if self.rows == 1 { 0 } else { r },
            if self.cols == 1 { 0 } else { c },
        );
        if r >= self.rows || c >= self.cols {
            Value::Err(Error::Na)
        } else {
            self.get(r, c).clone()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Area {
    /// Index of the sheet in the workbook.
    pub sheet: usize,
    pub range: Range,
}
pub struct Lambda {
    params: Vec<String>,
    body: Expr,
    scope: Option<Rc<Scope>>,
}
pub struct Scope {
    vars: RefCell<Vec<(String, V)>>,
    parent: Option<Rc<Scope>>,
}
impl Scope {
    fn get(&self, name: &str) -> Option<V> {
        if let Some((_, v)) = self.vars.borrow().iter().rev().find(|x| x.0 == name) {
            return Some(v.clone());
        }
        self.parent.as_ref()?.get(name)
    }
}
#[derive(Clone)]
pub enum V {
    Val(Value),
    Arr(Arc<Array>),
    Ref(Area),
    Fn(Rc<Lambda>),
    Missing,
}
impl From<Value> for V {
    fn from(v: Value) -> V {
        V::Val(v)
    }
}
impl From<f64> for V {
    fn from(n: f64) -> V {
        V::Val(Value::finite(n))
    }
}
impl From<bool> for V {
    fn from(b: bool) -> V {
        V::Val(b.into())
    }
}
impl From<String> for V {
    fn from(s: String) -> V {
        V::Val(s.into())
    }
}
impl From<&str> for V {
    fn from(s: &str) -> V {
        V::Val(s.into())
    }
}
impl From<Array> for V {
    fn from(a: Array) -> V {
        V::Arr(a.into())
    }
}
impl V {
    pub fn missing(&self) -> bool {
        matches!(self, V::Missing)
    }
    pub fn is_multi(&self) -> bool {
        match self {
            V::Arr(_) => true,
            V::Ref(a) => !a.range.is_cell(),
            _ => false,
        }
    }
}

#[derive(PartialEq, Eq, Hash)]
pub enum Key {
    Num(u64),
    Text(String),
    Bool(bool),
    Blank,
}
impl Key {
    pub fn of(v: &Value) -> Option<Key> {
        Some(match v {
            Value::Num(n) => Key::Num((n + 0.).to_bits()),
            Value::Text(t) => Key::Text(t.to_lowercase()),
            Value::Bool(b) => Key::Bool(*b),
            Value::Empty => Key::Blank,
            Value::Err(_) => return None,
        })
    }
}
pub type Index = HashMap<Key, u32>;
/// The length of an indexed list, and its index once it has been searched often enough.
type Searched = (u32, Option<Rc<Index>>);
/// Results shared by many formulas while cells stay the same.
#[derive(Default)]
pub struct Cache {
    arrays: HashMap<Area, Arc<Array>>,
    /// Position of each value in long lists that are searched repeatedly.
    indexes: HashMap<(usize, bool), Searched>,
}
impl Cache {
    pub fn clear(&mut self) {
        self.arrays.clear();
        self.indexes.clear();
    }
}

/// Where a formula is being evaluated.
pub struct Cx<'a> {
    pub book: &'a Book,
    pub cache: &'a RefCell<Cache>,
    pub sheet: usize,
    pub at: Cell,
    pub now: f64,
    scope: Option<Rc<Scope>>,
    depth: &'a Slot<u32>,
}

const MAX_DEPTH: u32 = 160;

pub fn run<T>(
    book: &Book,
    cache: &RefCell<Cache>,
    sheet: usize,
    at: Cell,
    f: impl FnOnce(&Cx) -> T,
) -> T {
    let depth = Slot::new(0);
    f(&Cx {
        book,
        cache,
        sheet,
        at,
        now: now(),
        scope: None,
        depth: &depth,
    })
}

impl<'a> Cx<'a> {
    fn child(&self, scope: Option<Rc<Scope>>) -> Cx<'a> {
        Cx {
            book: self.book,
            cache: self.cache,
            sheet: self.sheet,
            at: self.at,
            now: self.now,
            scope,
            depth: self.depth,
        }
    }
    pub fn sheet_of(&self, i: usize) -> &'a Sheet {
        &self.book.sheets[i]
    }
    pub fn cell(&self, sheet: usize, r: u32, c: u32) -> Value {
        self.sheet_of(sheet).value(r, c)
    }
    /// Whole columns and rows are cut to the part any sheet uses, so ranges on two sheets still line up.
    fn fitted(&self, a: Area) -> Range {
        let mut g = a.range;
        if g.area() <= 1 << 16 {
            return g;
        }
        let used = self
            .book
            .sheets
            .iter()
            .map(|s| s.extent())
            .fold((1, 1), |a, b| (a.0.max(b.0), a.1.max(b.1)));
        g.r2 = g.r2.min(used.0.max(g.r1 + 1) - 1);
        g.c2 = g.c2.min(used.1.max(g.c1 + 1) - 1);
        g
    }
    pub fn area_array(&self, a: Area) -> Arc<Array> {
        let g = self.fitted(a);
        let s = self.sheet_of(a.sheet);
        let key = Area {
            sheet: a.sheet,
            range: g,
        };
        let share = g.area() >= 256;
        if share {
            if let Some(x) = self.cache.borrow().arrays.get(&key) {
                return x.clone();
            }
        }
        let mut data = vec![Value::Empty; g.area() as usize];
        let cols = g.cols() as usize;
        s.each_value(g, |r, c, v| {
            data[(r - g.r1) as usize * cols + (c - g.c1) as usize] = v.clone();
            true
        });
        let x = Arc::new(Array::new(g.rows(), g.cols(), data));
        if share {
            self.cache.borrow_mut().arrays.insert(key, x.clone());
        }
        x
    }
    pub fn array(&self, v: &V) -> Arc<Array> {
        match v {
            V::Arr(a) => a.clone(),
            V::Ref(a) => self.area_array(*a),
            V::Val(v) => Array::new(1, 1, vec![v.clone()]).into(),
            V::Fn(_) => Array::new(1, 1, vec![Error::Calc.into()]).into(),
            V::Missing => Array::new(1, 1, vec![Value::Empty]).into(),
        }
    }
    /// A map from value to position, once the same list has been searched before.
    pub fn index(&self, a: &Arc<Array>, back: bool) -> Option<Rc<Index>> {
        let mut c = self.cache.borrow_mut();
        // Only lists kept alive by the cache have a stable address.
        if !c.arrays.values().any(|x| Arc::ptr_eq(x, a)) {
            return None;
        }
        let e = c
            .indexes
            .entry((Arc::as_ptr(a) as usize, back))
            .or_insert((0, None));
        e.0 += 1;
        if e.0 < 2 {
            return None;
        }
        Some(
            e.1.get_or_insert_with(|| {
                let mut m = Index::with_capacity(a.data.len());
                let mut add = |i: usize, v: &Value| {
                    if let Some(k) = Key::of(v) {
                        m.entry(k).or_insert(i as u32);
                    }
                };
                if back {
                    a.data.iter().enumerate().rev().for_each(|(i, v)| add(i, v));
                } else {
                    a.data.iter().enumerate().for_each(|(i, v)| add(i, v));
                }
                Rc::new(m)
            })
            .clone(),
        )
    }
    pub fn scalar(&self, v: &V) -> Value {
        match v {
            V::Val(v) => v.clone(),
            V::Missing => Value::Empty,
            V::Arr(a) => a.data.first().cloned().unwrap_or(Value::Err(Error::Value)),
            V::Fn(_) => Error::Calc.into(),
            V::Ref(a) => {
                let g = a.range;
                if g.is_cell() {
                    self.cell(a.sheet, g.r1, g.c1)
                } else if g.c1 == g.c2 && (g.r1..=g.r2).contains(&self.at.r) {
                    self.cell(a.sheet, self.at.r, g.c1)
                } else if g.r1 == g.r2 && (g.c1..=g.c2).contains(&self.at.c) {
                    self.cell(a.sheet, g.r1, self.at.c)
                } else {
                    Error::Value.into()
                }
            }
        }
    }
    /// Applies a function to matching elements, repeating single values.
    pub fn zip(&self, args: &[V], f: impl Fn(&[Value]) -> Value) -> V {
        if !args.iter().any(V::is_multi) {
            let v: Vec<Value> = args.iter().map(|a| self.scalar(a)).collect();
            return f(&v).into();
        }
        let arrs: Vec<Arc<Array>> = args.iter().map(|a| self.array(a)).collect();
        let rows = arrs.iter().map(|a| a.rows).max().unwrap_or(1);
        let cols = arrs.iter().map(|a| a.cols).max().unwrap_or(1);
        let mut v = vec![Value::Empty; args.len()];
        Array::build(rows, cols, |r, c| {
            for (x, a) in v.iter_mut().zip(&arrs) {
                *x = a.spread(r, c);
            }
            f(&v)
        })
        .into()
    }

    pub fn eval(&self, e: &Expr) -> V {
        if self.depth.get() > MAX_DEPTH {
            return V::Val(Error::Calc.into());
        }
        self.depth.set(self.depth.get() + 1);
        let v = self.eval_in(e).unwrap_or_else(|e| V::Val(e.into()));
        self.depth.set(self.depth.get() - 1);
        v
    }
    fn eval_in(&self, e: &Expr) -> R {
        Ok(match e {
            Expr::Val(v) => V::Val(v.clone()),
            Expr::Missing => V::Missing,
            Expr::Ref(r) => {
                let sheet = match &r.sheet {
                    None => self.sheet,
                    Some(n) => self.book.find(n).ok_or(Error::Ref)?,
                };
                V::Ref(Area {
                    sheet,
                    range: r.range(),
                })
            }
            Expr::Span(a, b) => match (self.eval(a), self.eval(b)) {
                (V::Ref(a), V::Ref(b)) if a.sheet == b.sheet => V::Ref(Area {
                    sheet: a.sheet,
                    range: a.range.union(&b.range),
                }),
                (V::Val(Value::Err(e)), _) | (_, V::Val(Value::Err(e))) => return Err(e),
                _ => return Err(Error::Value),
            },
            Expr::Name { name, sheet } => self.name(name, sheet.as_deref())?,
            Expr::Table { table, spec } => {
                V::Ref(table_area(self.book, self.sheet, self.at, table, spec).ok_or(Error::Ref)?)
            }
            Expr::Spill(e) => {
                let V::Ref(a) = self.eval(e) else {
                    return Err(Error::Ref);
                };
                let at = a.range.start();
                let (rows, cols, blocked) = *self
                    .sheet_of(a.sheet)
                    .spills
                    .anchors
                    .get(&at)
                    .ok_or(Error::Ref)?;
                if blocked {
                    return Err(Error::Ref);
                }
                V::Ref(Area {
                    sheet: a.sheet,
                    range: range(at.r, at.c, at.r + rows - 1, at.c + cols - 1),
                })
            }
            Expr::One(e) => V::Val(self.scalar(&self.eval(e))),
            Expr::Percent(e) => {
                self.zip(&[self.eval(e)], |v| v[0].to_num().map(|n| n / 100.).into())
            }
            Expr::Neg(e) => self.zip(&[self.eval(e)], |v| v[0].to_num().map(|n| -n).into()),
            Expr::Plus(e) => self.zip(&[self.eval(e)], |v| v[0].to_num().into()),
            Expr::Bin(op, a, b) => {
                let (a, b, op) = (self.eval(a), self.eval(b), *op);
                if a.is_multi() || b.is_multi() {
                    return Ok(self.zip(&[a, b], |v| binary(op, &v[0], &v[1])));
                }
                binary(op, &self.scalar(&a), &self.scalar(&b)).into()
            }
            Expr::Array { rows, cols, data } => Array::new(*rows, *cols, data.to_vec()).into(),
            Expr::Call { name, func, args } => {
                let Some(f) = func else {
                    return self.call_name(name, args);
                };
                if args.len() < f.min as usize || args.len() > f.max as usize {
                    return Err(Error::Value);
                }
                match f.body {
                    Body::Lazy(b) => return b(self, args),
                    Body::Eager(_) => {
                        let v: Vec<V> = args.iter().map(|a| self.eval(a)).collect();
                        self.call(f, v)
                    }
                }
            }
            Expr::Invoke(f, args) => match self.eval(f) {
                V::Fn(f) => self.apply(&f, args.iter().map(|a| self.eval(a)).collect()),
                V::Val(Value::Err(e)) => return Err(e),
                _ => return Err(Error::Value),
            },
        })
    }
    fn name(&self, name: &str, sheet: Option<&str>) -> R {
        if sheet.is_none() {
            if let Some(v) = self
                .scope
                .as_ref()
                .and_then(|s| s.get(&name.to_uppercase()))
            {
                return Ok(v);
            }
        }
        let owner = match sheet {
            Some(s) => self.book.find(s).ok_or(Error::Ref)?,
            None => self.sheet,
        };
        let d = self
            .book
            .name(name, self.book.sheets[owner].id)
            .ok_or(Error::Name)?;
        let e = super::parse::parse(&d.text).map_err(|_| Error::Name)?;
        let mut cx = self.child(None);
        cx.sheet = d.scope.and_then(|id| self.book.by_id(id)).unwrap_or(owner);
        Ok(cx.eval(&e))
    }
    fn call_name(&self, name: &str, args: &[Expr]) -> R {
        match self.name(name, None) {
            Ok(V::Fn(f)) => Ok(self.apply(&f, args.iter().map(|a| self.eval(a)).collect())),
            _ => Err(Error::Name),
        }
    }
    pub fn call(&self, f: &Func, args: Vec<V>) -> V {
        let Body::Eager(body) = f.body else {
            return V::Val(Error::Calc.into());
        };
        let lifted = |i: usize| match f.lift {
            Lift::None => false,
            Lift::All => true,
            Lift::At(x) => x.contains(&(i as u8)),
        };
        let run = |a: &[V]| -> V {
            if !f.errors {
                for (i, x) in a.iter().enumerate() {
                    if let (V::Val(Value::Err(e)), true) = (x, lifted(i)) {
                        return V::Val((*e).into());
                    }
                }
            }
            body(self, Args(a)).unwrap_or_else(|e| V::Val(e.into()))
        };
        if f.lift == Lift::None {
            return run(&args);
        }
        if !args
            .iter()
            .enumerate()
            .any(|(i, a)| lifted(i) && a.is_multi())
        {
            let a: Vec<V> = args
                .into_iter()
                .enumerate()
                .map(|(i, a)| {
                    if lifted(i) && matches!(a, V::Ref(_)) {
                        V::Val(self.scalar(&a))
                    } else {
                        a
                    }
                })
                .collect();
            return run(&a);
        }
        let arrs: Vec<Option<Arc<Array>>> = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                (lifted(i) && !a.missing() && !matches!(a, V::Fn(_))).then(|| self.array(a))
            })
            .collect();
        let rows = arrs.iter().flatten().map(|a| a.rows).max().unwrap_or(1);
        let cols = arrs.iter().flatten().map(|a| a.cols).max().unwrap_or(1);
        let mut one = args.clone();
        Array::build(rows, cols, |r, c| {
            for (x, a) in one.iter_mut().zip(&arrs) {
                if let Some(a) = a {
                    *x = V::Val(a.spread(r, c));
                }
            }
            self.scalar(&run(&one))
        })
        .into()
    }
    pub fn apply(&self, f: &Lambda, args: Vec<V>) -> V {
        let mut args = args.into_iter();
        let vars = f
            .params
            .iter()
            .map(|p| {
                (
                    p.clone(),
                    args.next()
                        .filter(|a| !a.missing())
                        .unwrap_or(V::Val(Value::Empty)),
                )
            })
            .collect();
        self.child(Some(Rc::new(Scope {
            vars: RefCell::new(vars),
            parent: f.scope.clone(),
        })))
        .eval(&f.body)
    }
    pub fn lambda(&self, args: &[Expr]) -> R {
        let (body, params) = args.split_last().ok_or(Error::Value)?;
        let params = params
            .iter()
            .map(|p| match p {
                Expr::Name { name, .. } => Ok(name.to_uppercase()),
                _ => Err(Error::Name),
            })
            .collect::<Result<_, _>>()?;
        Ok(V::Fn(Rc::new(Lambda {
            params,
            body: body.clone(),
            scope: self.scope.clone(),
        })))
    }
    pub fn let_in(&self, args: &[Expr]) -> R {
        if args.len().is_multiple_of(2) {
            return Err(Error::Value);
        }
        let scope = Rc::new(Scope {
            vars: RefCell::new(vec![]),
            parent: self.scope.clone(),
        });
        let cx = self.child(Some(scope.clone()));
        let (last, pairs) = args.split_last().ok_or(Error::Value)?;
        for p in pairs.chunks(2) {
            let Expr::Name { name, .. } = &p[0] else {
                return Err(Error::Name);
            };
            let v = cx.eval(&p[1]);
            scope.vars.borrow_mut().push((name.to_uppercase(), v));
        }
        let v = cx.eval(last);
        // A lambda kept in its own scope would keep the scope alive for ever.
        scope
            .vars
            .borrow_mut()
            .retain(|x| !matches!(x.1, V::Fn(_)) || matches!(v, V::Fn(_)));
        Ok(v)
    }
}

pub fn binary(op: Op, a: &Value, b: &Value) -> Value {
    let math = |f: fn(f64, f64) -> Result<f64, Error>| -> Value {
        match (a.to_num(), b.to_num()) {
            (Ok(x), Ok(y)) => f(x, y).into(),
            (Err(e), _) | (_, Err(e)) => e.into(),
        }
    };
    let test = |f: fn(std::cmp::Ordering) -> bool| -> Value {
        match a.error().or(b.error()) {
            Some(e) => e.into(),
            None => f(compare(a, b)).into(),
        }
    };
    match op {
        Op::Add => math(|x, y| Ok(x + y)),
        Op::Sub => math(|x, y| Ok(x - y)),
        Op::Mul => math(|x, y| Ok(x * y)),
        Op::Div => math(|x, y| if y == 0. { Err(Error::Div0) } else { Ok(x / y) }),
        Op::Pow => math(|x, y| {
            if x == 0. && y == 0. {
                Err(Error::Num)
            } else {
                Ok(x.powf(y))
            }
        }),
        Op::Join => match a.error().or(b.error()) {
            Some(e) => e.into(),
            None => format!("{}{}", a.text(), b.text()).into(),
        },
        Op::Eq => test(|o| o.is_eq()),
        Op::Ne => test(|o| o.is_ne()),
        Op::Lt => test(|o| o.is_lt()),
        Op::Gt => test(|o| o.is_gt()),
        Op::Le => test(|o| o.is_le()),
        Op::Ge => test(|o| o.is_ge()),
    }
}

/// The arguments of a call. Missing ones read as zero, empty text or false.
#[derive(Clone, Copy)]
pub struct Args<'a>(pub &'a [V]);
#[allow(clippy::len_without_is_empty)]
impl<'a> Args<'a> {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn get(&self, i: usize) -> &'a V {
        self.0.get(i).unwrap_or(&V::Missing)
    }
    pub fn has(&self, i: usize) -> bool {
        !self.get(i).missing()
    }
    pub fn value(&self, cx: &Cx, i: usize) -> Value {
        cx.scalar(self.get(i))
    }
    pub fn num(&self, cx: &Cx, i: usize) -> Result<f64, Error> {
        match self.get(i) {
            V::Val(Value::Num(n)) => Ok(*n),
            v => cx.scalar(v).to_num(),
        }
    }
    /// A number cut to its whole part.
    pub fn int(&self, cx: &Cx, i: usize) -> Result<i64, Error> {
        let n = self.num(cx, i)?.trunc();
        if n.abs() < 9e15 {
            Ok(n as i64)
        } else {
            Err(Error::Num)
        }
    }
    pub fn num_or(&self, cx: &Cx, i: usize, d: f64) -> Result<f64, Error> {
        match self.get(i) {
            V::Missing | V::Val(Value::Empty) => Ok(d),
            _ => self.num(cx, i),
        }
    }
    pub fn text(&self, cx: &Cx, i: usize) -> Result<Arc<str>, Error> {
        match cx.scalar(self.get(i)) {
            Value::Err(e) => Err(e),
            v => Ok(v.text()),
        }
    }
    pub fn flag(&self, cx: &Cx, i: usize) -> Result<bool, Error> {
        cx.scalar(self.get(i)).to_bool()
    }
    pub fn from(&self, i: usize) -> &'a [V] {
        self.0.get(i..).unwrap_or(&[])
    }
}

/// Finds the cells of a structured reference such as `Sales[Qty]` or `[@Price]`.
pub fn table_area(book: &Book, owner: usize, at: Cell, table: &str, spec: &str) -> Option<Area> {
    let t = if table.is_empty() {
        book.table_at(book.sheets[owner].id, at.r, at.c)?
    } else {
        book.table(table)?
    };
    let sheet = book.by_id(t.sheet)?;
    let s = &book.sheets[sheet];
    let g = t.range;
    let (d1, d2) = (g.r1 + t.headers as u32, g.r2 - t.totals as u32);
    let col = |n: &str| {
        let n = n
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .replace('\'', "");
        (g.c1..=g.c2).find(|&c| eq_text(&s.value(g.r1, c).text().replace('\'', ""), n.trim()))
    };
    let inner = spec
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .unwrap_or(spec)
        .trim();
    let (mut r1, mut r2) = (d1, d2);
    let mut rows = |p: &str| -> bool {
        let (a, b) = match p.to_ascii_lowercase().as_str() {
            "#data" => (d1, d2),
            "#all" => (g.r1, g.r2),
            "#headers" => (g.r1, g.r1),
            "#totals" => (g.r2, g.r2),
            "#this row" => (at.r, at.r),
            _ => return false,
        };
        // Two parts such as [#Headers],[#Data] join.
        (r1, r2) = if (r1, r2) == (d1, d2) {
            (a, b)
        } else {
            (r1.min(a), r2.max(b))
        };
        true
    };
    let (mut c1, mut c2) = (g.c1, g.c2);
    if let Some(n) = inner.strip_prefix('@') {
        rows("#this row");
        if !n.trim().is_empty() {
            c1 = col(n)?;
            c2 = c1;
        }
    } else if inner.starts_with('[') {
        for p in inner.split(',') {
            let p = p.trim();
            let bare = p.trim_start_matches('[').trim_end_matches(']');
            if rows(bare) {
                continue;
            }
            match p.split_once("]:[") {
                Some((a, b)) => (c1, c2) = (col(a)?, col(b)?),
                None => {
                    c1 = col(p)?;
                    c2 = c1;
                }
            }
        }
    } else if !inner.is_empty() && !rows(inner) {
        c1 = col(inner)?;
        c2 = c1;
    }
    (r1 <= r2).then(|| Area {
        sheet,
        range: range(r1, c1, r2, c2),
    })
}
