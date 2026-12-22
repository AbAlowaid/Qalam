//! Arithmetic, trigonometry, rounding, sums and matrices.
use super::super::eval::{Args, Array, Cx, R, V};
use super::super::value::*;
use super::stat::{self, collect, each_number, matching, Take};
use super::{functions, Lift::All, Lift::None as Whole};
use std::f64::consts::PI;
use warraq_chart::numfmt::round_half_up;

fn one(cx: &Cx, a: Args, f: fn(f64) -> f64) -> R {
    let n = f(a.num(cx, 0)?);
    if n.is_finite() {
        Ok(n.into())
    } else {
        Err(Error::Num)
    }
}
fn num(ok: bool, n: f64) -> R {
    if ok && n.is_finite() {
        Ok(n.into())
    } else {
        Err(Error::Num)
    }
}
/// Removes the last binary digits that decimal input never had.
fn clean(y: f64) -> f64 {
    if y.abs() < 1e15 {
        format!("{y:.14e}").parse().unwrap_or(y)
    } else {
        y
    }
}
fn scaled(x: f64, d: f64, f: fn(f64) -> f64) -> f64 {
    let p = 10f64.powi(d.trunc().clamp(-300., 300.) as i32);
    if d >= 0. {
        f(clean(x * p)) / p
    } else {
        // Dividing by a whole power keeps results such as 1200 exact.
        let q = 10f64.powi((-d).trunc().min(300.) as i32);
        f(clean(x / q)) * q
    }
}
fn away(y: f64) -> f64 {
    if y < 0. {
        y.floor()
    } else {
        y.ceil()
    }
}
fn step(x: f64, s: f64, mode: bool, up: bool) -> f64 {
    if s == 0. {
        return 0.;
    }
    let s = s.abs();
    let q = clean(x / s);
    let toward = x < 0. && !mode;
    (if up && !toward {
        q.ceil()
    } else if up {
        -(-q).floor()
    } else if toward {
        -(-q).ceil()
    } else {
        q.floor()
    }) * s
}
fn gcd(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0. {
        (a, b) = (b, a % b);
    }
    a
}
fn wholes(cx: &Cx, a: Args) -> Result<Vec<f64>, Error> {
    let v = collect(cx, a.0, Take::Numbers)?;
    if v.iter().any(|x| *x < 0.) {
        return Err(Error::Num);
    }
    Ok(v.into_iter().map(f64::trunc).collect())
}
fn digits(mut n: u64, base: u64) -> String {
    let mut s = vec![];
    loop {
        s.push(b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[(n % base) as usize]);
        n /= base;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}
fn to_base(cx: &Cx, a: Args, base: u64) -> R {
    let n = a.num(cx, 0)?.trunc();
    let half = (base as f64).powi(10) / 2.;
    if n < -half || n >= half {
        return Err(Error::Num);
    }
    let s = digits(if n < 0. { n + half * 2. } else { n } as u64, base);
    if !a.has(1) {
        return Ok(s.into());
    }
    let w = a.num(cx, 1)?;
    if w < s.len() as f64 || w > 10. {
        return Err(Error::Num);
    }
    Ok(format!("{s:0>w$}", w = w as usize).into())
}
fn from_base(cx: &Cx, a: Args, base: u32) -> R {
    let s = a.text(cx, 0)?;
    let n = u64::from_str_radix(s.trim(), base).map_err(|_| Error::Num)? as f64;
    let top = (base as f64).powi(10);
    if n >= top {
        return Err(Error::Num);
    }
    Ok(if n >= top / 2. { n - top } else { n }.into())
}
const ROMAN: [(i64, &str); 13] = [
    (1000, "M"),
    (900, "CM"),
    (500, "D"),
    (400, "CD"),
    (100, "C"),
    (90, "XC"),
    (50, "L"),
    (40, "XL"),
    (10, "X"),
    (9, "IX"),
    (5, "V"),
    (4, "IV"),
    (1, "I"),
];

/// A small xorshift generator seeded from the clock.
pub fn random() -> f64 {
    use std::cell::Cell;
    thread_local!(static S: Cell<u64> = Cell::new({
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        t | 1
    }));
    S.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}
fn square(cx: &Cx, a: Args) -> Result<(usize, Vec<Vec<f64>>), Error> {
    let x = cx.array(a.get(0));
    if x.rows != x.cols || x.rows > 400 {
        return Err(Error::Value);
    }
    let n = x.rows as usize;
    let m = x
        .data
        .chunks(n)
        .map(|r| {
            r.iter()
                .map(|v| v.num().ok_or(Error::Value))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((n, m))
}
fn pivot(m: &[Vec<f64>], i: usize) -> usize {
    (i..m.len())
        .max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))
        .unwrap_or(i)
}
fn sum_where(cx: &Cx, values: &V, pairs: &[V], f: fn(&[f64]) -> R) -> R {
    let m = matching(cx, pairs)?;
    let v = if values.missing() { &pairs[0] } else { values };
    let data = match v {
        V::Ref(a) => {
            // The sum range takes the shape of the first criteria range.
            let g = range(
                a.range.r1,
                a.range.c1,
                (a.range.r1 + m.rows - 1).min(MAX_ROWS - 1),
                (a.range.c1 + m.cols - 1).min(MAX_COLS - 1),
            );
            cx.area_array(super::super::eval::Area {
                sheet: a.sheet,
                range: g,
            })
        }
        V::Arr(a) => a.clone(),
        _ => return Err(Error::Value),
    };
    let mut out = Vec::with_capacity(m.at.len());
    for i in m.at {
        match data.data.get(i) {
            Some(Value::Num(n)) => out.push(*n),
            Some(Value::Err(e)) => return Err(*e),
            _ => {}
        }
    }
    f(&out)
}
fn sum(v: &[f64]) -> R {
    Ok(v.iter().sum::<f64>().into())
}
fn mean(v: &[f64]) -> R {
    if v.is_empty() {
        return Err(Error::Div0);
    }
    Ok((v.iter().sum::<f64>() / v.len() as f64).into())
}

functions! {
    "ABS" (1, 1) All => |c, a| one(c, a, f64::abs);
    "ACOS" (1, 1) All => |c, a| one(c, a, f64::acos);
    "ASIN" (1, 1) All => |c, a| one(c, a, f64::asin);
    "ATAN" (1, 1) All => |c, a| one(c, a, f64::atan);
    "ACOSH" (1, 1) All => |c, a| one(c, a, f64::acosh);
    "ASINH" (1, 1) All => |c, a| one(c, a, f64::asinh);
    "ATANH" (1, 1) All => |c, a| one(c, a, f64::atanh);
    "COS" (1, 1) All => |c, a| one(c, a, f64::cos);
    "SIN" (1, 1) All => |c, a| one(c, a, f64::sin);
    "TAN" (1, 1) All => |c, a| one(c, a, f64::tan);
    "COSH" (1, 1) All => |c, a| one(c, a, f64::cosh);
    "SINH" (1, 1) All => |c, a| one(c, a, f64::sinh);
    "TANH" (1, 1) All => |c, a| one(c, a, f64::tanh);
    "COT" (1, 1) All => |c, a| one(c, a, |x| 1. / x.tan());
    "SEC" (1, 1) All => |c, a| one(c, a, |x| 1. / x.cos());
    "CSC" (1, 1) All => |c, a| one(c, a, |x| 1. / x.sin());
    "EXP" (1, 1) All => |c, a| one(c, a, f64::exp);
    "LN" (1, 1) All => |c, a| one(c, a, f64::ln);
    "LOG10" (1, 1) All => |c, a| one(c, a, f64::log10);
    "SQRT" (1, 1) All => |c, a| one(c, a, f64::sqrt);
    "SQRTPI" (1, 1) All => |c, a| one(c, a, |x| (x * PI).sqrt());
    "DEGREES" (1, 1) All => |c, a| one(c, a, |x| x * 180. / PI);
    "RADIANS" (1, 1) All => |c, a| one(c, a, |x| x * PI / 180.);
    "INT" (1, 1) All => |c, a| one(c, a, f64::floor);
    "SIGN" (1, 1) All => |c, a| one(c, a, |x| if x == 0. { 0. } else { x.signum() });
    "EVEN" (1, 1) All => |c, a| one(c, a, |x| away(x / 2.) * 2.);
    "ODD" (1, 1) All => |c, a| one(c, a, |x| {
        let n = x.abs().ceil();
        let n = if n % 2. == 0. { n + 1. } else { n };
        if x < 0. { -n } else { n }
    });
    "PI" (0, 0) Whole => |_, _| Ok(PI.into());
    "ATAN2" (2, 2) All => |c, a| {
        let (x, y) = (a.num(c, 0)?, a.num(c, 1)?);
        if x == 0. && y == 0. { return Err(Error::Div0); }
        Ok(y.atan2(x).into())
    };
    "LOG" (1, 2) All => |c, a| {
        let (x, b) = (a.num(c, 0)?, a.num_or(c, 1, 10.)?);
        if b == 10. { return num(x > 0., x.log10()); }
        num(x > 0. && b > 0. && b != 1., x.ln() / b.ln())
    };
    "POWER" (2, 2) All => |c, a| {
        let (x, y) = (a.num(c, 0)?, a.num(c, 1)?);
        if x == 0. && y < 0. { return Err(Error::Div0); }
        num(x != 0. || y != 0., x.powf(y))
    };
    "MOD" (2, 2) All => |c, a| {
        let (x, d) = (a.num(c, 0)?, a.num(c, 1)?);
        if d == 0. { return Err(Error::Div0); }
        Ok((x - d * (x / d).floor()).into())
    };
    "QUOTIENT" (2, 2) All => |c, a| {
        let (x, d) = (a.num(c, 0)?, a.num(c, 1)?);
        if d == 0. { return Err(Error::Div0); }
        Ok((x / d).trunc().into())
    };
    "ROUND" (2, 2) All => |c, a| Ok(scaled(a.num(c, 0)?, a.num(c, 1)?, f64::round).into());
    "ROUNDUP" (2, 2) All => |c, a| Ok(scaled(a.num(c, 0)?, a.num(c, 1)?, away).into());
    "ROUNDDOWN" (2, 2) All => |c, a| Ok(scaled(a.num(c, 0)?, a.num(c, 1)?, f64::trunc).into());
    "TRUNC" (1, 2) All => |c, a| Ok(scaled(a.num(c, 0)?, a.num_or(c, 1, 0.)?, f64::trunc).into());
    "MROUND" (2, 2) All => |c, a| {
        let (x, m) = (a.num(c, 0)?, a.num(c, 1)?);
        if m == 0. { return Ok(0f64.into()); }
        num(x * m >= 0., round_half_up(x / m, 0) * m)
    };
    "CEILING" | "CEILING.MATH" | "CEILING.PRECISE" | "ISO.CEILING" (1, 3) All => |c, a| Ok(step(a.num(c, 0)?, a.num_or(c, 1, 1.)?, a.num_or(c, 2, 0.)? != 0., true).into());
    "FLOOR" | "FLOOR.MATH" | "FLOOR.PRECISE" (1, 3) All => |c, a| Ok(step(a.num(c, 0)?, a.num_or(c, 1, 1.)?, a.num_or(c, 2, 0.)? != 0., false).into());
    "FACT" (1, 1) All => |c, a| {
        let n = a.num(c, 0)?.trunc();
        num((0. ..=170.).contains(&n), (2..=n.clamp(0., 171.) as u32).fold(1., |p, i| p * i as f64))
    };
    "FACTDOUBLE" (1, 1) All => |c, a| {
        let n = a.num(c, 0)?.trunc();
        let mut p = 1.;
        let mut i = n.min(400.);
        while i > 1. { p *= i; i -= 2.; }
        num(n >= -1., p)
    };
    "GCD" (1, 255) Whole => |c, a| Ok(wholes(c, a)?.into_iter().fold(0., gcd).into());
    "LCM" (1, 255) Whole => |c, a| Ok(wholes(c, a)?.into_iter().fold(1., |x, y| if x == 0. || y == 0. { 0. } else { x * y / gcd(x, y) }).into());
    "COMBIN" (2, 2) All => |c, a| {
        let (n, k) = (a.num(c, 0)?.trunc(), a.num(c, 1)?.trunc());
        if n < 0. || k < 0. || k > n { return Err(Error::Num); }
        let k = k.min(n - k);
        if k > 1e6 { return Err(Error::Num); }
        num(true, (1..=k as u64).fold(1., |r, i| r * (n - k + i as f64) / i as f64).round())
    };
    "PERMUT" (2, 2) All => |c, a| {
        let (n, k) = (a.num(c, 0)?.trunc(), a.num(c, 1)?.trunc());
        if n < 0. || k < 0. || k > n || k > 1e6 { return Err(Error::Num); }
        num(true, (0..k as u64).fold(1., |r, i| r * (n - i as f64)))
    };
    "RAND" (0, 0) Whole => |_, _| Ok(random().into());
    "RANDBETWEEN" (2, 2) All => |c, a| {
        let (x, y) = (a.num(c, 0)?.ceil(), a.num(c, 1)?.floor());
        num(x <= y, x + (random() * (y - x + 1.)).floor())
    };
    "RANDARRAY" (0, 5) Whole => |c, a| {
        let (r, k) = (a.num_or(c, 0, 1.)?.trunc(), a.num_or(c, 1, 1.)?.trunc());
        let (lo, hi, whole) = (a.num_or(c, 2, 0.)?, a.num_or(c, 3, 1.)?, a.flag(c, 4)?);
        if r < 1. || k < 1. || r * k > 5e6 || lo > hi { return Err(Error::Value); }
        Ok(Array::build(r as u32, k as u32, |_, _| Value::Num(if whole { lo.ceil() + (random() * (hi.floor() - lo.ceil() + 1.)).floor() } else { lo + random() * (hi - lo) })).into())
    };
    "SEQUENCE" (1, 4) Whole => |c, a| {
        let (r, k) = (a.num_or(c, 0, 1.)?.trunc(), a.num_or(c, 1, 1.)?.trunc());
        let (s, d) = (a.num_or(c, 2, 1.)?, a.num_or(c, 3, 1.)?);
        if r < 1. || k < 1. || r * k > 5e6 || r > MAX_ROWS as f64 || k > MAX_COLS as f64 { return Err(Error::Calc); }
        let w = k as u32;
        Ok(Array::build(r as u32, w, |i, j| Value::finite(s + (i as f64 * w as f64 + j as f64) * d)).into())
    };
    "BASE" (2, 3) All => |c, a| {
        let (n, b) = (a.num(c, 0)?.trunc(), a.num(c, 1)?.trunc());
        if !(0. ..9e15).contains(&n) || !(2. ..=36.).contains(&b) { return Err(Error::Num); }
        let w = a.num_or(c, 2, 0.)?.clamp(0., 255.) as usize;
        Ok(format!("{:0>w$}", digits(n as u64, b as u64)).into())
    };
    "DECIMAL" (2, 2) All => |c, a| {
        let b = a.num(c, 1)?.trunc();
        if !(2. ..=36.).contains(&b) { return Err(Error::Num); }
        Ok((u64::from_str_radix(a.text(c, 0)?.trim(), b as u32).map_err(|_| Error::Num)? as f64).into())
    };
    "DEC2BIN" (1, 2) All => |c, a| to_base(c, a, 2);
    "DEC2OCT" (1, 2) All => |c, a| to_base(c, a, 8);
    "DEC2HEX" (1, 2) All => |c, a| to_base(c, a, 16);
    "BIN2DEC" (1, 1) All => |c, a| from_base(c, a, 2);
    "OCT2DEC" (1, 1) All => |c, a| from_base(c, a, 8);
    "HEX2DEC" (1, 1) All => |c, a| from_base(c, a, 16);
    "ROMAN" (1, 2) All => |c, a| {
        let mut n = a.int(c, 0)?;
        if !(0..=3999).contains(&n) { return Err(Error::Value); }
        let mut s = String::new();
        for (v, r) in ROMAN { while n >= v { s.push_str(r); n -= v; } }
        Ok(s.into())
    };
    "ARABIC" (1, 1) All => |c, a| {
        let s = a.text(c, 0)?.trim().to_uppercase();
        let v: Vec<i64> = s.chars().map(|c| Some(match c { 'I' => 1, 'V' => 5, 'X' => 10, 'L' => 50, 'C' => 100, 'D' => 500, 'M' => 1000, _ => return None })).collect::<Option<_>>().ok_or(Error::Value)?;
        let n: i64 = v.iter().enumerate().map(|(i, x)| if v.get(i + 1).is_some_and(|y| x < y) { -x } else { *x }).sum();
        Ok((n as f64).into())
    };

    "SUM" (1, 255) Whole => |c, a| {
        let mut s = 0.;
        each_number(c, a.0, Take::Numbers, |x| s += x)?;
        Ok(s.into())
    };
    "PRODUCT" (1, 255) Whole => |c, a| {
        let (mut p, mut n) = (1., 0);
        each_number(c, a.0, Take::Numbers, |x| { p *= x; n += 1; })?;
        Ok(if n == 0 { 0. } else { p }.into())
    };
    "SUMSQ" (1, 255) Whole => |c, a| {
        let mut s = 0.;
        each_number(c, a.0, Take::Numbers, |x| s += x * x)?;
        Ok(s.into())
    };
    "SUMIF" (2, 3) Whole => |c, a| sum_where(c, a.get(2), &a.0[..2], sum);
    "SUMIFS" (3, 255) Whole => |c, a| sum_where(c, a.get(0), a.from(1), sum);
    "AVERAGEIF" (2, 3) Whole => |c, a| sum_where(c, a.get(2), &a.0[..2], mean);
    "AVERAGEIFS" (3, 255) Whole => |c, a| sum_where(c, a.get(0), a.from(1), mean);
    "MAXIFS" (3, 255) Whole => |c, a| sum_where(c, a.get(0), a.from(1), |v| Ok(v.iter().copied().reduce(f64::max).unwrap_or(0.).into()));
    "MINIFS" (3, 255) Whole => |c, a| sum_where(c, a.get(0), a.from(1), |v| Ok(v.iter().copied().reduce(f64::min).unwrap_or(0.).into()));
    "SUMPRODUCT" (1, 255) Whole => |c, a| {
        let v: Vec<_> = a.0.iter().map(|x| c.array(x)).collect();
        if v.iter().any(|x| (x.rows, x.cols) != (v[0].rows, v[0].cols)) { return Err(Error::Value); }
        let mut s = 0.;
        for i in 0..v[0].data.len() {
            let mut p = 1.;
            for x in &v {
                match &x.data[i] { Value::Num(n) => p *= n, Value::Err(e) => return Err(*e), _ => p = 0. }
            }
            s += p;
        }
        Ok(s.into())
    };
    "SUBTOTAL" (2, 255) Whole => |c, a| {
        let f = a.int(c, 0)?;
        stat::subtotal(c, f % 100, &stat::visible(c, a.from(1), f > 100, false))
    };
    "AGGREGATE" (3, 255) Whole => |c, a| {
        let (f, o) = (a.int(c, 0)?, a.int(c, 1)?);
        let v = stat::visible(c, a.from(2), matches!(o, 1 | 3 | 5 | 7), matches!(o, 2 | 3 | 6 | 7));
        stat::subtotal(c, f, &v)
    };
    "MMULT" (2, 2) Whole => |c, a| {
        let (x, y) = (c.array(a.get(0)), c.array(a.get(1)));
        if x.cols != y.rows || x.data.iter().chain(&y.data).any(|v| v.num().is_none()) { return Err(Error::Value); }
        let n = |v: &Value| v.num().unwrap_or(0.);
        Ok(Array::build(x.rows, y.cols, |i, j| Value::finite((0..x.cols).map(|k| n(x.get(i, k)) * n(y.get(k, j))).sum())).into())
    };
    "MDETERM" (1, 1) Whole => |c, a| {
        let (n, mut m) = square(c, a)?;
        let mut det = 1.;
        for i in 0..n {
            let p = pivot(&m, i);
            if m[p][i].abs() < 1e-14 { return Ok(0f64.into()); }
            if p != i { m.swap(p, i); det = -det; }
            det *= m[i][i];
            for r in i + 1..n {
                let f = m[r][i] / m[i][i];
                for k in i..n { m[r][k] -= f * m[i][k]; }
            }
        }
        Ok(det.into())
    };
    "MINVERSE" (1, 1) Whole => |c, a| {
        let (n, mut m) = square(c, a)?;
        for (i, r) in m.iter_mut().enumerate() { r.extend((0..n).map(|j| (i == j) as u8 as f64)); }
        for i in 0..n {
            let p = pivot(&m, i);
            if m[p][i].abs() < 1e-14 { return Err(Error::Num); }
            m.swap(p, i);
            let d = m[i][i];
            m[i].iter_mut().for_each(|x| *x /= d);
            let row = m[i].clone();
            for (r, line) in m.iter_mut().enumerate() {
                let f = line[i];
                if r != i { line.iter_mut().zip(&row).for_each(|(x, y)| *x -= f * y); }
            }
        }
        Ok(Array::build(n as u32, n as u32, |r, k| Value::finite(m[r as usize][n + k as usize])).into())
    };
    "MUNIT" (1, 1) Whole => |c, a| {
        let n = a.int(c, 0)?;
        if !(1..=1000).contains(&n) { return Err(Error::Value); }
        Ok(Array::build(n as u32, n as u32, |i, j| Value::Num((i == j) as u8 as f64)).into())
    };
}
