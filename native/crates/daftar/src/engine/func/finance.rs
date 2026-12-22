//! Loans, investments and depreciation.
use super::super::eval::{Args, Cx, R, V};
use super::super::value::*;
use super::stat::{collect, numbers, Take};
use super::{functions, Lift::All, Lift::None as Whole};

fn pmt(r: f64, n: f64, pv: f64, fv: f64, t: f64) -> f64 {
    if r == 0. {
        return -(pv + fv) / n;
    }
    let g = (1. + r).powf(n);
    -(pv * g + fv) * r / ((1. + r * t) * (g - 1.))
}
fn fv(r: f64, n: f64, p: f64, pv: f64, t: f64) -> f64 {
    if r == 0. {
        return -(pv + p * n);
    }
    let g = (1. + r).powf(n);
    -(pv * g + p * (1. + r * t) * (g - 1.) / r)
}
fn interest(r: f64, per: f64, n: f64, pv: f64, f: f64, t: f64) -> f64 {
    if t != 0. && per == 1. {
        return 0.;
    }
    let i = fv(r, per - 1., pmt(r, n, pv, f, t), pv, t) * r;
    if t != 0. {
        i / (1. + r)
    } else {
        i
    }
}
fn nums<const N: usize>(cx: &Cx, a: Args) -> Result<[f64; N], Error> {
    let mut v = [0.; N];
    for (i, x) in v.iter_mut().enumerate() {
        *x = a.num(cx, i)?;
    }
    Ok(v)
}
fn due(t: f64) -> f64 {
    (t != 0.) as u8 as f64
}
/// Newton's method, then bisection when it does not settle.
fn root(f: impl Fn(f64) -> f64, guess: f64) -> Result<f64, Error> {
    let mut r = guess;
    for _ in 0..200 {
        let y = f(r);
        let d = (f(r + 1e-7) - y) / 1e-7;
        if !d.is_finite() || d == 0. {
            break;
        }
        let n = r - y / d;
        if n <= -1. {
            r = (r - 0.99) / 2.;
            continue;
        }
        if (n - r).abs() < 1e-11 {
            return Ok(n);
        }
        r = n;
    }
    let (mut lo, mut hi) = (-0.9999, 10.);
    // Also false when either side is not a number.
    let crosses = f(lo) * f(hi) <= 0.;
    if !crosses {
        return Err(Error::Num);
    }
    for _ in 0..200 {
        let m = (lo + hi) / 2.;
        if f(lo) * f(m) <= 0. {
            hi = m
        } else {
            lo = m
        }
    }
    Ok((lo + hi) / 2.)
}
fn mixed(v: &[f64]) -> Result<(), Error> {
    if v.iter().any(|x| *x > 0.) && v.iter().any(|x| *x < 0.) {
        Ok(())
    } else {
        Err(Error::Num)
    }
}
fn flows(cx: &Cx, v: &V, d: &V) -> Result<Vec<(f64, f64)>, Error> {
    let (v, d) = (numbers(cx, v), numbers(cx, d));
    if v.len() != d.len() || v.is_empty() {
        return Err(Error::Num);
    }
    Ok(v.into_iter()
        .zip(d.iter().map(|x| (x - d[0]) / 365.))
        .collect())
}
fn total(cx: &Cx, a: Args, principal: bool) -> R {
    let [r, n, pv, s, e, t] = nums(cx, a)?;
    if r <= 0. || n <= 0. || pv <= 0. || s < 1. || e < s || e > n || n > 1e5 {
        return Err(Error::Num);
    }
    let (t, p) = (due(t), pmt(r, n, pv, 0., due(t)));
    let sum: f64 = (s.ceil() as u32..=e.floor() as u32)
        .map(|k| {
            let i = interest(r, k as f64, n, pv, 0., t);
            if principal {
                p - i
            } else {
                i
            }
        })
        .sum();
    Ok(sum.into())
}

functions! {
    "PMT" (3, 5) All => |c, a| { let [r, n, pv, f, t] = nums(c, a)?; if n == 0. { return Err(Error::Num); } Ok(pmt(r, n, pv, f, due(t)).into()) };
    "FV" (3, 5) All => |c, a| { let [r, n, p, pv, t] = nums(c, a)?; Ok(fv(r, n, p, pv, due(t)).into()) };
    "PV" (3, 5) All => |c, a| {
        let [r, n, p, f, t] = nums(c, a)?;
        if r == 0. { return Ok((-(f + p * n)).into()); }
        let g = (1. + r).powf(n);
        Ok((-(f + p * (1. + r * due(t)) * (g - 1.) / r) / g).into())
    };
    "NPER" (3, 5) All => |c, a| {
        let [r, p, pv, f, t] = nums(c, a)?;
        if r == 0. { return if p == 0. { Err(Error::Num) } else { Ok((-(pv + f) / p).into()) }; }
        let k = p * (1. + r * due(t));
        let x = (k - f * r) / (k + pv * r);
        if x <= 0. { return Err(Error::Num); }
        Ok((x.ln() / (1. + r).ln()).into())
    };
    "IPMT" (4, 6) All => |c, a| { let [r, k, n, pv, f, t] = nums(c, a)?; if k < 1. || k > n { return Err(Error::Num); } Ok(interest(r, k, n, pv, f, due(t)).into()) };
    "PPMT" (4, 6) All => |c, a| { let [r, k, n, pv, f, t] = nums(c, a)?; if k < 1. || k > n { return Err(Error::Num); } Ok((pmt(r, n, pv, f, due(t)) - interest(r, k, n, pv, f, due(t))).into()) };
    "RATE" (3, 6) All => |c, a| {
        let [n, p, pv, f, t] = nums(c, a)?;
        root(|r| -fv(r, n, p, pv, due(t)) + f, a.num_or(c, 5, 0.1)?).map(V::from)
    };
    "NPV" (2, 255) Whole => |c, a| {
        let r = a.num(c, 0)?;
        let mut v = vec![];
        for x in a.from(1) { match x { V::Ref(_) | V::Arr(_) => v.extend(numbers(c, x)), x => v.extend(collect(c, std::slice::from_ref(x), Take::Numbers)?) } }
        Ok(v.iter().enumerate().map(|(i, x)| x / (1. + r).powi(i as i32 + 1)).sum::<f64>().into())
    };
    "IRR" (1, 2) Whole => |c, a| {
        let v = numbers(c, a.get(0));
        mixed(&v)?;
        root(|r| v.iter().enumerate().map(|(i, x)| x / (1. + r).powi(i as i32)).sum(), a.num_or(c, 1, 0.1)?).map(V::from)
    };
    "XNPV" (3, 3) Whole => |c, a| {
        let r = a.num(c, 0)?;
        Ok(flows(c, a.get(1), a.get(2))?.iter().map(|(v, y)| v / (1. + r).powf(*y)).sum::<f64>().into())
    };
    "XIRR" (2, 3) Whole => |c, a| {
        let v = flows(c, a.get(0), a.get(1))?;
        mixed(&v.iter().map(|x| x.0).collect::<Vec<_>>())?;
        root(|r| v.iter().map(|(v, y)| v / (1. + r).powf(*y)).sum(), a.num_or(c, 2, 0.1)?).map(V::from)
    };
    "MIRR" (3, 3) Whole => |c, a| {
        let (v, f, r) = (numbers(c, a.get(0)), a.num(c, 1)?, a.num(c, 2)?);
        let n = v.len() as i32;
        let (mut up, mut down) = (0., 0.);
        for (i, x) in v.iter().enumerate() { if *x > 0. { up += x * (1. + r).powi(n - 1 - i as i32) } else { down += x / (1. + f).powi(i as i32) } }
        if up == 0. || down == 0. { return Err(Error::Div0); }
        Ok(((-up / down).powf(1. / (n - 1) as f64) - 1.).into())
    };
    "SLN" (3, 3) All => |c, a| { let [x, s, l] = nums(c, a)?; if l == 0. { return Err(Error::Div0); } Ok(((x - s) / l).into()) };
    "SYD" (4, 4) All => |c, a| { let [x, s, l, p] = nums(c, a)?; if l <= 0. || p < 1. || p > l { return Err(Error::Num); } Ok(((x - s) * (l - p + 1.) * 2. / (l * (l + 1.))).into()) };
    "DB" (4, 5) All => |c, a| {
        let ([x, s, l, p], m) = (nums(c, a)?, a.num_or(c, 4, 12.)?);
        if x <= 0. || s < 0. || l <= 0. || p < 1. || p > l + 1. || !(1. ..=12.).contains(&m) || l > 1e4 { return Err(Error::Num); }
        let r = ((1. - (s / x).powf(1. / l)) * 1000.).round() / 1000.;
        let (mut sum, mut d) = (0., 0.);
        for i in 1..=p as u32 {
            d = if i == 1 { x * r * m / 12. } else if i as f64 == l + 1. { (x - sum) * r * (12. - m) / 12. } else { (x - sum) * r };
            sum += d;
        }
        Ok(d.into())
    };
    "DDB" (4, 5) All => |c, a| {
        let ([x, s, l, p], f) = (nums(c, a)?, a.num_or(c, 4, 2.)?);
        if x < 0. || s < 0. || l <= 0. || p < 1. || p > l || f <= 0. || l > 1e4 { return Err(Error::Num); }
        let (mut sum, mut d) = (0., 0.);
        for _ in 1..=p as u32 {
            d = f64::min((x - sum) * f / l, f64::max(0., x - s - sum));
            sum += d;
        }
        Ok(d.into())
    };
    "EFFECT" (2, 2) All => |c, a| { let (r, n) = (a.num(c, 0)?, a.num(c, 1)?.trunc()); if r <= 0. || n < 1. { return Err(Error::Num); } Ok(((1. + r / n).powf(n) - 1.).into()) };
    "NOMINAL" (2, 2) All => |c, a| { let (r, n) = (a.num(c, 0)?, a.num(c, 1)?.trunc()); if r <= 0. || n < 1. { return Err(Error::Num); } Ok((n * ((1. + r).powf(1. / n) - 1.)).into()) };
    "RRI" (3, 3) All => |c, a| { let [n, p, f] = nums(c, a)?; if n <= 0. || p == 0. { return Err(Error::Num); } Ok(((f / p).powf(1. / n) - 1.).into()) };
    "PDURATION" (3, 3) All => |c, a| { let [r, p, f] = nums(c, a)?; if r <= 0. || p <= 0. || f <= 0. { return Err(Error::Num); } Ok(((f / p).ln() / (1. + r).ln()).into()) };
    "CUMIPMT" (6, 6) All => |c, a| total(c, a, false);
    "CUMPRINC" (6, 6) All => |c, a| total(c, a, true);
}
