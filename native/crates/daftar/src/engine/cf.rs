//! Conditional formats and data validation.
use super::book::Book;
use super::calc::{once, with_cx};
use super::eval::{Cache, V};
use super::input;
use super::parse;
use super::sheet::*;
use super::style::Overlay;
use super::value::*;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use warraq_chart::date::{serial, ymd};

pub const ICON_SETS: [&str; 16] = [
    "3Arrows",
    "3ArrowsGray",
    "3Flags",
    "3TrafficLights1",
    "3TrafficLights2",
    "3Signs",
    "3Symbols",
    "3Symbols2",
    "4Arrows",
    "4ArrowsGray",
    "4Rating",
    "4TrafficLights",
    "5Arrows",
    "5ArrowsGray",
    "5Rating",
    "5Quarters",
];
pub fn icon_count(set: &str) -> usize {
    set.bytes()
        .next()
        .filter(|b| (b'3'..=b'5').contains(b))
        .map_or(3, |b| (b - b'0') as usize)
}

/// What the rules add to one cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub style: Overlay,
    /// Start and end of the bar as fractions, its colour, and whether the value is negative.
    pub bar: Option<(f32, f32, u32, bool)>,
    /// Icon set, position from the lowest, and the number of icons.
    pub icon: Option<(String, usize, usize)>,
    pub hide_value: bool,
}
struct Stats {
    nums: Vec<f64>,
    counts: HashMap<String, u32>,
    mean: f64,
}
fn text_key(v: &Value) -> String {
    match v {
        Value::Text(t) => t.to_lowercase(),
        v => v.text().to_string(),
    }
}
fn percentile(v: &[f64], p: f64) -> f64 {
    let h = (v.len().max(1) - 1) as f64 * p.clamp(0., 100.) / 100.;
    let lo = h.floor() as usize;
    let at = |i: usize| v.get(i).or(v.last()).copied().unwrap_or(0.);
    at(lo) + (h - lo as f64) * (at(lo + 1) - at(lo))
}
fn blend(a: u32, b: u32, t: f64) -> u32 {
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 255) as f64, (b >> s & 255) as f64);
        ((x + (y - x) * t.clamp(0., 1.)).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// The rules of one sheet, ready to apply. Built again after every change.
pub struct Rules {
    rules: Vec<(Rule, OnceCell<Stats>)>,
    cache: RefCell<Cache>,
    known: RefCell<HashMap<(usize, u8, u32, u32), Value>>,
    exprs: RefCell<HashMap<String, Option<Arc<parse::Expr>>>>,
    sheet: usize,
    today: f64,
}
impl Rules {
    pub fn new(b: &Book, sheet: usize) -> Rules {
        let mut rules: Vec<_> = b.sheets[sheet]
            .rules
            .iter()
            .filter(|r| !r.ranges.is_empty())
            .cloned()
            .map(|r| (r, OnceCell::new()))
            .collect();
        rules.sort_by_key(|r| r.0.priority);
        Rules {
            rules,
            cache: Default::default(),
            known: Default::default(),
            exprs: Default::default(),
            sheet,
            today: now().floor(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
    fn eval(&self, b: &Book, i: usize, which: u8, f: &str, r: u32, c: u32) -> Value {
        if let Some(v) = self.known.borrow().get(&(i, which, r, c)) {
            return v.clone();
        }
        let g = self.rules[i].0.ranges[0];
        let f = f.trim_start_matches('=');
        let base = self
            .exprs
            .borrow_mut()
            .entry(f.to_string())
            .or_insert_with(|| parse::parse(f).ok().map(Arc::new))
            .clone();
        let v = match base {
            None => Error::Name.into(),
            Some(e) => {
                let moved = parse::offset(f, &e, r as i64 - g.r1 as i64, c as i64 - g.c1 as i64)
                    .and_then(|t| parse::parse(&t).ok());
                once(
                    b,
                    &self.cache,
                    self.sheet,
                    cell(r, c),
                    moved.as_ref().unwrap_or(&e),
                )
            }
        };
        self.known.borrow_mut().insert((i, which, r, c), v.clone());
        v
    }
    fn stats(&self, b: &Book, i: usize) -> &Stats {
        let (rule, stats) = &self.rules[i];
        stats.get_or_init(|| {
            let (mut nums, mut counts) = (vec![], HashMap::new());
            let words = matches!(rule.test, Test::Repeat { .. });
            for g in &rule.ranges {
                b.sheets[self.sheet].each_value(*g, |_, _, v| {
                    nums.extend(v.num());
                    if words {
                        *counts.entry(text_key(v)).or_insert(0) += 1;
                    }
                    true
                });
            }
            nums.sort_by(f64::total_cmp);
            let mean = nums.iter().sum::<f64>() / nums.len().max(1) as f64;
            Stats { nums, counts, mean }
        })
    }
    fn point(&self, b: &Book, i: usize, which: u8, p: &Point, r: u32, c: u32) -> f64 {
        let st = self.stats(b, i);
        let (lo, hi) = (
            st.nums.first().copied().unwrap_or(0.),
            st.nums.last().copied().unwrap_or(0.),
        );
        let n = || p.val.trim().parse().unwrap_or(0.);
        match p.kind {
            PointKind::Min => lo,
            PointKind::Max => hi,
            PointKind::Num if p.val.trim().parse::<f64>().is_ok() => n(),
            PointKind::Percent => lo + (hi - lo) * n() / 100.,
            PointKind::Percentile => percentile(&st.nums, n()),
            PointKind::Num | PointKind::Formula => {
                self.eval(b, i, which, &p.val, r, c).num().unwrap_or(0.)
            }
        }
    }
    pub fn at(&self, b: &Book, r: u32, c: u32, v: &Value) -> Option<Look> {
        let mut out: Option<Look> = None;
        for (i, (rule, _)) in self.rules.iter().enumerate() {
            if !rule.ranges.iter().any(|g| g.has(r, c)) {
                continue;
            }
            let hit = match &rule.test {
                Test::Cell { op, a, b: f2 } => {
                    let x = self.eval(b, i, 0, a, r, c);
                    if v.is_empty() {
                        *op == Cmp::Equal && (x.is_blank() || x.num() == Some(0.))
                    } else {
                        let ord = |y: &Value| compare(v, y);
                        match op {
                            Cmp::Between | Cmp::NotBetween => {
                                let y = self.eval(b, i, 1, f2, r, c);
                                (ord(&x).is_ge() && ord(&y).is_le()) == (*op == Cmp::Between)
                            }
                            _ if !v.same_type(&x) => *op == Cmp::NotEqual,
                            Cmp::Equal => ord(&x).is_eq(),
                            Cmp::NotEqual => ord(&x).is_ne(),
                            Cmp::Greater => ord(&x).is_gt(),
                            Cmp::Less => ord(&x).is_lt(),
                            Cmp::GreaterEqual => ord(&x).is_ge(),
                            Cmp::LessEqual => ord(&x).is_le(),
                        }
                    }
                }
                Test::Expr(f) => self.eval(b, i, 0, f, r, c).to_bool() == Ok(true),
                Test::Text { op, text } => {
                    let (s, t) = (v.text().to_lowercase(), text.to_lowercase());
                    match op {
                        TextOp::Contains => s.contains(&t),
                        TextOp::NotContains => !s.contains(&t),
                        TextOp::Begins => s.starts_with(&t),
                        TextOp::Ends => s.ends_with(&t),
                    }
                }
                Test::Blank(yes) => v.is_blank() == *yes,
                Test::Error(yes) => v.error().is_some() == *yes,
                Test::Repeat { unique } => {
                    !v.is_empty()
                        && (self
                            .stats(b, i)
                            .counts
                            .get(&text_key(v))
                            .copied()
                            .unwrap_or(0)
                            > 1)
                            != *unique
                }
                Test::Top {
                    rank,
                    percent,
                    bottom,
                } => v.num().is_some_and(|n| {
                    let s = &self.stats(b, i).nums;
                    let k = if *percent {
                        (s.len() * *rank as usize / 100).max(1)
                    } else {
                        *rank as usize
                    }
                    .clamp(1, s.len().max(1));
                    if *bottom {
                        s.get(k - 1).is_some_and(|x| n <= *x)
                    } else {
                        s.get(s.len() - k).is_some_and(|x| n >= *x)
                    }
                }),
                Test::Average { below } => v.num().is_some_and(|n| {
                    if *below {
                        n < self.stats(b, i).mean
                    } else {
                        n > self.stats(b, i).mean
                    }
                }),
                Test::When(p) => v
                    .num()
                    .is_some_and(|n| in_period(*p, n.floor(), self.today)),
                Test::Scale { points, colors } => {
                    if let (Some(n), true) =
                        (v.num(), points.len() >= 2 && points.len() == colors.len())
                    {
                        let at: Vec<f64> = points
                            .iter()
                            .enumerate()
                            .map(|(k, p)| self.point(b, i, k as u8, p, r, c))
                            .collect();
                        let k = (1..at.len() - 1)
                            .find(|k| n <= at[*k])
                            .unwrap_or(at.len() - 1);
                        let t = if at[k] == at[k - 1] {
                            1.
                        } else {
                            (n - at[k - 1]) / (at[k] - at[k - 1])
                        };
                        let o = out.get_or_insert_default();
                        o.style.fill = o.style.fill.or(Some(blend(colors[k - 1], colors[k], t)));
                    }
                    false
                }
                Test::Bar {
                    low,
                    high,
                    color,
                    show,
                } => {
                    if let Some(n) = v.num() {
                        let min = self.stats(b, i).nums.first().copied().unwrap_or(0.);
                        let (mut lo, mut hi) = (
                            self.point(b, i, 0, low, r, c),
                            self.point(b, i, 1, high, r, c),
                        );
                        lo = if min < 0. { lo.min(min) } else { lo };
                        hi = if hi == lo { lo + 1. } else { hi };
                        let at = |x: f64| ((x - lo) / (hi - lo)).clamp(0., 1.) as f32;
                        let axis = if lo < 0. { at(0.) } else { 0. };
                        let o = out.get_or_insert_default();
                        o.bar = o
                            .bar
                            .or(Some((axis.min(at(n)), axis.max(at(n)), *color, n < 0.)));
                        o.hide_value |= !show;
                    }
                    false
                }
                Test::Icons {
                    set,
                    points,
                    reverse,
                    show,
                } => {
                    if let Some(n) = v.num() {
                        let count = icon_count(set);
                        let k = (1..count).rev().find(|k| match points.get(*k) {
                            Some(p) => {
                                let x = self.point(b, i, *k as u8, p, r, c);
                                if p.gte {
                                    n >= x
                                } else {
                                    n > x
                                }
                            }
                            None => {
                                n >= self.point(
                                    b,
                                    i,
                                    9,
                                    &Point {
                                        kind: PointKind::Percent,
                                        val: (100 * k / count).to_string(),
                                        gte: true,
                                    },
                                    r,
                                    c,
                                )
                            }
                        });
                        let k = k.unwrap_or(0);
                        let o = out.get_or_insert_default();
                        if o.icon.is_none() {
                            o.icon = Some((
                                set.clone(),
                                if *reverse { count - 1 - k } else { k },
                                count,
                            ));
                        }
                        o.hide_value |= !show;
                    }
                    false
                }
            };
            if hit {
                out.get_or_insert_default().style.under(&rule.look);
                if rule.stop {
                    break;
                }
            }
        }
        out
    }
}
fn in_period(p: Period, d: f64, today: f64) -> bool {
    let week = |x: f64| ((x - 1.) / 7.).floor();
    let month = |x: f64, k: i64| {
        let t = ymd(x);
        let a = serial(t.y as i64, t.m as i64 + k, 1);
        (a, serial(t.y as i64, t.m as i64 + k + 1, 1))
    };
    let inside = |(a, b): (f64, f64)| d >= a && d < b;
    match p {
        Period::Today => d == today,
        Period::Yesterday => d == today - 1.,
        Period::Tomorrow => d == today + 1.,
        Period::Last7Days => d > today - 7. && d <= today,
        Period::LastWeek => week(d) == week(today) - 1.,
        Period::ThisWeek => week(d) == week(today),
        Period::NextWeek => week(d) == week(today) + 1.,
        Period::LastMonth => inside(month(today, -1)),
        Period::ThisMonth => inside(month(today, 0)),
        Period::NextMonth => inside(month(today, 1)),
    }
}

impl Sheet {
    pub fn check_at(&self, r: u32, c: u32) -> Option<&Check> {
        self.checks
            .iter()
            .rev()
            .find(|d| d.kind != CheckKind::Any && d.ranges.iter().any(|g| g.has(r, c)))
    }
}
/// The choices of a list rule.
pub fn list_items(b: &Book, i: usize, d: &Check, r: u32, c: u32) -> Vec<String> {
    let f = d.a.trim();
    if let Some(t) = f.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return t
            .split([',', '،', ';'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    let Ok(e) = parse::parse(f.trim_start_matches('=')) else {
        return f
            .split([',', '،'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    };
    let mut out: Vec<String> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut add = |t: String| {
        if !t.is_empty() && out.len() < 5000 && seen.insert(t.clone()) {
            out.push(t);
        }
    };
    with_cx(b, i, cell(r, c), |cx| match cx.eval(&e) {
        V::Ref(a) => {
            let s = &b.sheets[a.sheet];
            if let Some(g) = s.clamp(a.range) {
                g.cells()
                    .take(100_000)
                    .for_each(|(r, c)| add(b.text(s, r, c)));
            }
        }
        V::Arr(a) => a.data.iter().for_each(|v| add(v.text().to_string())),
        _ => {}
    });
    out
}
/// Tests typed text against the rule of a cell. Returns the message to show and whether the entry is refused.
pub fn check(b: &Book, i: usize, r: u32, c: u32, text: &str, ar: bool) -> Option<(String, bool)> {
    let d = b.sheets[i].check_at(r, c)?;
    if text.starts_with('=') && d.kind != CheckKind::Custom {
        return None;
    }
    let fail = || {
        let m = if !d.error.is_empty() {
            d.error.clone()
        } else if ar {
            format!(
                "هذه القيمة غير مسموح بها في \u{2066}{}\u{2069}.",
                cell_name(r, c)
            )
        } else {
            format!("This value isn't allowed in {}.", cell_name(r, c))
        };
        Some((
            if d.error_title.is_empty() {
                m
            } else {
                format!("{}: {m}", d.error_title)
            },
            d.stop,
        ))
    };
    if text.is_empty() {
        return if d.blank { None } else { fail() };
    }
    let v = input::read(text, "General", b.day_first).map_or_else(|_| text.into(), |p| p.value);
    let base = d.ranges.first()?;
    let eval = |f: &str| {
        let f = f.trim_start_matches('=');
        let Ok(e) = parse::parse(f) else {
            return Value::Err(Error::Name);
        };
        let moved = parse::offset(f, &e, r as i64 - base.r1 as i64, c as i64 - base.c1 as i64)
            .and_then(|t| parse::parse(&t).ok());
        once(
            b,
            &RefCell::default(),
            i,
            cell(r, c),
            moved.as_ref().unwrap_or(&e),
        )
    };
    let within = |x: f64| {
        let n = |f: &str| {
            if f.trim().is_empty() {
                0.
            } else {
                parse_number(f)
                    .or_else(|| parse_date(f, b.day_first))
                    .or_else(|| parse_time(f))
                    .unwrap_or_else(|| eval(f).to_num().unwrap_or(f64::NAN))
            }
        };
        let (lo, hi) = (n(&d.a), if d.op.needs_two() { n(&d.b) } else { 0. });
        match d.op {
            Cmp::Between => x >= lo && x <= hi,
            Cmp::NotBetween => x < lo || x > hi,
            Cmp::Equal => x == lo,
            Cmp::NotEqual => x != lo,
            Cmp::Greater => x > lo,
            Cmp::Less => x < lo,
            Cmp::GreaterEqual => x >= lo,
            Cmp::LessEqual => x <= lo,
        }
    };
    let ok = match d.kind {
        CheckKind::Any => true,
        CheckKind::List => list_items(b, i, d, r, c)
            .iter()
            .any(|t| eq_text(t, text.trim())),
        CheckKind::Whole => v.num().is_some_and(|n| n.fract() == 0. && within(n)),
        CheckKind::Decimal | CheckKind::Date | CheckKind::Time => v.num().is_some_and(within),
        CheckKind::Length => within(text.chars().count() as f64),
        CheckKind::Custom => {
            // The rule may read the cell itself, so it runs on a copy that holds the new value.
            let mut copy = b.clone();
            let _ = copy.put(i, r, c, text);
            let f = d.a.trim_start_matches('=');
            let moved = parse::offset_text(f, r as i64 - base.r1 as i64, c as i64 - base.c1 as i64);
            parse::parse(&moved).is_ok_and(|e| {
                once(&copy, &RefCell::default(), i, cell(r, c), &e).to_bool() == Ok(true)
            })
        }
    };
    if ok {
        None
    } else {
        fail()
    }
}
