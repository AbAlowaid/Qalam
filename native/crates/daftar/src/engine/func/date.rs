//! Dates, times and the Hijri calendar.
use super::super::eval::{Args, Cx, R, V};
use super::super::value::*;
use super::{functions, Lift::All, Lift::None as Whole};
use std::collections::HashSet;
use warraq_chart::{
    date::{hijri, month_days, serial, ymd},
    numfmt,
};

fn day(cx: &Cx, a: Args, i: usize) -> Result<f64, Error> {
    let n = a.num(cx, i)?.floor();
    if (0. ..2_958_466.).contains(&n) {
        Ok(n)
    } else {
        Err(Error::Num)
    }
}
fn time(cx: &Cx, a: Args, f: fn(u32) -> u32) -> R {
    let n = a.num(cx, 0)?;
    if n < 0. {
        return Err(Error::Num);
    }
    // Rounded to whole milliseconds, so 12:00 never reads as 11:59.
    let ms = (((n - n.floor()) * 86_400_000.).round() as u32).min(86_399_999);
    Ok((f(ms / 1000) as f64).into())
}
fn add_months(s: f64, k: f64) -> Result<f64, Error> {
    let d = ymd(s);
    let t = d.y as i64 * 12 + d.m as i64 - 1 + k.trunc() as i64;
    let (y, m) = (t.div_euclid(12), t.rem_euclid(12) + 1);
    if !(1900..=9999).contains(&y) {
        return Err(Error::Num);
    }
    Ok(serial(
        y,
        m,
        (d.d as i64).min(month_days(y as i32, m as u32) as i64),
    ))
}
fn iso_week(s: f64) -> f64 {
    // The week belongs to the year that holds its Thursday.
    let thursday = s - (ymd(s).dow as f64 + 6.) % 7. + 3.;
    let jan1 = serial(ymd(thursday).y as i64, 1, 1);
    ((thursday - jan1) / 7.).floor() + 1.
}
fn weekend(v: &Value) -> Result<[bool; 7], Error> {
    let mut w = [false; 7];
    match v {
        Value::Empty => w[0] = true,
        Value::Text(t) if t.len() == 7 && t.bytes().all(|b| b == b'0' || b == b'1') => {
            for (i, b) in t.bytes().enumerate() {
                w[(i + 1) % 7] = b == b'1';
            }
            if w == [true; 7] {
                return Err(Error::Value);
            }
            return Ok(w);
        }
        v => match v.to_num()?.trunc() as i64 {
            n @ 1..=7 => {
                w[(n as usize + 5) % 7] = true;
                w[(n as usize + 6) % 7] = true;
            }
            n @ 11..=17 => w[n as usize - 11] = true,
            _ => return Err(Error::Num),
        },
    }
    if v.is_empty() {
        w[6] = true;
    }
    Ok(w)
}
fn holidays(cx: &Cx, v: &V) -> HashSet<i64> {
    if v.missing() {
        return HashSet::new();
    }
    cx.array(v)
        .data
        .iter()
        .filter_map(|x| Some(x.num()?.floor() as i64))
        .collect()
}
fn net_days(cx: &Cx, a: Args, off: Value, free: &V) -> R {
    let (s, e, w, h) = (
        day(cx, a, 0)?,
        day(cx, a, 1)?,
        weekend(&off)?,
        holidays(cx, free),
    );
    let (lo, hi) = (s.min(e) as i64, s.max(e) as i64);
    let n = (lo..=hi)
        .filter(|d| !w[ymd(*d as f64).dow as usize] && !h.contains(d))
        .count() as f64;
    Ok(if s <= e { n } else { -n }.into())
}
fn work_day(cx: &Cx, a: Args, off: Value, free: &V) -> R {
    let (s, n, w, h) = (
        day(cx, a, 0)?,
        a.num(cx, 1)?.trunc(),
        weekend(&off)?,
        holidays(cx, free),
    );
    if n.abs() > 1e6 {
        return Err(Error::Num);
    }
    let (mut d, mut left) = (s as i64, n.abs() as i64);
    while left > 0 {
        d += if n > 0. { 1 } else { -1 };
        if d < 0 {
            return Err(Error::Num);
        }
        if !w[ymd(d as f64).dow as usize] && !h.contains(&d) {
            left -= 1;
        }
    }
    Ok((d as f64).into())
}
fn days360(a: f64, b: f64, european: bool) -> f64 {
    let (x, y) = (ymd(a), ymd(b));
    let (mut d1, mut d2) = (x.d, y.d);
    if european {
        d1 = d1.min(30);
        d2 = d2.min(30);
    } else {
        if d1 == 31 || (x.m == 2 && d1 == month_days(x.y, 2)) {
            d1 = 30;
        }
        if d2 == 31 && d1 >= 30 {
            d2 = 30;
        }
    }
    (y.y - x.y) as f64 * 360. + (y.m as f64 - x.m as f64) * 30. + d2 as f64 - d1 as f64
}
/// The serial of a Hijri date, found by stepping whole months.
pub fn from_hijri(y: i64, m: i64, d: i64) -> Option<f64> {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    if !(1..=9000).contains(&y) {
        return None;
    }
    let mut s =
        (serial(1900, 1, 1) + (y - 1318) as f64 * 354.36707 + (m as f64 - 9.) * 29.530588).round();
    for _ in 0..80 {
        let p = hijri(s);
        let diff = (y - p.y as i64) * 12 + m - p.m as i64;
        if diff == 0 {
            return Some(s - p.d as f64 + d as f64);
        }
        s += diff.signum() as f64 * (diff.abs() as f64 * 29.5).round().max(1.);
    }
    None
}

functions! {
    "NOW" (0, 0) Whole => |c, _| Ok(c.now.into());
    "TODAY" (0, 0) Whole => |c, _| Ok(c.now.floor().into());
    "DATE" (3, 3) All => |c, a| {
        let (mut y, m, d) = (a.int(c, 0)?, a.int(c, 1)?, a.int(c, 2)?);
        if (0..1900).contains(&y) { y += 1900; }
        if !(0..=9999).contains(&y) || m.abs() > 120_000 || d.abs() > 4_000_000 { return Err(Error::Num); }
        let s = serial(y, m, d);
        if !(0. ..2_958_466.).contains(&s) { return Err(Error::Num); }
        Ok(s.into())
    };
    "TIME" (3, 3) All => |c, a| {
        let t = (a.num(c, 0)?.floor() * 3600. + a.num(c, 1)?.floor() * 60. + a.num(c, 2)?.floor()) / 86400.;
        if t < 0. { return Err(Error::Num); }
        Ok((t - t.floor()).into())
    };
    "YEAR" (1, 1) All => |c, a| Ok((ymd(day(c, a, 0)?).y as f64).into());
    "MONTH" (1, 1) All => |c, a| Ok((ymd(day(c, a, 0)?).m as f64).into());
    "DAY" (1, 1) All => |c, a| Ok((ymd(day(c, a, 0)?).d as f64).into());
    "HOUR" (1, 1) All => |c, a| time(c, a, |s| s / 3600);
    "MINUTE" (1, 1) All => |c, a| time(c, a, |s| s / 60 % 60);
    "SECOND" (1, 1) All => |c, a| time(c, a, |s| s % 60);
    "DATEVALUE" (1, 1) All => |c, a| Ok(parse_date(&a.text(c, 0)?, c.book.day_first).ok_or(Error::Value)?.floor().into());
    "TIMEVALUE" (1, 1) All => |c, a| {
        let t = a.text(c, 0)?;
        let d = parse_time(&t).or_else(|| parse_date(&t, c.book.day_first)).ok_or(Error::Value)?;
        Ok((d - d.floor()).into())
    };
    "WEEKDAY" (1, 2) All => |c, a| {
        let d = ymd(day(c, a, 0)?).dow as i64;
        Ok((match a.num_or(c, 1, 1.)?.trunc() as i64 {
            1 => d + 1,
            2 => (d + 6) % 7 + 1,
            3 => (d + 6) % 7,
            t @ 11..=17 => (d - (t - 10) + 7) % 7 + 1,
            _ => return Err(Error::Num),
        } as f64).into())
    };
    "ISOWEEKNUM" (1, 1) All => |c, a| Ok(iso_week(day(c, a, 0)?).into());
    "WEEKNUM" (1, 2) All => |c, a| {
        let s = day(c, a, 0)?;
        let first = match a.num_or(c, 1, 1.)?.trunc() as i64 {
            21 => return Ok(iso_week(s).into()),
            1 => 0,
            2 => 1,
            t @ 11..=17 => (t - 10) % 7,
            _ => return Err(Error::Num),
        };
        let jan1 = serial(ymd(s).y as i64, 1, 1);
        let lead = (ymd(jan1).dow as i64 - first + 7) % 7;
        Ok((((s - jan1 + lead as f64) / 7.).floor() + 1.).into())
    };
    "EDATE" (2, 2) All => |c, a| Ok(add_months(day(c, a, 0)?, a.num(c, 1)?)?.into());
    "EOMONTH" (2, 2) All => |c, a| {
        let d = ymd(add_months(day(c, a, 0)?, a.num(c, 1)?)?);
        Ok(serial(d.y as i64, d.m as i64 + 1, 0).into())
    };
    "DAYS" (2, 2) All => |c, a| Ok((a.num(c, 0)?.floor() - a.num(c, 1)?.floor()).into());
    "DAYS360" (2, 3) All => |c, a| Ok(days360(day(c, a, 0)?, day(c, a, 1)?, a.flag(c, 2)?).into());
    "DATEDIF" (3, 3) All => |c, a| {
        let (s, e) = (day(c, a, 0)?, day(c, a, 1)?);
        if s > e { return Err(Error::Num); }
        let (x, y) = (ymd(s), ymd(e));
        let months = (y.y - x.y) as f64 * 12. + y.m as f64 - x.m as f64 - (y.d < x.d) as u8 as f64;
        Ok(match a.text(c, 2)?.to_uppercase().as_str() {
            "D" => e - s,
            "M" => months,
            "Y" => (months / 12.).floor(),
            "YM" => months % 12.,
            "MD" if y.d >= x.d => (y.d - x.d) as f64,
            "MD" => {
                let before = ymd(serial(y.y as i64, y.m as i64, 0));
                y.d as f64 - x.d as f64 + before.d as f64
            }
            "YD" => {
                let mut s = serial(y.y as i64, x.m as i64, x.d as i64);
                if s > e { s = serial(y.y as i64 - 1, x.m as i64, x.d as i64); }
                e - s
            }
            _ => return Err(Error::Num),
        }.into())
    };
    "NETWORKDAYS" (2, 3) Whole => |c, a| net_days(c, a, Value::Empty, a.get(2));
    "NETWORKDAYS.INTL" (2, 4) Whole => |c, a| net_days(c, a, a.value(c, 2), a.get(3));
    "WORKDAY" (2, 3) Whole => |c, a| work_day(c, a, Value::Empty, a.get(2));
    "WORKDAY.INTL" (2, 4) Whole => |c, a| work_day(c, a, a.value(c, 2), a.get(3));
    "YEARFRAC" (2, 3) All => |c, a| {
        let (p, q) = (day(c, a, 0)?, day(c, a, 1)?);
        let (s, e) = (p.min(q), p.max(q));
        Ok(match a.num_or(c, 2, 0.)?.trunc() as i64 {
            0 => days360(s, e, false) / 360.,
            4 => days360(s, e, true) / 360.,
            2 => (e - s) / 360.,
            3 => (e - s) / 365.,
            1 => {
                let (x, y) = (ymd(s), ymd(e));
                let near = y.y == x.y || (y.y == x.y + 1 && (y.m, y.d) <= (x.m, x.d));
                let year = if near {
                    // Within a year the length depends on whether a leap day falls inside.
                    let leap = (x.y..=y.y).any(|z| month_days(z, 2) == 29 && { let f = serial(z as i64, 2, 29); f >= s && f <= e }) || (y.y == x.y && month_days(x.y, 2) == 29);
                    if leap { 366. } else { 365. }
                } else {
                    (serial(y.y as i64 + 1, 1, 1) - serial(x.y as i64, 1, 1)) / (y.y - x.y + 1) as f64
                };
                (e - s) / year
            }
            _ => return Err(Error::Num),
        }.into())
    };
    "HIJRIYEAR" (1, 1) All => |c, a| Ok((hijri(day(c, a, 0)?).y as f64).into());
    "HIJRIMONTH" (1, 1) All => |c, a| Ok((hijri(day(c, a, 0)?).m as f64).into());
    "HIJRIDAY" (1, 1) All => |c, a| Ok((hijri(day(c, a, 0)?).d as f64).into());
    "HIJRIDATE" (3, 3) All => |c, a| Ok(from_hijri(a.int(c, 0)?, a.int(c, 1)?, a.int(c, 2)?).ok_or(Error::Num)?.into());
    "HIJRI" (1, 2) All => |c, a| {
        let f = if a.has(1) { a.text(c, 1)? } else { "dd/mm/yyyy".into() };
        Ok(numfmt::number_text(day(c, a, 0)?, &format!("[$-hijri]{f}"), &numfmt::Options::default()).text.into())
    };
}
