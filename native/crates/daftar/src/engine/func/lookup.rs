//! Searching, references and reshaping arrays.
use super::super::eval::{Area, Args, Array, Cx, Key, R, V};
use super::super::value::*;
use super::stat::{has_wildcard, lower, wildcard};
use super::{errors, functions, Func, Lift, Lift::All, Lift::None as Whole};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

fn area(v: &V) -> Result<Area, Error> {
    match v {
        V::Ref(a) => Ok(*a),
        V::Val(Value::Err(e)) => Err(*e),
        _ => Err(Error::Value),
    }
}
/// A list to search. Ranges stop at the last used cell.
fn list(cx: &Cx, v: &V) -> Arc<Array> {
    match v {
        V::Ref(a) => cx.area_array(Area {
            sheet: a.sheet,
            range: cx
                .sheet_of(a.sheet)
                .clamp(a.range)
                .unwrap_or(a.range.start().into()),
        }),
        v => cx.array(v),
    }
}
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Text(a), Value::Text(b)) => eq_text(a, b),
        _ => a == b,
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Exact,
    Smaller,
    Larger,
    Wild,
}
fn find(cx: &Cx, a: &Arc<Array>, v: &Value, mode: Mode, back: bool) -> Option<usize> {
    let n = a.data.len();
    if mode == Mode::Exact && n >= 256 {
        if let Some(ix) = cx.index(a, back) {
            return ix.get(&Key::of(v)?).map(|i| *i as usize);
        }
    }
    let at = |k: usize| if back { n - 1 - k } else { k };
    match mode {
        Mode::Exact | Mode::Wild => {
            let p = match v {
                Value::Text(t) if mode == Mode::Wild => Some(lower(t)),
                _ => None,
            };
            (0..n).map(at).find(|&i| match (&p, &a.data[i]) {
                (Some(p), Value::Text(t)) => wildcard(p, &lower(t)),
                (Some(_), _) => false,
                (None, x) => same(x, v),
            })
        }
        _ => {
            let want = if mode == Mode::Smaller {
                Ordering::Less
            } else {
                Ordering::Greater
            };
            let mut best: Option<usize> = None;
            for i in (0..n).map(at) {
                let x = &a.data[i];
                if !x.same_type(v) {
                    continue;
                }
                let o = compare(x, v);
                if o.is_eq() {
                    return Some(i);
                }
                if o == want && best.is_none_or(|b| compare(x, &a.data[b]) == want.reverse()) {
                    best = Some(i);
                }
            }
            best
        }
    }
}
/// The last value not above `v` in sorted data.
fn sorted(data: &[Value], v: &Value) -> Option<usize> {
    let scan = || {
        data.iter()
            .rposition(|x| x.same_type(v) && compare(x, v).is_le())
    };
    let (mut lo, mut hi) = (0usize, data.len());
    let mut best = None;
    while lo < hi {
        let m = (lo + hi - 1) / 2;
        if !data[m].same_type(v) {
            return scan();
        }
        if compare(&data[m], v).is_le() {
            best = Some(m);
            lo = m + 1;
        } else {
            hi = m;
        }
    }
    best
}
fn exact_mode(v: &Value) -> Mode {
    match v {
        Value::Text(t) if has_wildcard(t) => Mode::Wild,
        _ => Mode::Exact,
    }
}
fn table(cx: &Cx, a: Args, across: bool) -> R {
    let v = a.value(cx, 0);
    let k = a.num(cx, 2)?.trunc();
    let t = match a.get(1) {
        V::Ref(r) => {
            let used = cx.sheet_of(r.sheet).extent();
            let mut g = r.range;
            if across {
                g.c2 = g.c2.min(used.1.max(g.c1 + 1) - 1);
            } else {
                g.r2 = g.r2.min(used.0.max(g.r1 + 1) - 1);
            }
            V::Ref(Area {
                sheet: r.sheet,
                range: g,
            })
        }
        V::Arr(_) => a.get(1).clone(),
        _ => return Err(Error::Value),
    };
    let (rows, cols) = match &t {
        V::Ref(r) => (r.range.rows(), r.range.cols()),
        V::Arr(x) => (x.rows, x.cols),
        _ => return Err(Error::Value),
    };
    if k < 1. || k > if across { rows } else { cols } as f64 {
        return Err(if k < 1. { Error::Value } else { Error::Ref });
    }
    let k = k as u32 - 1;
    // Only the key line is read, not the whole table.
    let keys = match &t {
        V::Ref(r) => {
            let g = r.range;
            cx.area_array(Area {
                sheet: r.sheet,
                range: if across {
                    range(g.r1, g.c1, g.r1, g.c2)
                } else {
                    range(g.r1, g.c1, g.r2, g.c1)
                },
            })
        }
        t => {
            let x = cx.array(t);
            Arc::new(if across {
                Array::build(1, cols, |_, c| x.get(0, c).clone())
            } else {
                Array::build(rows, 1, |r, _| x.get(r, 0).clone())
            })
        }
    };
    let i = if !a.has(3) || a.flag(cx, 3)? {
        sorted(&keys.data, &v)
    } else {
        find(cx, &keys, &v, exact_mode(&v), false)
    }
    .ok_or(Error::Na)? as u32;
    let (r, c) = if across { (k, i) } else { (i, k) };
    Ok(match &t {
        V::Ref(x) => cx.cell(x.sheet, x.range.r1 + r, x.range.c1 + c),
        t => cx.array(t).get(r, c).clone(),
    }
    .into())
}
fn count(a: Args, cx: &Cx, i: usize, d: u32) -> Result<i64, Error> {
    if a.has(i) {
        a.int(cx, i)
    } else {
        Ok(d as i64)
    }
}
fn pick(cx: &Cx, a: Args, rows: bool) -> R {
    let x = cx.array(a.get(0));
    let n = if rows { x.rows } else { x.cols } as i64;
    let mut at = vec![];
    for v in a.from(1) {
        for k in &cx.array(v).data {
            let k = k.to_num()?.trunc() as i64;
            if k == 0 || k.abs() > n {
                return Err(Error::Value);
            }
            at.push(if k > 0 { k - 1 } else { n + k } as u32);
        }
    }
    let m = at.len() as u32;
    Ok(if rows {
        Array::build(m, x.cols, |r, c| x.get(at[r as usize], c).clone())
    } else {
        Array::build(x.rows, m, |r, c| x.get(r, at[c as usize]).clone())
    }
    .into())
}
/// Rebuilds an array from chosen rows, or columns.
fn take_lines(x: &Array, at: &[u32], cols: bool) -> V {
    let n = at.len() as u32;
    if cols {
        Array::build(x.rows, n, |r, c| x.get(r, at[c as usize]).clone())
    } else {
        Array::build(n, x.cols, |r, c| x.get(at[r as usize], c).clone())
    }
    .into()
}
fn flat(cx: &Cx, a: Args) -> Result<Vec<Value>, Error> {
    let x = cx.array(a.get(0));
    let skip = a.int(cx, 1)?;
    let keep =
        |v: &&Value| !((skip & 1 == 1 && v.is_empty()) || (skip & 2 == 2 && v.error().is_some()));
    Ok(if a.flag(cx, 2)? {
        (0..x.cols)
            .flat_map(|c| (0..x.rows).map(move |r| (r, c)))
            .map(|(r, c)| x.get(r, c))
            .filter(keep)
            .cloned()
            .collect()
    } else {
        x.data.iter().filter(keep).cloned().collect()
    })
}
fn wrap(cx: &Cx, a: Args, rows: bool) -> R {
    let x = cx.array(a.get(0));
    let n = a.int(cx, 1)?;
    if !(1..=MAX_ROWS as i64).contains(&n) {
        return Err(Error::Num);
    }
    let pad = if a.has(2) {
        a.value(cx, 2)
    } else {
        Error::Na.into()
    };
    let n = n as u32;
    let m = (x.data.len() as u32).div_ceil(n);
    let at = |i: u32| {
        x.data
            .get(i as usize)
            .cloned()
            .unwrap_or_else(|| pad.clone())
    };
    Ok(if rows {
        Array::build(m, n, |r, c| at(r * n + c))
    } else {
        Array::build(n, m, |r, c| at(c * n + r))
    }
    .into())
}
fn stack(cx: &Cx, a: Args, down: bool) -> R {
    let v: Vec<_> = a.0.iter().map(|x| cx.array(x)).collect();
    let along: Vec<u32> = v
        .iter()
        .map(|x| if down { x.rows } else { x.cols })
        .collect();
    let across = v
        .iter()
        .map(|x| if down { x.cols } else { x.rows })
        .max()
        .unwrap_or(1);
    let total: u32 = along.iter().sum();
    let mut place = Vec::with_capacity(total as usize);
    for (i, n) in along.iter().enumerate() {
        place.extend((0..*n).map(|k| (i, k)));
    }
    let get = |p: u32, q: u32| {
        let (i, k) = place[p as usize];
        let x = &v[i];
        let (r, c) = if down { (k, q) } else { (q, k) };
        if r < x.rows && c < x.cols {
            x.get(r, c).clone()
        } else {
            Error::Na.into()
        }
    };
    Ok(if down {
        Array::build(total, across, get)
    } else {
        Array::build(across, total, |r, c| get(c, r))
    }
    .into())
}

/// These must see errors: MATCH reports them and the others do not need a value.
pub const ERRORS: &[Func] = &[errors("MATCH", 2, 3, Lift::At(&[0]), |c, a| {
    let v = a.value(c, 0);
    if let Some(e) = v.error() {
        return Err(e);
    }
    let x = list(c, a.get(1));
    if x.rows > 1 && x.cols > 1 {
        return Err(Error::Na);
    }
    let t = if a.has(2) { a.num(c, 2)? } else { 1. };
    let i = if t == 0. {
        find(c, &x, &v, exact_mode(&v), false)
    } else if t > 0. {
        sorted(&x.data, &v)
    } else {
        find(c, &x, &v, Mode::Larger, false)
    };
    i.map(|i| (i as f64 + 1.).into()).ok_or(Error::Na)
})];

const FIRST: Lift = Lift::At(&[0]);
const KEYED: Lift = Lift::At(&[0, 2, 3]);

functions! {
    "XMATCH" (2, 4) FIRST => |c, a| {
        let mode = mode(a, c, 2)?;
        find(c, &list(c, a.get(1)), &a.value(c, 0), mode, a.num_or(c, 3, 1.)? < 0.).map(|i| (i as f64 + 1.).into()).ok_or(Error::Na)
    };
    "VLOOKUP" (3, 4) KEYED => |c, a| table(c, a, false);
    "HLOOKUP" (3, 4) KEYED => |c, a| table(c, a, true);
    "LOOKUP" (2, 3) FIRST => |c, a| {
        let x = list(c, a.get(1));
        let y = if a.has(2) { list(c, a.get(2)) } else { x.clone() };
        let i = sorted(&x.data, &a.value(c, 0)).ok_or(Error::Na)?;
        y.data.get(i).cloned().map(V::Val).ok_or(Error::Na)
    };
    "XLOOKUP" (3, 6) FIRST => |c, a| {
        let x = list(c, a.get(1));
        if x.rows > 1 && x.cols > 1 { return Err(Error::Value); }
        let mode = mode(a, c, 4)?;
        let Some(i) = find(c, &x, &a.value(c, 0), mode, a.num_or(c, 5, 1.)? < 0.) else {
            return if a.has(3) { Ok(a.get(3).clone()) } else { Err(Error::Na) };
        };
        let i = i as u32;
        let shape = |v: &V| match v { V::Ref(r) => (r.range.rows(), r.range.cols()), v => { let x = c.array(v); (x.rows, x.cols) } };
        let ((lr, lc), (rr, rc)) = (shape(a.get(1)), shape(a.get(2)));
        let g = if lc == 1 && rr == lr { range(i, 0, i, rc - 1) } else if lr == 1 && rc == lc { range(0, i, rr - 1, i) } else { return Err(Error::Value) };
        Ok(match a.get(2) {
            V::Ref(r) => V::Ref(Area { sheet: r.sheet, range: range(r.range.r1 + g.r1, r.range.c1 + g.c1, r.range.r1 + g.r2, r.range.c1 + g.c2) }),
            v => { let y = c.array(v); Array::build(g.rows(), g.cols(), |r, k| y.get(g.r1 + r, g.c1 + k).clone()).into() }
        })
    };
    "INDEX" (2, 4) Whole => |c, a| {
        let (mut r, mut k) = (a.int(c, 1)?, a.int(c, 2)?);
        let (rows, cols) = match a.get(0) { V::Ref(x) => (x.range.rows(), x.range.cols()), v => { let x = c.array(v); (x.rows, x.cols) } };
        if rows == 1 && k == 0 && r > 0 && cols > 1 { (r, k) = (0, r); }
        if r < 0 || k < 0 || r > rows as i64 || k > cols as i64 { return Err(Error::Ref); }
        let span = |n: i64, all: u32| if n == 0 { (0, all - 1) } else { (n as u32 - 1, n as u32 - 1) };
        let ((r1, r2), (c1, c2)) = (span(r, rows), span(k, cols));
        Ok(match a.get(0) {
            V::Ref(x) => V::Ref(Area { sheet: x.sheet, range: range(x.range.r1 + r1, x.range.c1 + c1, x.range.r1 + r2, x.range.c1 + c2) }),
            v => { let x = c.array(v); Array::build(r2 - r1 + 1, c2 - c1 + 1, |i, j| x.get(r1 + i, c1 + j).clone()).into() }
        })
    };
    "ROW" (0, 1) Whole => |c, a| {
        if !a.has(0) { return Ok((c.at.r as f64 + 1.).into()); }
        let g = area(a.get(0))?.range;
        if g.rows() == 1 { return Ok((g.r1 as f64 + 1.).into()); }
        Ok(Array::build(g.rows(), 1, |r, _| Value::Num((g.r1 + r) as f64 + 1.)).into())
    };
    "COLUMN" (0, 1) Whole => |c, a| {
        if !a.has(0) { return Ok((c.at.c as f64 + 1.).into()); }
        let g = area(a.get(0))?.range;
        if g.cols() == 1 { return Ok((g.c1 as f64 + 1.).into()); }
        Ok(Array::build(1, g.cols(), |_, k| Value::Num((g.c1 + k) as f64 + 1.)).into())
    };
    "ROWS" (1, 1) Whole => |_, a| Ok(match a.get(0) { V::Ref(x) => x.range.rows() as f64, V::Arr(x) => x.rows as f64, V::Val(Value::Err(e)) => return Err(*e), _ => 1. }.into());
    "COLUMNS" (1, 1) Whole => |_, a| Ok(match a.get(0) { V::Ref(x) => x.range.cols() as f64, V::Arr(x) => x.cols as f64, V::Val(Value::Err(e)) => return Err(*e), _ => 1. }.into());
    "AREAS" (1, 1) Whole => |_, _| Ok(1f64.into());
    "ADDRESS" (2, 5) All => |c, a| {
        let (r, k, m) = (a.int(c, 0)?, a.int(c, 1)?, a.num_or(c, 2, 1.)?);
        if !(1..=MAX_ROWS as i64).contains(&r) || !(1..=MAX_COLS as i64).contains(&k) { return Err(Error::Value); }
        let s = if a.num_or(c, 3, 1.)? == 0. {
            let part = |l: char, n: i64, fixed: bool| if fixed { format!("{l}{n}") } else { format!("{l}[{n}]") };
            format!("{}{}", part('R', r, m <= 2.), part('C', k, m == 1. || m == 3.))
        } else {
            format!("{}{}{}{r}", if m == 1. || m == 3. { "$" } else { "" }, col_name(k as u32 - 1), if m <= 2. { "$" } else { "" })
        };
        Ok(if a.has(4) { format!("{}!{s}", quote_sheet(&a.text(c, 4)?)) } else { s }.into())
    };
    "INDIRECT" (1, 2) FIRST => |c, a| {
        let t = a.text(c, 0)?;
        match super::super::parse::parse(t.trim()).map_err(|_| Error::Ref)? {
            e @ (super::super::parse::Expr::Ref(_) | super::super::parse::Expr::Name { .. } | super::super::parse::Expr::Table { .. }) => match c.eval(&e) {
                v @ V::Ref(_) => Ok(v),
                _ => Err(Error::Ref),
            },
            _ => Err(Error::Ref),
        }
    };
    "OFFSET" (3, 5) Whole => |c, a| {
        let x = area(a.get(0))?;
        let g = x.range;
        let (r, k) = (g.r1 as i64 + a.int(c, 1)?, g.c1 as i64 + a.int(c, 2)?);
        let (h, w) = (count(a, c, 3, g.rows())?, count(a, c, 4, g.cols())?);
        // Negative sizes extend up and to the left.
        let (r, h) = if h < 0 { (r + h + 1, -h) } else { (r, h) };
        let (k, w) = if w < 0 { (k + w + 1, -w) } else { (k, w) };
        if h == 0 || w == 0 || r < 0 || k < 0 || r + h > MAX_ROWS as i64 || k + w > MAX_COLS as i64 { return Err(Error::Ref); }
        Ok(V::Ref(Area { sheet: x.sheet, range: range(r as u32, k as u32, (r + h - 1) as u32, (k + w - 1) as u32) }))
    };
    "ISREF" (1, 1) Whole => |_, a| Ok(matches!(a.get(0), V::Ref(_)).into());
    "ISFORMULA" (1, 1) Whole => |c, a| { let x = area(a.get(0))?; Ok(c.sheet_of(x.sheet).formula(x.range.r1, x.range.c1).is_some().into()) };
    "FORMULATEXT" (1, 1) Whole => |c, a| {
        let x = area(a.get(0)).map_err(|_| Error::Na)?;
        c.sheet_of(x.sheet).formula(x.range.r1, x.range.c1).map(|f| format!("={}", f.text).into()).ok_or(Error::Na)
    };
    "SHEET" (0, 1) Whole => |c, a| Ok((match a.get(0) {
        V::Missing => c.sheet,
        V::Ref(x) => x.sheet,
        v => c.book.find(&c.scalar(v).text()).ok_or(Error::Na)?,
    } as f64 + 1.).into());
    "SHEETS" (0, 1) Whole => |c, _| Ok((c.book.sheets.len() as f64).into());
    "HYPERLINK" (1, 2) All => |_, a| Ok(a.get(if a.has(1) { 1 } else { 0 }).clone());
    "CELL" (1, 2) Whole => |c, a| {
        let x = match a.get(1) { V::Missing => Area { sheet: c.sheet, range: c.at.into() }, v => area(v)? };
        let (r, k) = (x.range.r1, x.range.c1);
        let v = c.cell(x.sheet, r, k);
        Ok(match a.text(c, 0)?.to_lowercase().as_str() {
            "row" => (r as f64 + 1.).into(),
            "col" => (k as f64 + 1.).into(),
            "address" => format!("${}${}", col_name(k), r + 1).into(),
            "contents" => v.into(),
            "type" => match v { Value::Empty => "b", Value::Text(_) => "l", _ => "v" }.into(),
            "filename" => c.sheet_of(x.sheet).name.to_string().into(),
            "width" => ((c.sheet_of(x.sheet).widths.get(k) / 7.).round() as f64).into(),
            "format" => c.book.style_at(c.sheet_of(x.sheet), r, k).code().into(),
            _ => return Err(Error::Value),
        })
    };

    "TRANSPOSE" (1, 1) Whole => |c, a| { let x = c.array(a.get(0)); Ok(Array::build(x.cols, x.rows, |r, k| x.get(k, r).clone()).into()) };
    "UNIQUE" (1, 3) Whole => |c, a| {
        let (x, cols, once) = (list(c, a.get(0)), a.flag(c, 1)?, a.flag(c, 2)?);
        let (n, m) = if cols { (x.cols, x.rows) } else { (x.rows, x.cols) };
        let mut seen: HashMap<Vec<Option<Key>>, (u32, u32)> = HashMap::new();
        for i in 0..n {
            let k = (0..m).map(|j| Key::of(if cols { x.get(j, i) } else { x.get(i, j) })).collect();
            seen.entry(k).or_insert((i, 0)).1 += 1;
        }
        let mut at: Vec<u32> = seen.into_values().filter(|e| !once || e.1 == 1).map(|e| e.0).collect();
        at.sort_unstable();
        if at.is_empty() { return Err(Error::Calc); }
        Ok(take_lines(&x, &at, cols))
    };
    "SORT" (1, 4) Whole => |c, a| {
        let (x, cols) = (list(c, a.get(0)), a.flag(c, 3)?);
        let nums = |i: usize| -> Result<Vec<f64>, Error> { if a.has(i) { c.array(a.get(i)).data.iter().map(Value::to_num).collect() } else { Ok(vec![1.]) } };
        let (by, order) = (nums(1)?, nums(2)?);
        let (n, m) = if cols { (x.cols, x.rows) } else { (x.rows, x.cols) };
        if by.iter().any(|k| *k < 1. || *k > m as f64) || order.iter().any(|o| o.abs() != 1.) { return Err(Error::Value); }
        let mut at: Vec<u32> = (0..n).collect();
        let get = |i: u32, k: f64| { let k = k as u32 - 1; if cols { x.get(k, i) } else { x.get(i, k) } };
        at.sort_by(|p, q| by.iter().enumerate().map(|(i, k)| line_order(get(*p, *k), get(*q, *k), *order.get(i).unwrap_or(&order[0]) < 0.)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
        Ok(take_lines(&x, &at, cols))
    };
    "SORTBY" (2, 255) Whole => |c, a| {
        let x = c.array(a.get(0));
        let mut keys = vec![];
        for p in a.from(1).chunks(2) {
            let k = c.array(&p[0]);
            if k.data.len() != x.rows as usize { return Err(Error::Value); }
            let down = match p.get(1) { Some(o) if !o.missing() => c.scalar(o).to_num()? < 0., _ => false };
            keys.push((k, down));
        }
        let mut at: Vec<u32> = (0..x.rows).collect();
        at.sort_by(|p, q| keys.iter().map(|(k, d)| line_order(&k.data[*p as usize], &k.data[*q as usize], *d)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
        Ok(take_lines(&x, &at, false))
    };
    "FILTER" (2, 3) Whole => |c, a| {
        let (x, k) = (c.array(a.get(0)), c.array(a.get(1)));
        let rows = k.rows == x.rows && (k.cols == 1 || k.cols != x.cols);
        if !rows && !(k.rows == 1 && k.cols == x.cols) { return Err(Error::Value); }
        let mut at = vec![];
        for (i, v) in k.data.iter().enumerate() { if v.to_bool()? { at.push(i as u32); } }
        if at.is_empty() { return if a.has(2) { Ok(a.get(2).clone()) } else { Err(Error::Calc) }; }
        if at.iter().any(|i| *i >= if rows { x.rows } else { x.cols }) { return Err(Error::Value); }
        Ok(take_lines(&x, &at, !rows))
    };
    "TAKE" (2, 3) Whole => |c, a| {
        let x = c.array(a.get(0));
        let (r, k) = (count(a, c, 1, x.rows)?, count(a, c, 2, x.cols)?);
        let part = |n: i64, all: u32| { let m = n.unsigned_abs().min(all as u64) as u32; (if n < 0 { all - m } else { 0 }, m) };
        let ((r0, h), (c0, w)) = (part(r, x.rows), part(k, x.cols));
        if h == 0 || w == 0 { return Err(Error::Calc); }
        Ok(Array::build(h, w, |i, j| x.get(r0 + i, c0 + j).clone()).into())
    };
    "DROP" (2, 3) Whole => |c, a| {
        let x = c.array(a.get(0));
        let part = |n: i64, all: u32| { let m = n.unsigned_abs().min(all as u64) as u32; (if n < 0 { 0 } else { m }, all - m) };
        let ((r0, h), (c0, w)) = (part(a.int(c, 1)?, x.rows), part(a.int(c, 2)?, x.cols));
        if h == 0 || w == 0 { return Err(Error::Calc); }
        Ok(Array::build(h, w, |i, j| x.get(r0 + i, c0 + j).clone()).into())
    };
    "VSTACK" (1, 254) Whole => |c, a| stack(c, a, true);
    "HSTACK" (1, 254) Whole => |c, a| stack(c, a, false);
    "TOCOL" (1, 3) Whole => |c, a| { let v = flat(c, a)?; if v.is_empty() { return Err(Error::Calc); } Ok(Array::column(v).into()) };
    "TOROW" (1, 3) Whole => |c, a| { let v = flat(c, a)?; if v.is_empty() { return Err(Error::Calc); } Ok(Array::row(v).into()) };
    "FLATTEN" (1, 255) Whole => |c, a| { let v: Vec<Value> = super::stat::values(c, a.0).into_iter().filter(|v| !v.is_empty()).collect(); if v.is_empty() { return Err(Error::Calc); } Ok(Array::column(v).into()) };
    "CHOOSECOLS" (2, 255) Whole => |c, a| pick(c, a, false);
    "CHOOSEROWS" (2, 255) Whole => |c, a| pick(c, a, true);
    "EXPAND" (2, 4) Whole => |c, a| {
        let x = c.array(a.get(0));
        let (r, k) = (count(a, c, 1, x.rows)?, count(a, c, 2, x.cols)?);
        if r < x.rows as i64 || k < x.cols as i64 || r.saturating_mul(k) > 5_000_000 { return Err(Error::Value); }
        let pad = if a.has(3) { a.value(c, 3) } else { Error::Na.into() };
        Ok(Array::build(r as u32, k as u32, |i, j| if i < x.rows && j < x.cols { x.get(i, j).clone() } else { pad.clone() }).into())
    };
    "WRAPROWS" (2, 3) Whole => |c, a| wrap(c, a, true);
    "WRAPCOLS" (2, 3) Whole => |c, a| wrap(c, a, false);
}
fn mode(a: Args, cx: &Cx, i: usize) -> Result<Mode, Error> {
    Ok(match a.num_or(cx, i, 0.)?.trunc() as i64 {
        0 => Mode::Exact,
        -1 => Mode::Smaller,
        1 => Mode::Larger,
        2 => Mode::Wild,
        _ => return Err(Error::Value),
    })
}
/// Sort order of two values, with blanks last in both directions.
pub fn line_order(a: &Value, b: &Value, down: bool) -> Ordering {
    match (a.is_blank(), b.is_blank()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ if down => compare(b, a),
        _ => compare(a, b),
    }
}
