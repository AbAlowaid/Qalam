//! Counting, averages, ranking, regression and distributions, with the helpers other libraries use to read ranges.
use super::super::eval::{Area, Args, Array, Cx, R, V};
use super::super::value::*;
use super::{functions, Lift::All, Lift::None as Whole};
use std::collections::HashMap;
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq)]
pub enum Take {
    Numbers,
    /// Ignores blank direct arguments, as MAX and MIN do.
    SkipBlank,
    /// Text counts as zero and TRUE as one.
    All,
}
/// Feeds numbers the way SUM does: inside ranges only numbers count, while direct text must be numeric.
pub fn each_number(cx: &Cx, args: &[V], take: Take, mut f: impl FnMut(f64)) -> Result<(), Error> {
    let mut one = |v: &Value| -> Result<(), Error> {
        match v {
            Value::Num(n) => f(*n),
            Value::Err(e) => return Err(*e),
            Value::Bool(b) if take == Take::All => f(*b as u8 as f64),
            Value::Text(_) if take == Take::All => f(0.),
            _ => {}
        }
        Ok(())
    };
    let mut direct = vec![];
    for a in args {
        match a {
            V::Missing => {}
            V::Ref(a) => {
                let mut bad = Ok(());
                cx.sheet_of(a.sheet).each_value(a.range, |_, _, v| {
                    bad = one(v);
                    bad.is_ok()
                });
                bad?;
            }
            V::Arr(a) => a.data.iter().try_for_each(&mut one)?,
            V::Val(Value::Empty) if take == Take::SkipBlank => {}
            V::Val(v) => direct.push(v.to_num()?),
            V::Fn(_) => return Err(Error::Calc),
        }
    }
    direct.into_iter().for_each(f);
    Ok(())
}
pub fn collect(cx: &Cx, args: &[V], take: Take) -> Result<Vec<f64>, Error> {
    let mut v = vec![];
    each_number(cx, args, take, |n| v.push(n))?;
    Ok(v)
}
/// Every value in reading order. Ranges stop at the last used cell.
pub fn values(cx: &Cx, args: &[V]) -> Vec<Value> {
    let mut out = vec![];
    for a in args {
        match a {
            V::Missing => {}
            V::Ref(a) => {
                if let Some(g) = cx.sheet_of(a.sheet).clamp(a.range) {
                    out.extend(
                        cx.area_array(Area {
                            sheet: a.sheet,
                            range: g,
                        })
                        .data
                        .iter()
                        .cloned(),
                    );
                }
            }
            v => out.extend(cx.array(v).data.iter().cloned()),
        }
    }
    out
}
/// Only the numbers of one argument, in reading order.
pub fn numbers(cx: &Cx, a: &V) -> Vec<f64> {
    cx.array(a).data.iter().filter_map(Value::num).collect()
}
fn sorted(cx: &Cx, a: &V) -> Vec<f64> {
    let mut v = numbers(cx, a);
    v.sort_by(f64::total_cmp);
    v
}

// ---- criteria --------------------------------------------------------------------------------------------

/// Matches text with `*` and `?`, where `~` makes the next character plain. Both sides must be lowercase.
pub fn wildcard(p: &[char], t: &[char]) -> bool {
    let (mut i, mut j, mut star, mut mark) = (0, 0, usize::MAX, 0);
    while j < t.len() {
        let (lit, len) = match p.get(i) {
            Some('~') if i + 1 < p.len() => (p.get(i + 1), 2),
            x => (x, 1),
        };
        if len == 1 && lit == Some(&'*') {
            star = i;
            mark = j;
            i += 1;
        } else if (len == 1 && lit == Some(&'?')) || lit == Some(&t[j]) {
            i += len;
            j += 1;
        } else if star != usize::MAX {
            i = star + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    p[i.min(p.len())..].iter().all(|c| *c == '*')
}
pub fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?', '~'])
}
pub fn lower(s: &str) -> Vec<char> {
    s.to_lowercase().chars().collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Rel {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}
pub struct Criteria {
    rel: Rel,
    rhs: Value,
    pattern: Option<Vec<char>>,
}
impl Criteria {
    pub fn new(v: &Value) -> Criteria {
        let Value::Text(t) = v else {
            return Criteria {
                rel: Rel::Eq,
                rhs: v.clone(),
                pattern: None,
            };
        };
        let ops = [
            ("<=", Rel::Le),
            (">=", Rel::Ge),
            ("<>", Rel::Ne),
            ("=", Rel::Eq),
            ("<", Rel::Lt),
            (">", Rel::Gt),
        ];
        let (rel, rest) = ops
            .iter()
            .find_map(|(o, r)| t.strip_prefix(o).map(|x| (*r, x)))
            .unwrap_or((Rel::Eq, t));
        let s = rest.trim();
        let rhs = if let Some(n) = parse_number(s) {
            Value::Num(n)
        } else if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") {
            Value::Bool(s.eq_ignore_ascii_case("true"))
        } else if let Some(d) = s
            .contains(['/', '-', ':'])
            .then(|| parse_date(s, false))
            .flatten()
        {
            Value::Num(d)
        } else {
            match Error::parse(s) {
                Some(e) => Value::Err(e),
                None => rest.into(),
            }
        };
        let pattern = match &rhs {
            Value::Text(t) if has_wildcard(t) && matches!(rel, Rel::Eq | Rel::Ne) => Some(lower(t)),
            _ => None,
        };
        Criteria { rel, rhs, pattern }
    }
    pub fn test(&self, v: &Value) -> bool {
        let eq = match self.rel {
            Rel::Eq => true,
            Rel::Ne => false,
            rel => {
                let same = v.same_type(&self.rhs) && !v.is_empty();
                let o = compare(v, &self.rhs);
                return same
                    && match rel {
                        Rel::Lt => o.is_lt(),
                        Rel::Gt => o.is_gt(),
                        Rel::Le => o.is_le(),
                        _ => o.is_ge(),
                    };
            }
        };
        eq == match (&self.rhs, v) {
            (Value::Text(t), v) if t.is_empty() => v.is_blank(),
            (Value::Text(t), Value::Text(s)) => match &self.pattern {
                Some(p) => wildcard(p, &lower(s)),
                None => eq_text(t, s),
            },
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Err(a), Value::Err(b)) => a == b,
            (Value::Empty, Value::Empty) => true,
            // A blank criterion counts zeros, as Excel does.
            (Value::Empty, Value::Num(n)) => *n == 0.,
            _ => false,
        }
    }
}
pub struct Matches {
    /// Positions in reading order inside the used part of the first range.
    pub at: Vec<usize>,
    pub rows: u32,
    pub cols: u32,
    /// Cells beyond the used part, for conditions that match blanks.
    pub beyond: u64,
}
/// Finds the positions that meet every pair of range and criterion.
pub fn matching(cx: &Cx, pairs: &[V]) -> Result<Matches, Error> {
    if !pairs.len().is_multiple_of(2) {
        return Err(Error::Value);
    }
    let shape = |v: &V| match v {
        V::Ref(a) => Ok((a.range.rows(), a.range.cols())),
        V::Arr(a) => Ok((a.rows, a.cols)),
        _ => Err(Error::Value),
    };
    let full = shape(&pairs[0])?;
    let (mut rows, mut cols) = (0, 0);
    for p in pairs.chunks(2) {
        if shape(&p[0])? != full {
            return Err(Error::Value);
        }
        // Reading further than the last used cell of every range is pointless.
        let used = match &p[0] {
            V::Ref(a) => cx
                .sheet_of(a.sheet)
                .clamp(a.range)
                .map_or((1, 1), |g| (g.r2 - a.range.r1 + 1, g.c2 - a.range.c1 + 1)),
            _ => full,
        };
        (rows, cols) = (used.0.max(rows), used.1.max(cols));
    }
    let tests: Vec<(std::sync::Arc<Array>, Criteria)> = pairs
        .chunks(2)
        .map(|p| {
            let a = match &p[0] {
                V::Ref(a) => cx.area_array(Area {
                    sheet: a.sheet,
                    range: range(
                        a.range.r1,
                        a.range.c1,
                        a.range.r1 + rows - 1,
                        a.range.c1 + cols - 1,
                    ),
                }),
                v => cx.array(v),
            };
            let crit = match &p[1] {
                V::Arr(a) => a.data.first().cloned().unwrap_or_default(),
                v => cx.scalar(v),
            };
            (a, Criteria::new(&crit))
        })
        .collect();
    let n = rows as usize * cols as usize;
    let at = (0..n)
        .filter(|&i| {
            tests
                .iter()
                .all(|(a, t)| a.data.get(i).is_some_and(|v| t.test(v)))
        })
        .collect();
    let blank = tests.iter().all(|(_, t)| t.test(&Value::Empty));
    let beyond = if blank {
        full.0 as u64 * full.1 as u64 - n as u64
    } else {
        0
    };
    Ok(Matches {
        at,
        rows,
        cols,
        beyond,
    })
}

// ---- totals of visible rows --------------------------------------------------------------------------------

pub fn visible(cx: &Cx, args: &[V], hidden: bool, errors: bool) -> Vec<V> {
    args.iter()
        .map(|a| {
            let mut out = vec![];
            match a {
                V::Ref(a) => {
                    let s = cx.sheet_of(a.sheet);
                    s.each_value(a.range, |r, c, v| {
                        let h = s.heights.full(r);
                        // Other subtotals inside the range are not counted twice.
                        let nested = s.formula(r, c).is_some_and(|f| f.parsed().totals);
                        if !(h.filtered
                            || (hidden && h.hidden)
                            || nested
                            || (errors && v.error().is_some()))
                        {
                            out.push(v.clone());
                        }
                        true
                    });
                }
                V::Arr(a) => out.extend(
                    a.data
                        .iter()
                        .filter(|v| !v.is_empty() && !(errors && v.error().is_some()))
                        .cloned(),
                ),
                v => return v.clone(),
            }
            V::from(Array::column(out))
        })
        .collect()
}
pub fn subtotal(cx: &Cx, f: i64, args: &[V]) -> R {
    let name = match f {
        1 => "AVERAGE",
        2 => "COUNT",
        3 => "COUNTA",
        4 => "MAX",
        5 => "MIN",
        6 => "PRODUCT",
        7 => "STDEV.S",
        8 => "STDEV.P",
        9 => "SUM",
        10 => "VAR.S",
        11 => "VAR.P",
        12 => "MEDIAN",
        13 => "MODE.SNGL",
        14 => "LARGE",
        15 => "SMALL",
        16 => "PERCENTILE.INC",
        17 => "QUARTILE.INC",
        18 => "PERCENTILE.EXC",
        19 => "QUARTILE.EXC",
        _ => return Err(Error::Value),
    };
    Ok(cx.call(super::find(name).ok_or(Error::Name)?, args.to_vec()))
}

// ---- statistics ---------------------------------------------------------------------------------------------

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}
fn var(v: &[f64], less: f64) -> f64 {
    let m = mean(v);
    v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() as f64 - less)
}
fn stat(cx: &Cx, a: Args, min: usize, f: fn(&[f64]) -> f64) -> R {
    let v = collect(cx, a.0, Take::Numbers)?;
    if v.len() < min {
        return Err(Error::Div0);
    }
    Ok(f(&v).into())
}
pub fn percentile(s: &[f64], p: f64) -> f64 {
    let h = (s.len() - 1) as f64 * p;
    let lo = h.floor() as usize;
    s[lo] + (h - lo as f64) * (s.get(lo + 1).unwrap_or(&s[lo]) - s[lo])
}
fn percentile_exc(s: &[f64], p: f64) -> R {
    let h = (s.len() + 1) as f64 * p;
    if s.is_empty() || h < 1. || h > s.len() as f64 {
        return Err(Error::Num);
    }
    let lo = h.floor() as usize;
    Ok((s[lo - 1] + (h - lo as f64) * (s.get(lo).unwrap_or(&s[lo - 1]) - s[lo - 1])).into())
}
fn rank(cx: &Cx, a: Args, avg: bool) -> R {
    let x = a.num(cx, 0)?;
    let up = a.num(cx, 2)? != 0.;
    let v = numbers(cx, a.get(1));
    let ahead = v
        .iter()
        .filter(|v| if up { **v < x } else { **v > x })
        .count() as f64;
    let same = v.iter().filter(|v| **v == x).count() as f64;
    if same == 0. {
        return Err(Error::Na);
    }
    Ok(if avg {
        ahead + (same + 1.) / 2.
    } else {
        ahead + 1.
    }
    .into())
}
struct Fit {
    xy: f64,
    xx: f64,
    yy: f64,
    mx: f64,
    my: f64,
    n: f64,
}
fn fit(cx: &Cx, x: &V, y: &V) -> Result<Fit, Error> {
    let (a, b) = (cx.array(x), cx.array(y));
    if a.data.len() != b.data.len() {
        return Err(Error::Na);
    }
    let p: Vec<(f64, f64)> = a
        .data
        .iter()
        .zip(&b.data)
        .filter_map(|(x, y)| Some((x.num()?, y.num()?)))
        .collect();
    if p.len() < 2 {
        return Err(Error::Div0);
    }
    let n = p.len() as f64;
    let (mx, my) = (
        p.iter().map(|q| q.0).sum::<f64>() / n,
        p.iter().map(|q| q.1).sum::<f64>() / n,
    );
    let mut f = Fit {
        xy: 0.,
        xx: 0.,
        yy: 0.,
        mx,
        my,
        n,
    };
    for (x, y) in p {
        f.xy += (x - mx) * (y - my);
        f.xx += (x - mx) * (x - mx);
        f.yy += (y - my) * (y - my);
    }
    Ok(f)
}
fn ratio(a: f64, b: f64) -> R {
    if b == 0. {
        return Err(Error::Div0);
    }
    Ok((a / b).into())
}
fn modes(v: &[f64]) -> Vec<f64> {
    let mut count: HashMap<u64, (usize, usize)> = HashMap::new();
    for (i, x) in v.iter().enumerate() {
        count.entry((x + 0.).to_bits()).or_insert((0, i)).0 += 1;
    }
    let top = count.values().map(|c| c.0).max().unwrap_or(0);
    if top < 2 {
        return vec![];
    }
    let mut at: Vec<usize> = count.values().filter(|c| c.0 == top).map(|c| c.1).collect();
    at.sort_unstable();
    at.into_iter().map(|i| v[i]).collect()
}

fn erf(x: f64) -> f64 {
    let a = x.abs();
    let r = if a < 3. {
        let (mut sum, mut term) = (a, a);
        for n in 1..100 {
            term *= -a * a / n as f64;
            let d = term / (2 * n + 1) as f64;
            sum += d;
            if d.abs() < 1e-17 {
                break;
            }
        }
        2. / PI.sqrt() * sum
    } else {
        let f = (1..=60).rev().fold(0., |f, k| k as f64 / 2. / (a + f));
        1. - (-a * a).exp() / PI.sqrt() / (a + f)
    };
    if x < 0. {
        -r
    } else {
        r
    }
}
fn norm_cdf(z: f64) -> f64 {
    0.5 * (1. + erf(z / std::f64::consts::SQRT_2))
}
fn norm_pdf(z: f64) -> f64 {
    (-z * z / 2.).exp() / (2. * PI).sqrt()
}
/// Acklam's approximation, sharpened with two Newton steps.
fn norm_inv(p: f64) -> Result<f64, Error> {
    if !(p > 0. && p < 1.) {
        return Err(Error::Num);
    }
    const A: [f64; 6] = [
        -3.969683028665376e1,
        2.209460984245205e2,
        -2.759285104469687e2,
        1.383_577_518_672_69e2,
        -3.066479806614716e1,
        2.506628277459239,
    ];
    const B: [f64; 6] = [
        -5.447609879822406e1,
        1.615858368580409e2,
        -1.556989798598866e2,
        6.680131188771972e1,
        -1.328068155288572e1,
        1.,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-3,
        -3.223964580411365e-1,
        -2.400758277161838,
        -2.549732539343734,
        4.374664141464968,
        2.938163982698783,
    ];
    const D: [f64; 5] = [
        7.784695709041462e-3,
        3.224671290700398e-1,
        2.445134137142996,
        3.754408661907416,
        1.,
    ];
    let poly = |c: &[f64], x: f64| c.iter().fold(0., |s, k| s * x + k);
    let tail = |p: f64| {
        let q = (-2. * p.ln()).sqrt();
        poly(&C, q) / poly(&D, q)
    };
    let mut x = if p < 0.02425 {
        tail(p)
    } else if p > 1. - 0.02425 {
        -tail(1. - p)
    } else {
        let q = p - 0.5;
        poly(&A, q * q) * q / poly(&B, q * q)
    };
    for _ in 0..2 {
        let u = (norm_cdf(x) - p) * (2. * PI).sqrt() * (x * x / 2.).exp();
        x -= u / (1. + x * u / 2.);
    }
    Ok(x)
}
fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 6] = [
        76.18009172947146,
        -86.50532032941677,
        24.01409824083091,
        -1.231739572450155,
        0.1208650973866179e-2,
        -0.5395239384953e-5,
    ];
    let t = x + 5.5 - (x + 0.5) * (x + 5.5).ln();
    let s = C
        .iter()
        .enumerate()
        .fold(1.000000000190015, |s, (i, k)| s + k / (x + 1. + i as f64));
    -t + (2.5066282746310005 * s / x).ln()
}
fn binomial(k: f64, n: f64, p: f64) -> f64 {
    if p == 0. {
        return (k == 0.) as u8 as f64;
    }
    if p == 1. {
        return (k == n) as u8 as f64;
    }
    (ln_gamma(n + 1.) - ln_gamma(k + 1.) - ln_gamma(n - k + 1.)
        + k * p.ln()
        + (n - k) * (1. - p).ln())
    .exp()
}
fn counts(cx: &Cx, a: Args, f: fn(&Value) -> bool) -> usize {
    let mut n = 0;
    for x in a.0 {
        match x {
            V::Missing => {}
            V::Ref(a) => cx.sheet_of(a.sheet).each_value(a.range, |_, _, v| {
                n += f(v) as usize;
                true
            }),
            V::Arr(a) => n += a.data.iter().filter(|v| f(v)).count(),
            _ => n += 1,
        }
    }
    n
}

functions! {
    "AVERAGE" (1, 255) Whole => |c, a| {
        let (mut s, mut n) = (0., 0.);
        each_number(c, a.0, Take::Numbers, |x| { s += x; n += 1.; })?;
        ratio(s, n)
    };
    "AVERAGEA" (1, 255) Whole => |c, a| {
        let v = collect(c, a.0, Take::All)?;
        ratio(v.iter().sum(), v.len() as f64)
    };
    "MAX" (1, 255) Whole => |c, a| {
        let mut m = f64::NEG_INFINITY;
        each_number(c, a.0, Take::SkipBlank, |x| m = m.max(x))?;
        Ok(if m.is_finite() { m } else { 0. }.into())
    };
    "MIN" (1, 255) Whole => |c, a| {
        let mut m = f64::INFINITY;
        each_number(c, a.0, Take::SkipBlank, |x| m = m.min(x))?;
        Ok(if m.is_finite() { m } else { 0. }.into())
    };
    "MAXA" (1, 255) Whole => |c, a| Ok(collect(c, a.0, Take::All)?.into_iter().reduce(f64::max).unwrap_or(0.).into());
    "MINA" (1, 255) Whole => |c, a| Ok(collect(c, a.0, Take::All)?.into_iter().reduce(f64::min).unwrap_or(0.).into());
    "COUNT" (1, 255) Whole => |c, a| {
        let direct = a.0.iter().filter(|x| matches!(x, V::Val(v) if v.to_num().is_err() || v.is_empty())).count();
        Ok(((counts(c, a, |v| v.num().is_some()) - direct) as f64).into())
    };
    "COUNTA" (1, 255) Whole => |c, a| Ok((counts(c, a, |v| !v.is_empty()) as f64).into());
    "COUNTBLANK" (1, 1) Whole => |c, a| {
        let total = match a.get(0) { V::Ref(r) => r.range.area(), v => c.array(v).data.len() as u64 };
        Ok(((total - counts(c, a, |v| !v.is_blank()) as u64) as f64).into())
    };
    "COUNTIF" (2, 2) Whole => |c, a| {
        // A list of criteria counts each one.
        if let V::Arr(k) = a.get(1) {
            let mut out = vec![];
            for v in &k.data {
                let m = matching(c, &[a.get(0).clone(), V::Val(v.clone())])?;
                out.push(Value::Num((m.at.len() as u64 + m.beyond) as f64));
            }
            return Ok(Array::new(k.rows, k.cols, out).into());
        }
        matching(c, a.0).map(|m| ((m.at.len() as u64 + m.beyond) as f64).into())
    };
    "COUNTIFS" (2, 254) Whole => |c, a| matching(c, a.0).map(|m| ((m.at.len() as u64 + m.beyond) as f64).into());
    "MEDIAN" (1, 255) Whole => |c, a| {
        let mut v = collect(c, a.0, Take::Numbers)?;
        if v.is_empty() { return Err(Error::Num); }
        v.sort_by(f64::total_cmp);
        Ok(percentile(&v, 0.5).into())
    };
    "MODE" | "MODE.SNGL" (1, 255) Whole => |c, a| modes(&collect(c, a.0, Take::Numbers)?).first().map(|x| (*x).into()).ok_or(Error::Na);
    "MODE.MULT" (1, 255) Whole => |c, a| {
        let m = modes(&collect(c, a.0, Take::Numbers)?);
        if m.is_empty() { return Err(Error::Na); }
        Ok(Array::column(m.into_iter().map(Value::Num).collect()).into())
    };
    "LARGE" (2, 2) Whole => |c, a| {
        let v = sorted(c, a.get(0));
        Ok(c.zip(&[a.get(1).clone()], |k| k[0].to_num().and_then(|k| { let k = k.trunc(); if k < 1. || k > v.len() as f64 { Err(Error::Num) } else { Ok(v[v.len() - k as usize]) } }).into()))
    };
    "SMALL" (2, 2) Whole => |c, a| {
        let v = sorted(c, a.get(0));
        Ok(c.zip(&[a.get(1).clone()], |k| k[0].to_num().and_then(|k| { let k = k.trunc(); if k < 1. || k > v.len() as f64 { Err(Error::Num) } else { Ok(v[k as usize - 1]) } }).into()))
    };
    "RANK" | "RANK.EQ" (2, 3) Whole => |c, a| rank(c, a, false);
    "RANK.AVG" (2, 3) Whole => |c, a| rank(c, a, true);
    "PERCENTILE" | "PERCENTILE.INC" (2, 2) Whole => |c, a| {
        let (v, p) = (sorted(c, a.get(0)), a.num(c, 1)?);
        if v.is_empty() || !(0. ..=1.).contains(&p) { return Err(Error::Num); }
        Ok(percentile(&v, p).into())
    };
    "PERCENTILE.EXC" (2, 2) Whole => |c, a| percentile_exc(&sorted(c, a.get(0)), a.num(c, 1)?);
    "QUARTILE" | "QUARTILE.INC" (2, 2) Whole => |c, a| {
        let (v, q) = (sorted(c, a.get(0)), a.num(c, 1)?.trunc());
        if v.is_empty() || !(0. ..=4.).contains(&q) { return Err(Error::Num); }
        Ok(percentile(&v, q / 4.).into())
    };
    "QUARTILE.EXC" (2, 2) Whole => |c, a| {
        let q = a.num(c, 1)?.trunc();
        if !(1. ..=3.).contains(&q) { return Err(Error::Num); }
        percentile_exc(&sorted(c, a.get(0)), q / 4.)
    };
    "PERCENTRANK" | "PERCENTRANK.INC" (2, 3) Whole => |c, a| {
        let (v, x) = (sorted(c, a.get(0)), a.num(c, 1)?);
        let (Some(lo), Some(hi)) = (v.first(), v.last()) else { return Err(Error::Na) };
        if x < *lo || x > *hi { return Err(Error::Na); }
        let i = v.partition_point(|y| *y <= x) - 1;
        let part = if i + 1 < v.len() { (x - v[i]) / (v[i + 1] - v[i]) } else { 0. };
        let r = if v.len() == 1 { 1. } else { (i as f64 + part) / (v.len() - 1) as f64 };
        let p = 10f64.powi(a.num_or(c, 2, 3.)?.clamp(1., 15.) as i32);
        Ok(((r * p).floor() / p).into())
    };
    "STDEV" | "STDEV.S" (1, 255) Whole => |c, a| stat(c, a, 2, |v| var(v, 1.).sqrt());
    "STDEVP" | "STDEV.P" (1, 255) Whole => |c, a| stat(c, a, 1, |v| var(v, 0.).sqrt());
    "VAR" | "VAR.S" (1, 255) Whole => |c, a| stat(c, a, 2, |v| var(v, 1.));
    "VARP" | "VAR.P" (1, 255) Whole => |c, a| stat(c, a, 1, |v| var(v, 0.));
    "DEVSQ" (1, 255) Whole => |c, a| stat(c, a, 1, |v| var(v, 0.) * v.len() as f64);
    "AVEDEV" (1, 255) Whole => |c, a| stat(c, a, 1, |v| { let m = mean(v); v.iter().map(|x| (x - m).abs()).sum::<f64>() / v.len() as f64 });
    "GEOMEAN" (1, 255) Whole => |c, a| stat(c, a, 1, |v| if v.iter().any(|x| *x <= 0.) { f64::NAN } else { (v.iter().map(|x| x.ln()).sum::<f64>() / v.len() as f64).exp() });
    "HARMEAN" (1, 255) Whole => |c, a| stat(c, a, 1, |v| if v.iter().any(|x| *x <= 0.) { f64::NAN } else { v.len() as f64 / v.iter().map(|x| 1. / x).sum::<f64>() });
    "SKEW" (1, 255) Whole => |c, a| stat(c, a, 3, |v| {
        let (m, s, k) = (mean(v), var(v, 1.).sqrt(), v.len() as f64);
        k / ((k - 1.) * (k - 2.)) * v.iter().map(|x| ((x - m) / s).powi(3)).sum::<f64>()
    });
    "KURT" (1, 255) Whole => |c, a| stat(c, a, 4, |v| {
        let (m, s, k) = (mean(v), var(v, 1.).sqrt(), v.len() as f64);
        k * (k + 1.) / ((k - 1.) * (k - 2.) * (k - 3.)) * v.iter().map(|x| ((x - m) / s).powi(4)).sum::<f64>() - 3. * (k - 1.).powi(2) / ((k - 2.) * (k - 3.))
    });
    "TRIMMEAN" (2, 2) Whole => |c, a| {
        let (v, p) = (sorted(c, a.get(0)), a.num(c, 1)?);
        if !(0. ..1.).contains(&p) || v.is_empty() { return Err(Error::Num); }
        let k = (v.len() as f64 * p / 2.).floor() as usize;
        Ok(mean(&v[k..v.len() - k]).into())
    };
    "CORREL" | "PEARSON" (2, 2) Whole => |c, a| { let f = fit(c, a.get(0), a.get(1))?; ratio(f.xy, (f.xx * f.yy).sqrt()) };
    "RSQ" (2, 2) Whole => |c, a| { let f = fit(c, a.get(0), a.get(1))?; ratio(f.xy * f.xy, f.xx * f.yy) };
    "COVAR" | "COVARIANCE.P" (2, 2) Whole => |c, a| { let f = fit(c, a.get(0), a.get(1))?; ratio(f.xy, f.n) };
    "COVARIANCE.S" (2, 2) Whole => |c, a| { let f = fit(c, a.get(0), a.get(1))?; ratio(f.xy, f.n - 1.) };
    "SLOPE" (2, 2) Whole => |c, a| { let f = fit(c, a.get(1), a.get(0))?; ratio(f.xy, f.xx) };
    "INTERCEPT" (2, 2) Whole => |c, a| {
        let f = fit(c, a.get(1), a.get(0))?;
        if f.xx == 0. { return Err(Error::Div0); }
        Ok((f.my - f.xy / f.xx * f.mx).into())
    };
    "FORECAST" | "FORECAST.LINEAR" (3, 3) Whole => |c, a| {
        let f = fit(c, a.get(2), a.get(1))?;
        if f.xx == 0. { return Err(Error::Div0); }
        Ok((f.my + f.xy / f.xx * (a.num(c, 0)? - f.mx)).into())
    };
    "STANDARDIZE" (3, 3) All => |c, a| {
        let s = a.num(c, 2)?;
        if s <= 0. { return Err(Error::Num); }
        Ok(((a.num(c, 0)? - a.num(c, 1)?) / s).into())
    };
    "FREQUENCY" (2, 2) Whole => |c, a| {
        let bins = sorted(c, a.get(1));
        let mut n = vec![0.; bins.len() + 1];
        for v in numbers(c, a.get(0)) { n[bins.partition_point(|b| *b < v)] += 1.; }
        Ok(Array::column(n.into_iter().map(Value::Num).collect()).into())
    };
    "NORM.S.DIST" (2, 2) All => |c, a| { let z = a.num(c, 0)?; Ok(if a.flag(c, 1)? { norm_cdf(z) } else { norm_pdf(z) }.into()) };
    "NORMSDIST" (1, 1) All => |c, a| Ok(norm_cdf(a.num(c, 0)?).into());
    "NORM.DIST" | "NORMDIST" (4, 4) All => |c, a| {
        let (m, s) = (a.num(c, 1)?, a.num(c, 2)?);
        if s <= 0. { return Err(Error::Num); }
        let z = (a.num(c, 0)? - m) / s;
        Ok(if a.flag(c, 3)? { norm_cdf(z) } else { norm_pdf(z) / s }.into())
    };
    "NORM.S.INV" | "NORMSINV" (1, 1) All => |c, a| Ok(norm_inv(a.num(c, 0)?)?.into());
    "NORM.INV" | "NORMINV" (3, 3) All => |c, a| {
        let s = a.num(c, 2)?;
        if s <= 0. { return Err(Error::Num); }
        Ok((a.num(c, 1)? + s * norm_inv(a.num(c, 0)?)?).into())
    };
    "BINOM.DIST" | "BINOMDIST" (4, 4) All => |c, a| {
        let (k, n, p) = (a.num(c, 0)?.floor(), a.num(c, 1)?.floor(), a.num(c, 2)?);
        if k < 0. || k > n || n > 1e6 || !(0. ..=1.).contains(&p) { return Err(Error::Num); }
        if !a.flag(c, 3)? { return Ok(binomial(k, n, p).into()); }
        Ok((0..=k as u64).map(|i| binomial(i as f64, n, p)).sum::<f64>().min(1.).into())
    };
    "POISSON.DIST" | "POISSON" (3, 3) All => |c, a| {
        let (k, m) = (a.num(c, 0)?.floor(), a.num(c, 1)?);
        if !(0. ..=1e6).contains(&k) || m < 0. { return Err(Error::Num); }
        let p = |i: f64| (-m + i * m.max(1e-300).ln() - ln_gamma(i + 1.)).exp();
        Ok(if a.flag(c, 2)? { (0..=k as u64).map(|i| p(i as f64)).sum::<f64>().min(1.) } else { p(k) }.into())
    };
    "EXPON.DIST" | "EXPONDIST" (3, 3) All => |c, a| {
        let (x, l) = (a.num(c, 0)?, a.num(c, 1)?);
        if x < 0. || l <= 0. { return Err(Error::Num); }
        Ok(if a.flag(c, 2)? { 1. - (-l * x).exp() } else { l * (-l * x).exp() }.into())
    };
    "CONFIDENCE.NORM" | "CONFIDENCE" (3, 3) All => |c, a| {
        let (p, s, n) = (a.num(c, 0)?, a.num(c, 1)?, a.num(c, 2)?);
        if !(p > 0. && p < 1.) || s <= 0. || n < 1. { return Err(Error::Num); }
        Ok((-norm_inv(p / 2.)? * s / n.sqrt()).into())
    };
}
