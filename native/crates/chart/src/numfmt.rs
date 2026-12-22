//! Excel number format codes, plus Arabic month names, Arabic-Indic digits and Hijri dates.
use crate::date::{hijri, ymd};
use std::{borrow::Cow, cell::RefCell, collections::HashMap, rc::Rc};

pub const MONTHS_EN: [&str; 12] = [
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
];
pub const MONTHS_AR: [&str; 12] = [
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
];
pub const MONTHS_HIJRI: [&str; 12] = [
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
];
const MONTHS_HIJRI_EN: [&str; 12] = [
    "Muharram",
    "Safar",
    "Rabi' I",
    "Rabi' II",
    "Jumada I",
    "Jumada II",
    "Rajab",
    "Sha'ban",
    "Ramadan",
    "Shawwal",
    "Dhu al-Qi'dah",
    "Dhu al-Hijjah",
];
pub const DAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
pub const DAYS_AR: [&str; 7] = [
    "الأحد",
    "الاثنين",
    "الثلاثاء",
    "الأربعاء",
    "الخميس",
    "الجمعة",
    "السبت",
];
const PALETTE: [u32; 8] = [
    0x000000, 0xFFFFFF, 0xD12B2B, 0x0C8A3B, 0x1E50D0, 0xB8860B, 0xB0229E, 0x0A8A99,
];
/// Marks where `* ` padding goes until the text is finished.
const FILL: char = '\u{f8f0}';

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Lit(String),
    Digit(char),
    Dot,
    Comma,
    Percent,
    Text,
    Exp(bool),
    General,
    AmPm {
        lower: bool,
        long: bool,
    },
    /// Unit (`n` is minutes) and repeat count.
    Part(char, usize),
    Elapsed(char, usize),
    Slash,
    SubSec(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Num,
    Date,
    Text,
    Lit,
}
#[derive(Debug)]
struct Section {
    cond: Option<(&'static str, f64)>,
    color: Option<u32>,
    toks: Vec<Tok>,
    kind: Kind,
    hijri: bool,
    arabic: bool,
    digits: bool,
    ampm: bool,
    general: bool,
    frac: bool,
}
#[derive(Debug)]
pub struct Format {
    sections: Vec<Section>,
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Longest text for the General format.
    pub max_len: usize,
    /// Arabic month and day names.
    pub arabic: bool,
    /// Arabic-Indic digits everywhere.
    pub arabic_digits: bool,
}
impl Default for Options {
    fn default() -> Self {
        Options {
            max_len: 11,
            arabic: false,
            arabic_digits: false,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    pub color: Option<u32>,
    pub error: bool,
    /// Byte offset where `* ` stretches the text to the cell width.
    pub fill: Option<usize>,
}
fn split_sections(code: &str) -> Vec<String> {
    let (mut out, mut cur, mut q, mut br) = (vec![], String::new(), false, false);
    let mut it = code.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' if !q => {
                cur.push(c);
                cur.extend(it.next());
                continue;
            }
            '"' => q = !q,
            '[' if !q => br = true,
            ']' if !q => br = false,
            ';' if !q && !br => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c)
    }
    out.push(cur);
    out
}
fn starts_ci(s: &[char], p: &str) -> bool {
    s.len() >= p.len()
        && s.iter()
            .zip(p.chars())
            .all(|(a, b)| a.eq_ignore_ascii_case(&b))
}
fn section(src: &str) -> Section {
    let s: Vec<char> = src.chars().collect();
    let mut o = Section {
        cond: None,
        color: None,
        toks: vec![],
        kind: Kind::Num,
        hijri: false,
        arabic: false,
        digits: false,
        ampm: false,
        general: false,
        frac: false,
    };
    fn lit(t: &mut Vec<Tok>, s: impl AsRef<str>) {
        match t.last_mut() {
            Some(Tok::Lit(l)) => l.push_str(s.as_ref()),
            _ => t.push(Tok::Lit(s.as_ref().into())),
        }
    }
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        match c {
            '"' => {
                let e = s[i + 1..]
                    .iter()
                    .position(|c| *c == '"')
                    .map_or(s.len(), |p| i + 1 + p);
                lit(&mut o.toks, s[i + 1..e].iter().collect::<String>());
                i = e + 1
            }
            '\\' => {
                if let Some(c) = s.get(i + 1) {
                    lit(&mut o.toks, c.to_string())
                }
                i += 2
            }
            '_' => {
                lit(&mut o.toks, " ");
                i += 2
            }
            '*' => {
                lit(&mut o.toks, FILL.to_string());
                i += 2
            }
            '[' => {
                let Some(e) = s[i..].iter().position(|c| *c == ']').map(|p| i + p) else {
                    i += 1;
                    continue;
                };
                let body: String = s[i + 1..e].iter().collect();
                i = e + 1;
                let low = body.to_lowercase();
                let named = match low.as_str() {
                    "black" => 0,
                    "white" => 1,
                    "red" => 2,
                    "green" => 3,
                    "blue" => 4,
                    "yellow" => 5,
                    "magenta" => 6,
                    "cyan" => 7,
                    _ => 99,
                };
                if named < 8 {
                    o.color = Some(PALETTE[named]);
                } else if let Some(n) = low
                    .strip_prefix("color")
                    .and_then(|n| n.trim().parse::<usize>().ok())
                {
                    o.color = Some(PALETTE[n.wrapping_sub(1) % 8]);
                } else if let Some((op, v)) = ["<=", ">=", "<>", "<", ">", "="]
                    .iter()
                    .find_map(|op| Some((*op, body.strip_prefix(op)?.trim().parse().ok()?)))
                {
                    o.cond = Some((op, v));
                } else if !low.is_empty()
                    && ['h', 'm', 's'].iter().any(|u| low.chars().all(|c| c == *u))
                {
                    o.toks
                        .push(Tok::Elapsed(low.chars().next().unwrap_or('h'), low.len()));
                    o.kind = Kind::Date;
                } else if let Some(rest) = body.strip_prefix('$') {
                    let (sym, loc) = rest.split_once('-').unwrap_or((rest, ""));
                    let loc = loc.to_lowercase();
                    o.hijri |= loc.contains("hijri");
                    let digit_tag = loc == "arab" || loc.contains("digit");
                    o.arabic |= !digit_tag
                        && ((loc.starts_with("ar")
                            && !loc.contains("hijri")
                            && !loc.ends_with("arab"))
                            || loc.split([',', ' ']).any(|p| p == "ar"));
                    o.digits |= digit_tag;
                    // Windows language ids: x01 is any Arabic, 17xxxxx is Hijri, 20xxxxx is Arabic-Indic digits.
                    if let Ok(id) = u32::from_str_radix(&loc, 16) {
                        if loc.len() >= 3 {
                            o.arabic |= id & 0xff == 1;
                            o.hijri |= matches!(id >> 16 & 0xff, 6 | 0x17);
                            o.digits |= id >> 24 == 2;
                        }
                    }
                    if !sym.is_empty() {
                        lit(&mut o.toks, sym)
                    }
                }
            }
            '0' | '#' | '?' => {
                o.toks.push(Tok::Digit(c));
                i += 1
            }
            '.' | ',' | '%' | '/' => {
                o.toks.push(match c {
                    '.' => Tok::Dot,
                    ',' => Tok::Comma,
                    '%' => Tok::Percent,
                    _ => Tok::Slash,
                });
                i += 1
            }
            '@' => {
                o.toks.push(Tok::Text);
                o.kind = Kind::Text;
                i += 1
            }
            'E' | 'e'
                if matches!(s.get(i + 1), Some('+' | '-'))
                    && matches!(s.get(i + 2), Some('0' | '#' | '?')) =>
            {
                o.toks.push(Tok::Exp(s[i + 1] == '+'));
                i += 2
            }
            _ if starts_ci(&s[i..], "general") => {
                o.toks.push(Tok::General);
                o.general = true;
                i += 7
            }
            _ if starts_ci(&s[i..], "am/pm") || starts_ci(&s[i..], "a/p") => {
                let long = starts_ci(&s[i..], "am/pm");
                o.toks.push(Tok::AmPm {
                    lower: c.is_ascii_lowercase(),
                    long,
                });
                o.ampm = true;
                o.kind = Kind::Date;
                i += if long { 5 } else { 3 }
            }
            'y' | 'm' | 'd' | 'h' | 's' | 'Y' | 'M' | 'D' | 'H' | 'S' => {
                let n = s[i..]
                    .iter()
                    .take_while(|x| x.eq_ignore_ascii_case(&c))
                    .count();
                o.toks.push(Tok::Part(c.to_ascii_lowercase(), n));
                o.kind = Kind::Date;
                i += n
            }
            c => {
                lit(&mut o.toks, c.to_string());
                i += 1
            }
        }
    }
    let t = &mut o.toks;
    let mut k = 0;
    while k + 2 < t.len() {
        if matches!(t[k], Tok::Part('s', _) | Tok::Elapsed('s', _)) && t[k + 1] == Tok::Dot {
            let n = t[k + 2..]
                .iter()
                .take_while(|x| **x == Tok::Digit('0'))
                .count();
            if n > 0 {
                t.splice(k + 1..k + 2 + n, [Tok::SubSec(n.min(9))]);
            }
        }
        k += 1
    }
    match o.kind {
        Kind::Date => {
            for k in 0..t.len() {
                if let Tok::Part('m', n) = t[k] {
                    let is = |x: Option<&Tok>, u: char| matches!(x, Some(Tok::Part(v, _) | Tok::Elapsed(v, _)) if *v == u);
                    let word = |x: &&Tok| !matches!(x, Tok::Lit(_));
                    if is(t[..k].iter().rev().find(word), 'h')
                        || is(t[k + 1..].iter().find(word), 's')
                    {
                        t[k] = Tok::Part('n', n)
                    }
                }
            }
            for x in t.iter_mut() {
                let l = match x {
                    Tok::Dot => ".",
                    Tok::Comma => ",",
                    Tok::Slash => "/",
                    Tok::Digit('0') => "0",
                    Tok::Digit(_) => "",
                    Tok::Percent => "%",
                    _ => continue,
                };
                *x = Tok::Lit(l.into())
            }
        }
        Kind::Num => {
            let digits = t.iter().any(|x| matches!(x, Tok::Digit(_)));
            if digits && t.contains(&Tok::Slash) {
                o.frac = true
            } else {
                for x in t.iter_mut() {
                    if *x == Tok::Slash {
                        *x = Tok::Lit("/".into())
                    }
                }
                if !digits && !o.general {
                    o.kind = Kind::Lit
                }
            }
        }
        _ => {}
    }
    o
}
thread_local!(static CACHE: RefCell<HashMap<String, Rc<Format>>> = RefCell::default());
pub fn compile(code: &str) -> Rc<Format> {
    CACHE.with(|c| {
        if let Some(f) = c.borrow().get(code) {
            return f.clone();
        }
        let src = if code.is_empty() { "General" } else { code };
        let f = Rc::new(Format {
            sections: split_sections(src)
                .iter()
                .take(4)
                .map(|s| section(s))
                .collect(),
        });
        let mut c = c.borrow_mut();
        if c.len() > 2000 {
            c.clear()
        }
        c.insert(code.into(), f.clone());
        f
    })
}
pub fn is_date(code: &str) -> bool {
    !is_general(code) && compile(code).sections.iter().any(|s| s.kind == Kind::Date)
}
pub fn is_general(code: &str) -> bool {
    code.is_empty() || code == "General"
}
impl Format {
    fn pick(&self, n: f64) -> (&Section, bool) {
        let s = &self.sections;
        let ok = |s: &Section| {
            s.cond.is_some_and(|(op, v)| match op {
                ">" => n > v,
                "<" => n < v,
                ">=" => n >= v,
                "<=" => n <= v,
                "=" => n == v,
                _ => n != v,
            })
        };
        if s.len() == 1 {
            return (&s[0], n < 0.);
        }
        if s[0].cond.is_some() || s[1].cond.is_some() {
            if ok(&s[0]) {
                return (&s[0], false);
            }
            if s.len() > 2 && ok(&s[1]) {
                return (&s[1], false);
            }
            if s.len() == 2 {
                return (&s[1], n < 0. && s[1].cond.is_none());
            }
            return (&s[2], n < 0.);
        }
        if n > 0. || (n == 0. && s.len() < 3) {
            (&s[0], false)
        } else if n < 0. {
            (&s[1], false)
        } else {
            (&s[2], false)
        }
    }
}
/// Rounds half away from zero on the shortest decimal form, so 1.005 gives 1.01.
pub fn round_half_up(x: f64, d: i32) -> f64 {
    if !x.is_finite() || d > 15 || (d >= 0 && x.fract() == 0.) {
        return x;
    }
    let up: f64 = format!("{:e}", x.abs())
        .split_once('e')
        .and_then(|(m, e)| format!("{m}e{}", e.parse::<i32>().ok()? + d).parse().ok())
        .unwrap_or(x);
    let r = format!("{}e{}", up.round(), -d).parse().unwrap_or(x);
    if x < 0. {
        -r
    } else {
        r
    }
}
fn exponent(s: String) -> String {
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let m = if m.contains('.') {
        m.trim_end_matches('0').trim_end_matches('.')
    } else {
        m
    };
    let e: i32 = e.parse().unwrap_or(0);
    format!("{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
}
/// Up to 15 significant digits, the form used when a number becomes text.
pub fn num_to_str(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".into();
    }
    if n == 0. {
        return "0".into();
    }
    if n.fract() == 0. && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let s = format!("{n:.14e}");
    if n.abs() >= 1e15 || n.abs() < 1e-9 {
        exponent(s)
    } else {
        s.parse::<f64>().unwrap_or(n).to_string()
    }
}
fn general(n: f64, max: usize) -> String {
    let a = n.abs();
    let s = num_to_str(n);
    if n == 0. || (s.len() <= max && a >= 1e-4) {
        return s;
    }
    if !(1e-4..1e11).contains(&a) {
        return exponent(format!("{n:.*e}", max.saturating_sub(6).min(5)));
    }
    let int = (a.log10().floor() as i32 + 1).max(1);
    let dec = (max as i32 - (n < 0.) as i32 - int - 1).max(0);
    let s = format!("{:.*}", dec as usize, round_half_up(n, dec));
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        s
    }
}
fn number(sec: &Section, x: f64, neg: bool) -> String {
    let t = &sec.toks;
    let is_d = |t: &Tok| matches!(t, Tok::Digit(_));
    let dot = t.iter().position(|x| *x == Tok::Dot);
    let first = t.iter().position(is_d).unwrap_or(usize::MAX);
    let last = t.iter().rposition(is_d).unwrap_or(0);
    let last_int = t[..dot.unwrap_or(t.len())]
        .iter()
        .rposition(is_d)
        .unwrap_or(0);
    let (mut scale, mut grouping) = (0, false);
    let mut comma_lit = vec![false; t.len()];
    for (i, k) in t.iter().enumerate() {
        if *k != Tok::Comma {
            continue;
        }
        let before = dot.is_none_or(|d| i < d);
        if first == usize::MAX || i < first {
            comma_lit[i] = true
        } else if i > last || (i > last_int && before) {
            scale += 1
        } else if i < last_int && before {
            grouping = true
        } else {
            comma_lit[i] = true
        }
    }
    let pct = t.iter().filter(|x| **x == Tok::Percent).count() as i32;
    let x = if pct == 0 && scale == 0 {
        x
    } else {
        // Shift the decimal text so 0.285 as a percentage stays exact.
        let k = pct * 2 - scale * 3;
        round_half_up(
            x * 10f64.powi(k),
            14 - (x.abs().max(1e-300).log10() as i32 + k).clamp(0, 14),
        )
    };
    let (mut int_t, mut dec_t, mut tail) = (vec![], vec![], vec![]);
    let mut exp = None;
    let mut phase = 0;
    for (i, k) in t.iter().enumerate() {
        match k {
            Tok::Exp(p) if exp.is_none() => {
                exp = Some(*p);
                phase = 2
            }
            Tok::Dot if phase == 0 => phase = 1,
            _ => match phase {
                0 => int_t.push((i, k)),
                1 => dec_t.push((i, k)),
                _ => tail.push((i, k)),
            },
        }
    }
    let count = |v: &[(usize, &Tok)]| v.iter().filter(|x| is_d(x.1)).count();
    let decs = count(&dec_t);
    let places = count(&int_t);
    let fixed = |v: f64| {
        let s = format!("{v:.decs$}");
        match s.split_once('.') {
            Some((a, b)) => (a.to_owned(), b.to_owned()),
            None => (s, String::new()),
        }
    };
    let mut exp_s = String::new();
    let (int, frac) = if let Some(plus) = exp {
        let mut e = if x == 0. { 0 } else { x.log10().floor() as i32 };
        let step = places.max(1) as i32;
        if places > 1 {
            e = e.div_euclid(step) * step
        }
        let mut m = round_half_up(if x == 0. { 0. } else { x / 10f64.powi(e) }, decs as i32);
        if m >= 10f64.powi(step) {
            m /= 10f64.powi(step);
            e += step
        }
        let sign = if e < 0 {
            "-"
        } else if plus {
            "+"
        } else {
            ""
        };
        exp_s = format!("{sign}{:0w$}", e.abs(), w = count(&tail));
        fixed(m)
    } else {
        let (a, b) = fixed(round_half_up(x, decs as i32));
        (if a == "0" { String::new() } else { a }, b)
    };
    // (is digit, text)
    let mut out: Vec<(bool, Cow<str>)> = vec![];
    let mut j = 0;
    for (i, k) in &int_t {
        match k {
            Tok::Digit(d) => {
                let at = int.len() as i64 - (places - j) as i64;
                if j == 0 && int.len() > places {
                    for c in int[..=int.len() - places].chars() {
                        out.push((true, c.to_string().into()))
                    }
                } else if at >= 0 {
                    out.push((true, int[at as usize..at as usize + 1].to_owned().into()))
                } else {
                    match d {
                        '0' => out.push((true, "0".into())),
                        '?' => out.push((false, " ".into())),
                        _ => {}
                    }
                }
                j += 1
            }
            Tok::Lit(l) => out.push((false, l.as_str().into())),
            Tok::Percent => out.push((false, "%".into())),
            Tok::Comma if comma_lit[*i] => out.push((false, ",".into())),
            _ => {}
        }
    }
    let mut res = String::new();
    let mut left = out.iter().filter(|x| x.0).count();
    for (d, s) in &out {
        res.push_str(s);
        if *d {
            left -= 1;
            if grouping && left > 0 && left % 3 == 0 {
                res.push(',')
            }
        }
    }
    if dot.is_some() {
        let mut fd = String::new();
        let mut idx = 0;
        for (q, (_, k)) in dec_t.iter().enumerate() {
            match k {
                Tok::Digit(d) => {
                    let c = frac.as_bytes().get(idx).copied().unwrap_or(b'0') as char;
                    let zero_rest = frac.as_bytes()[idx.min(frac.len())..]
                        .iter()
                        .all(|b| *b == b'0');
                    idx += 1;
                    let forced = dec_t[q..].iter().any(|x| *x.1 == Tok::Digit('0'));
                    if *d == '0' || !zero_rest || forced {
                        fd.push(c)
                    } else if *d == '?' {
                        fd.push(' ')
                    }
                }
                Tok::Lit(l) => fd.push_str(l),
                Tok::Percent => fd.push('%'),
                _ => {}
            }
        }
        // Excel keeps the point in codes such as "0." too, but the web version drops it.
        if fd.contains(|c: char| c.is_ascii_digit()) {
            res.push('.')
        }
        res.push_str(&fd)
    }
    if exp.is_some() {
        res.push('E');
        res.push_str(&exp_s);
    }
    for (_, k) in &tail {
        match k {
            Tok::Lit(l) => res.push_str(l),
            Tok::Percent => res.push('%'),
            _ => {}
        }
    }
    if neg && res.contains(|c: char| ('1'..='9').contains(&c)) {
        res.insert(0, '-')
    }
    res
}
fn fraction(sec: &Section, x: f64, neg: bool) -> String {
    let t = &sec.toks;
    let si = t.iter().position(|x| *x == Tok::Slash).unwrap_or(0);
    let (num, den) = (&t[..si], &t[si + 1..]);
    let digits = |v: &[Tok]| v.iter().filter(|x| matches!(x, Tok::Digit(_))).count();
    let den_text: String = den
        .iter()
        .map(|x| match x {
            Tok::Lit(l) => l.chars().filter(char::is_ascii_digit).collect(),
            Tok::Digit('0') => "0".to_owned(),
            _ => String::new(),
        })
        .collect();
    let fixed: u32 = den_text.parse().unwrap_or(0).min(9999);
    let split = num
        .iter()
        .rposition(|x| matches!(x, Tok::Lit(l) if !l.is_empty() && l.trim().is_empty()));
    let whole_t = split.map_or(&num[..0], |s| &num[..s]);
    let num_t = split.map_or(num, |s| &num[s + 1..]);
    let has_whole = digits(whole_t) > 0;
    let mut whole = if has_whole { x.floor() } else { 0. };
    let frac = x - whole;
    let (mut bn, mut bd) = (0., 1.);
    if fixed > 0 {
        bd = fixed as f64;
        bn = (frac * bd).round()
    } else {
        let mut best = f64::INFINITY;
        for d in 1..10u32.pow(digits(den).clamp(1, 4) as u32) {
            let n = (frac * d as f64).round();
            let e = (frac - n / d as f64).abs();
            if e < best - 1e-12 {
                (best, bn, bd) = (e, n, d as f64)
            }
            if e < 1e-12 {
                break;
            }
        }
    }
    if has_whole && bn == bd {
        whole += 1.;
        bn = 0.
    }
    let (nw, dw) = (digits(num_t), digits(den).max(den_text.len()));
    let zero = num_t.contains(&Tok::Digit('0'));
    let ns = if zero {
        format!("{bn:0>nw$}")
    } else {
        format!("{bn:>nw$}")
    };
    let part = format!("{ns}/{bd:<dw$}");
    let sign = if neg { "-" } else { "" };
    if !has_whole {
        return format!("{sign}{part}");
    }
    let w = if whole == 0. && !whole_t.contains(&Tok::Digit('0')) {
        String::new()
    } else {
        whole.to_string()
    };
    if bn == 0. {
        let w = if w.is_empty() { "0" } else { &w };
        format!("{sign}{w}{}", " ".repeat(2 + nw + dw))
    } else if w.is_empty() {
        format!("{sign}{part}")
    } else {
        format!("{sign}{w} {part}")
    }
}
fn date(sec: &Section, v: f64, o: &Options) -> String {
    use std::fmt::Write;
    let ar = sec.arabic || o.arabic;
    let sub = sec
        .toks
        .iter()
        .find_map(|t| match t {
            Tok::SubSec(n) => Some(*n),
            _ => None,
        })
        .unwrap_or(0);
    let step = 10f64.powi(sub as i32);
    let mut day = v.floor();
    let mut secs = ((v - day) * 86400. * step).round() / step;
    if secs >= 86400. {
        day += 1.;
        secs -= 86400.
    }
    let h = (secs / 3600.) as u32;
    let (mi, s) = ((secs / 60.) as u32 % 60, secs as u32 % 60);
    let g = ymd(day);
    let q = if sec.hijri { hijri(day) } else { g };
    let dow = g.dow as usize;
    let month = (q.m as usize - 1).min(11);
    let names = match (sec.hijri, ar) {
        (true, true) => &MONTHS_HIJRI,
        (true, false) => &MONTHS_HIJRI_EN,
        (false, true) => &MONTHS_AR,
        _ => &MONTHS_EN,
    };
    let days = if ar { &DAYS_AR } else { &DAYS_EN };
    let mut out = String::new();
    let pad = |out: &mut String, v: u32, n: usize| {
        let _ = write!(out, "{v:0w$}", w = n.min(2));
    };
    for t in &sec.toks {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::AmPm { lower, long } => {
                let s = match (h >= 12, ar, long) {
                    (true, true, _) => "م",
                    (false, true, _) => "ص",
                    (true, _, true) => "PM",
                    (false, _, true) => "AM",
                    (true, ..) => "P",
                    (false, ..) => "A",
                };
                if *lower {
                    out.push_str(&s.to_ascii_lowercase())
                } else {
                    out.push_str(s)
                }
            }
            Tok::SubSec(n) => {
                let _ = write!(
                    out,
                    ".{:0n$}",
                    ((secs - secs.floor()) * step).round() as u64
                );
            }
            Tok::Elapsed(u, n) => {
                let k = match u {
                    'h' => 24.,
                    'm' => 1440.,
                    _ => 86400.,
                };
                // Guard against 2.9999999 from binary fractions.
                let _ = write!(
                    out,
                    "{:0w$}",
                    (v * k + 1e-7).floor() as i64,
                    w = (*n).min(20)
                );
            }
            Tok::Part(u, n) => match u {
                'y' if *n <= 2 => pad(&mut out, q.y.rem_euclid(100) as u32, 2),
                'y' => {
                    let _ = write!(out, "{:04}", q.y);
                }
                'm' if *n <= 2 => pad(&mut out, q.m, *n),
                'm' if *n == 5 => out.extend(names[month].chars().next()),
                'm' if *n == 3 && !ar && !sec.hijri => out.push_str(&names[month][..3]),
                'm' => out.push_str(names[month]),
                'd' if *n <= 2 => pad(&mut out, q.d, *n),
                'd' if *n == 3 && !ar => out.push_str(&days[dow][..3]),
                'd' => out.push_str(days[dow]),
                'h' if sec.ampm => {
                    pad(&mut out, if h.is_multiple_of(12) { 12 } else { h % 12 }, *n)
                }
                'h' => pad(&mut out, h, *n),
                'n' => pad(&mut out, mi, *n),
                _ => pad(&mut out, s, *n),
            },
            _ => {}
        }
    }
    out
}
pub fn arabic_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x660 + c as u32 - 48).unwrap_or(c),
            '.' => '٫',
            ',' => '٬',
            '%' => '٪',
            c => c,
        })
        .collect()
}
/// Text shown for a number in a format.
pub fn number_text(n: f64, code: &str, o: &Options) -> Shown {
    if !n.is_finite() {
        return Shown {
            text: "#NUM!".into(),
            error: true,
            ..Default::default()
        };
    }
    let mut r = Shown::default();
    let mut digits = o.arabic_digits;
    if is_general(code) {
        r.text = general(n, o.max_len)
    } else {
        let f = compile(code);
        let (sec, neg) = f.pick(n);
        let a = n.abs();
        r.color = sec.color;
        digits |= sec.digits;
        r.text = match sec.kind {
            Kind::Date if n < 0. || n > 2958466. => {
                r.text = "########".into();
                return r;
            }
            Kind::Date => date(sec, n, o),
            _ if sec.general => {
                let g = general(if neg { n } else { a }, o.max_len);
                sec.toks
                    .iter()
                    .map(|t| match t {
                        Tok::General => g.as_str(),
                        Tok::Lit(l) => l,
                        Tok::Percent => "%",
                        _ => "",
                    })
                    .collect()
            }
            Kind::Lit => sec
                .toks
                .iter()
                .map(|t| if let Tok::Lit(l) = t { l } else { "" })
                .collect(),
            Kind::Text => general(n, o.max_len),
            Kind::Num if sec.frac => fraction(sec, a, neg),
            Kind::Num => number(sec, a, neg),
        }
    }
    if let Some(i) = r.text.find(FILL) {
        r.fill = Some(i);
        r.text = r.text.replace(FILL, "")
    }
    if digits {
        let at = r.fill.map(|i| arabic_digits(&r.text[..i]).len());
        r.text = arabic_digits(&r.text);
        r.fill = at
    }
    r
}
/// Text shown for a string: only a text section changes it.
pub fn string_text(s: &str, code: &str) -> Shown {
    if !code.contains('@') {
        return Shown {
            text: s.into(),
            ..Default::default()
        };
    }
    let f = compile(code);
    let sec = f.sections.get(3).or(f
        .sections
        .first()
        .filter(|x| f.sections.len() == 1 && x.kind == Kind::Text));
    let Some(sec) = sec else {
        return Shown {
            text: s.into(),
            ..Default::default()
        };
    };
    let mut text = String::new();
    for t in &sec.toks {
        match t {
            Tok::Text => text.push_str(s),
            Tok::Lit(l) => text.push_str(&l.replace(FILL, "")),
            _ => {}
        }
    }
    Shown {
        text,
        color: sec.color,
        ..Default::default()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    General,
    Text,
    Date,
    Time,
    Fraction,
    Scientific,
    Percent,
    Accounting,
    Currency,
    Number,
    Custom,
}
pub fn category(code: &str) -> Category {
    if is_general(code) {
        return Category::General;
    }
    if code == "@" {
        return Category::Text;
    }
    let f = compile(code);
    let t = &f.sections[0].toks;
    if f.sections.iter().any(|s| s.kind == Kind::Date) {
        let has = |us: &[char]| {
            t.iter()
                .any(|t| matches!(t, Tok::Part(u, _) | Tok::Elapsed(u, _) if us.contains(u)))
        };
        return if !has(&['y', 'd', 'm']) && has(&['h', 'n', 's']) {
            Category::Time
        } else {
            Category::Date
        };
    }
    if f.sections[0].frac {
        Category::Fraction
    } else if t.iter().any(|t| matches!(t, Tok::Exp(_))) {
        Category::Scientific
    } else if t.contains(&Tok::Percent) {
        Category::Percent
    } else if ["$", "€", "£", "¥", "﷼", "SAR", "ر.س"]
        .iter()
        .any(|s| code.contains(s))
    {
        if code.contains("_)") || code.contains("* ") {
            Category::Accounting
        } else {
            Category::Currency
        }
    } else if t.iter().any(|t| matches!(t, Tok::Digit(_))) {
        Category::Number
    } else {
        Category::Custom
    }
}
/// Adds or removes one decimal place in the number sections.
pub fn change_decimals(code: &str, delta: i32) -> String {
    if is_general(code) {
        return if delta > 0 { "0.0" } else { "General" }.into();
    }
    let fix = |s: &str| {
        let mut q = false;
        let mut digits: Vec<usize> = vec![];
        let mut dot = None;
        let mut skip = false;
        for (i, c) in s.char_indices() {
            if skip {
                skip = false;
                continue;
            }
            match c {
                '\\' | '_' | '*' if !q => skip = true,
                '"' => q = !q,
                '[' if !q => q = true,
                ']' => q = false,
                '0' | '#' | '?' if !q => digits.push(i),
                '.' if !q && !digits.is_empty() && dot.is_none() => dot = Some(i),
                _ => {}
            }
        }
        let Some(last) = digits
            .iter()
            .rev()
            .find(|i| dot.is_none_or(|d| **i < d))
            .copied()
        else {
            return s.to_owned();
        };
        let decs = digits
            .iter()
            .filter(|i| dot.is_some_and(|d| **i > d))
            .count() as i32;
        let end = match dot {
            Some(d) => digits.last().filter(|l| **l > d).map_or(d + 1, |l| l + 1),
            None => last + 1,
        };
        let n = (decs + delta).clamp(0, 30) as usize;
        let mid = if n > 0 {
            format!(".{}", "0".repeat(n))
        } else {
            String::new()
        };
        format!("{}{mid}{}", &s[..=last], &s[end..])
    };
    split_sections(code)
        .iter()
        .enumerate()
        .map(|(i, s)| if i < 3 { fix(s) } else { s.clone() })
        .collect::<Vec<_>>()
        .join(";")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn f(n: f64, c: &str) -> String {
        number_text(n, c, &Options::default()).text
    }
    #[test]
    fn numbers() {
        for (n, c, w) in [
            (1234.5, "#,##0.00", "1,234.50"),
            (1234567.891, "#,##0", "1,234,568"),
            (-1234.5, "#,##0.00", "-1,234.50"),
            (0.285, "0%", "29%"),
            (0.12345, "0.00%", "12.35%"),
            (1.005, "0.00", "1.01"),
            (0., "0.00", "0.00"),
            (0.5, "#.##", ".5"),
            (5., "#.##", "5"),
            (-5., "0.00;[Red](0.00)", "(5.00)"),
            (0., "0;-0;\"zero\"", "zero"),
            (1234567., "0.0,,\"M\"", "1.2M"),
            (12345., "0.00E+00", "1.23E+04"),
            (0.00012, "0.0E-0", "1.2E-4"),
            (1.5, "# ?/?", "1 1/2"),
            (0.25, "# ?/?", "1/4"),
            (5., "000", "005"),
            (5551234., "000-0000", "555-1234"),
            (0.1 + 0.2, "General", "0.3"),
            (123456789012., "General", "1.23457E+11"),
            (-0.001, "0.0", "0.0"),
            (7., "[>5]\"big\";\"small\"", "big"),
            (1e300, "0", &format!("{:.0}", 1e300)),
        ] {
            assert_eq!(f(n, c), w, "{n} {c}")
        }
        assert_eq!(
            number_text(-5., "0;[Red]0", &Options::default()).color,
            Some(0xD12B2B)
        );
        assert_eq!(
            number_text(5., "_($* #,##0.00_)", &Options::default()),
            Shown {
                text: " $5.00 ".into(),
                fill: Some(2),
                ..Default::default()
            }
        );
        assert_eq!(f(1234.5, "[$-arab]#,##0.00"), "١٬٢٣٤٫٥٠");
    }
    #[test]
    fn dates() {
        for (c, w) in [
            ("yyyy-mm-dd", "2026-12-22"),
            ("d mmm yy", "22 Dec 26"),
            ("dddd, mmmm d, yyyy", "Tuesday, December 22, 2026"),
            ("[$-ar]dddd d mmmm yyyy", "الثلاثاء 22 ديسمبر 2026"),
            ("[$-hijri]dd/mm/yyyy", "13/07/1448"),
            ("[$-hijri][$-ar]d mmmm yyyy", "13 رجب 1448"),
            ("h:mm AM/PM", "6:30 PM"),
            ("hh:mm:ss", "18:30:00"),
            ("[h]:mm", "1113090:30"),
        ] {
            assert_eq!(f(46378.770833333336, c), w, "{c}")
        }
        assert_eq!(f(-1., "yyyy"), "########");
        assert_eq!(category("h:mm"), Category::Time);
        assert_eq!(category("m/d/yyyy h:mm"), Category::Date);
    }
    #[test]
    fn helpers() {
        assert_eq!(change_decimals("#,##0.00", 1), "#,##0.000");
        assert_eq!(change_decimals("0.0%", -1), "0%");
        assert_eq!(change_decimals("0\" kg\"", 1), "0.0\" kg\"");
        assert_eq!(string_text("a", "0;0;0;\"<\"@\">\"").text, "<a>");
        // Hostile codes must not panic.
        for c in [
            "[",
            "\"",
            "\\",
            "[$",
            "s.",
            "/0",
            "0/",
            "???/???????????",
            ";;;;",
            "E+0",
            "0E+0E+0",
            "ا[$-01]",
        ] {
            for n in [0., -1.5, 1e15, 3.7] {
                f(n, c);
            }
            string_text("x", c);
            change_decimals(c, 1);
        }
    }
}
