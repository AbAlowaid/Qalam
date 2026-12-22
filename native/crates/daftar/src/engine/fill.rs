//! Extending a pattern of cells with the fill handle.
use super::book::Book;
use super::parse;
use super::sheet::Formula;
use super::value::*;
use warraq_chart::numfmt;

const LISTS: [&[&str]; 11] = [
    &[
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],
    &[
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ],
    &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    &[
        "يناير",
        "فبراير",
        "مارس",
        "أبريل",
        "مايو",
        "يونيو",
        "يوليو",
        "أغسطس",
        "سبتمبر",
        "أكتوبر",
        "نوفمبر",
        "ديسمبر",
    ],
    &[
        "كانون الثاني",
        "شباط",
        "آذار",
        "نيسان",
        "أيار",
        "حزيران",
        "تموز",
        "آب",
        "أيلول",
        "تشرين الأول",
        "تشرين الثاني",
        "كانون الأول",
    ],
    &[
        "محرم",
        "صفر",
        "ربيع الأول",
        "ربيع الآخر",
        "جمادى الأولى",
        "جمادى الآخرة",
        "رجب",
        "شعبان",
        "رمضان",
        "شوال",
        "ذو القعدة",
        "ذو الحجة",
    ],
    &[
        "الأحد",
        "الاثنين",
        "الثلاثاء",
        "الأربعاء",
        "الخميس",
        "الجمعة",
        "السبت",
    ],
    &["Q1", "Q2", "Q3", "Q4"],
    &["الربع الأول", "الربع الثاني", "الربع الثالث", "الربع الرابع"],
    &["الربع ١", "الربع ٢", "الربع ٣", "الربع ٤"],
];
fn listed(v: &Value) -> Option<(usize, i64)> {
    let Value::Text(t) = v else { return None };
    LISTS.iter().enumerate().find_map(|(l, x)| {
        x.iter()
            .position(|w| eq_text(w, t.trim()))
            .map(|i| (l, i as i64))
    })
}
/// Splits "Item 07" into its text, number, digit count and tail.
fn numbered(v: &Value) -> Option<(&str, i64, usize, &str)> {
    let Value::Text(t) = v else { return None };
    let end = t.rfind(|c: char| c.is_ascii_digit())? + 1;
    let start = t[..end]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
    Some((
        &t[..start],
        t[start..end].parse().ok()?,
        end - start,
        &t[end..],
    ))
}
/// Continues a list of values. `values` runs in the direction of the fill.
pub fn extend(values: &[Value], n: usize, dates: bool) -> Vec<Value> {
    let k = values.len();
    let step = |a: f64, b: f64| if k > 1 { (b - a) / (k - 1) as f64 } else { 1. };
    let all = || 1..=n;
    if let Some(v) = values.iter().map(Value::num).collect::<Option<Vec<f64>>>() {
        if k > 1 || dates {
            let (d, last) = (step(v[0], v[k - 1]), v[k - 1]);
            return all()
                .map(|i| {
                    Value::Num(
                        format!("{:.13e}", last + d * i as f64)
                            .parse()
                            .unwrap_or(last),
                    )
                })
                .collect();
        }
    }
    if let Some(v) = values.iter().map(listed).collect::<Option<Vec<_>>>() {
        if v.iter().all(|x| x.0 == v[0].0) {
            let (d, l) = (step(v[0].1 as f64, v[k - 1].1 as f64), LISTS[v[0].0]);
            return all()
                .map(|i| {
                    l[((v[k - 1].1 as f64 + d * i as f64).round() as i64).rem_euclid(l.len() as i64)
                        as usize]
                        .into()
                })
                .collect();
        }
    }
    if let Some(v) = values.iter().map(numbered).collect::<Option<Vec<_>>>() {
        if v.iter().all(|x| (x.0, x.3) == (v[0].0, v[0].3)) {
            let d = step(v[0].1 as f64, v[k - 1].1 as f64);
            return all()
                .map(|i| {
                    let n = (v[k - 1].1 as f64 + d * i as f64).max(0.) as i64;
                    format!("{}{:0w$}{}", v[0].0, n, v[0].3, w = v[0].2).into()
                })
                .collect();
        }
    }
    (0..n).map(|i| values[i % k].clone()).collect()
}
impl Book {
    /// Extends `src` over `dst`, which contains it and grows in one direction.
    pub fn fill(&mut self, i: usize, src: Range, dst: Range, copy_only: bool) {
        let down = dst.rows() != src.rows();
        let forward = if down {
            dst.r2 > src.r2
        } else {
            dst.c2 > src.c2
        };
        let (lines, len, extra) = if down {
            (src.cols(), src.rows(), dst.rows() - src.rows())
        } else {
            (src.rows(), src.cols(), dst.cols() - src.cols())
        };
        if extra == 0 {
            return;
        }
        for line in 0..lines {
            // Place of the k-th cell from the start of the pattern, in the direction of the fill.
            let place = |k: u32| match (down, forward) {
                (true, true) => cell(src.r1 + k, src.c1 + line),
                (true, false) => cell(src.r2 - k, src.c1 + line),
                (false, true) => cell(src.r1 + line, src.c1 + k),
                (false, false) => cell(src.r1 + line, src.c2 - k),
            };
            let s = &self.sheets[i];
            let from: Vec<_> = (0..len)
                .map(place)
                .map(|x| {
                    (
                        x,
                        s.value(x.r, x.c),
                        s.formula(x.r, x.c).cloned(),
                        s.style(x.r, x.c),
                    )
                })
                .collect();
            let dates = from
                .iter()
                .any(|x| numfmt::is_date(self.styles.get(x.3).code()));
            let series = !copy_only && from.iter().all(|x| x.2.is_none() && !x.1.is_empty());
            let made = series.then(|| {
                let v: Vec<Value> = from.iter().map(|x| x.1.clone()).collect();
                if !forward
                    && len == 1
                    && (dates || listed(&v[0]).is_some() || numbered(&v[0]).is_some())
                {
                    // One value filled backwards counts down.
                    let ahead = extend(&v, 1, dates);
                    let mut back = v.clone();
                    back.insert(0, ahead[0].clone());
                    return extend(&back, extra as usize, dates);
                }
                extend(&v, extra as usize, dates)
            });
            let s = self.sheet_mut(i);
            for k in 0..extra {
                let to = place(len + k);
                let (at, v, f, style) = &from[(k % len) as usize];
                match f {
                    Some(f) => {
                        let e = f.parsed().expr.as_ref().ok();
                        let new = e.and_then(|e| {
                            parse::offset(
                                &f.text,
                                e,
                                to.r as i64 - at.r as i64,
                                to.c as i64 - at.c as i64,
                            )
                        });
                        s.set_value(to.r, to.c, Value::Empty);
                        s.set_formula(
                            to.r,
                            to.c,
                            Some(new.map_or_else(|| f.clone(), |t| Formula::new(&t))),
                        );
                    }
                    None => {
                        s.set_formula(to.r, to.c, None);
                        s.set_value(
                            to.r,
                            to.c,
                            made.as_ref()
                                .map_or_else(|| v.clone(), |m| m[k as usize].clone()),
                        );
                    }
                }
                s.set_style(to.r, to.c, *style);
            }
        }
    }
}
