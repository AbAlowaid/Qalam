//! Numbers written out in Arabic and English, with currencies.

const UNITS_M: [&str; 20] = [
    "",
    "واحد",
    "اثنان",
    "ثلاثة",
    "أربعة",
    "خمسة",
    "ستة",
    "سبعة",
    "ثمانية",
    "تسعة",
    "عشرة",
    "أحد عشر",
    "اثنا عشر",
    "ثلاثة عشر",
    "أربعة عشر",
    "خمسة عشر",
    "ستة عشر",
    "سبعة عشر",
    "ثمانية عشر",
    "تسعة عشر",
];
const UNITS_F: [&str; 20] = [
    "",
    "واحدة",
    "اثنتان",
    "ثلاث",
    "أربع",
    "خمس",
    "ست",
    "سبع",
    "ثماني",
    "تسع",
    "عشر",
    "إحدى عشرة",
    "اثنتا عشرة",
    "ثلاث عشرة",
    "أربع عشرة",
    "خمس عشرة",
    "ست عشرة",
    "سبع عشرة",
    "ثماني عشرة",
    "تسع عشرة",
];
const TENS: [&str; 10] = [
    "",
    "",
    "عشرون",
    "ثلاثون",
    "أربعون",
    "خمسون",
    "ستون",
    "سبعون",
    "ثمانون",
    "تسعون",
];
const HUNDREDS: [&str; 10] = [
    "",
    "مئة",
    "مئتان",
    "ثلاثمئة",
    "أربعمئة",
    "خمسمئة",
    "ستمئة",
    "سبعمئة",
    "ثمانمئة",
    "تسعمئة",
];
/// One, two, three to ten, and eleven or more of each scale.
const SCALES: [[&str; 4]; 5] = [
    ["", "", "", ""],
    ["ألف", "ألفان", "آلاف", "ألفاً"],
    ["مليون", "مليونان", "ملايين", "مليوناً"],
    ["مليار", "ملياران", "مليارات", "ملياراً"],
    ["تريليون", "تريليونان", "تريليونات", "تريليوناً"],
];

fn arabic_group(n: u64, feminine: bool) -> String {
    let (h, r) = ((n / 100) as usize, (n % 100) as usize);
    let u = if feminine { &UNITS_F } else { &UNITS_M };
    let rest = match r {
        0 => String::new(),
        1..=19 => u[r].into(),
        _ if r % 10 == 0 => TENS[r / 10].into(),
        _ => format!("{} و{}", u[r % 10], TENS[r / 10]),
    };
    match (h, rest.is_empty()) {
        (0, _) => rest,
        (h, true) => HUNDREDS[h].into(),
        (h, false) => format!("{} و{rest}", HUNDREDS[h]),
    }
}
fn arabic(mut n: u64, feminine: bool) -> String {
    if n == 0 {
        return "صفر".into();
    }
    let mut out = vec![];
    for (i, s) in SCALES.iter().enumerate() {
        let g = n % 1000;
        n /= 1000;
        out.push(match (g, i) {
            (0, _) => continue,
            (g, 0) => arabic_group(g, feminine),
            (1, _) => s[0].into(),
            (2, _) => s[1].into(),
            (g, _) => {
                let form = match g % 100 {
                    3..=10 => s[2],
                    11.. => s[3],
                    _ => s[0],
                };
                format!("{} {form}", arabic_group(g, false))
            }
        });
    }
    out.reverse();
    out.join(" و")
}

const EN: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const EN_TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
fn english(mut n: u64) -> String {
    if n == 0 {
        return "zero".into();
    }
    let mut out = vec![];
    for scale in ["", " thousand", " million", " billion", " trillion"] {
        let g = n % 1000;
        n /= 1000;
        if g == 0 {
            continue;
        }
        let (h, r) = ((g / 100) as usize, (g % 100) as usize);
        let mut s = if h > 0 {
            format!("{} hundred", EN[h])
        } else {
            String::new()
        };
        if r > 0 {
            if h > 0 {
                s.push(' ');
            }
            if r < 20 {
                s.push_str(EN[r]);
            } else {
                s.push_str(EN_TENS[r / 10]);
                if r % 10 > 0 {
                    s.push('-');
                    s.push_str(EN[r % 10]);
                }
            }
        }
        out.push(s + scale);
    }
    out.reverse();
    out.join(" ")
}

struct Currency {
    code: &'static str,
    main: [&'static str; 3],
    part: [&'static str; 3],
    part_feminine: bool,
    decimals: i32,
    en: [&'static str; 4],
}
const fn cur(
    code: &'static str,
    main: [&'static str; 3],
    part: [&'static str; 3],
    part_feminine: bool,
    decimals: i32,
    en: [&'static str; 4],
) -> Currency {
    Currency {
        code,
        main,
        part,
        part_feminine,
        decimals,
        en,
    }
}
const CURRENCIES: [Currency; 7] = [
    cur(
        "SAR",
        ["ريال", "ريالان", "ريالات"],
        ["هللة", "هللتان", "هللات"],
        true,
        2,
        ["riyal", "riyals", "halala", "halalas"],
    ),
    cur(
        "AED",
        ["درهم", "درهمان", "دراهم"],
        ["فلس", "فلسان", "فلوس"],
        false,
        2,
        ["dirham", "dirhams", "fils", "fils"],
    ),
    cur(
        "EGP",
        ["جنيه", "جنيهان", "جنيهات"],
        ["قرش", "قرشان", "قروش"],
        false,
        2,
        ["pound", "pounds", "piastre", "piastres"],
    ),
    cur(
        "KWD",
        ["دينار", "ديناران", "دنانير"],
        ["فلس", "فلسان", "فلوس"],
        false,
        3,
        ["dinar", "dinars", "fils", "fils"],
    ),
    cur(
        "QAR",
        ["ريال", "ريالان", "ريالات"],
        ["درهم", "درهمان", "دراهم"],
        false,
        2,
        ["riyal", "riyals", "dirham", "dirhams"],
    ),
    cur(
        "USD",
        ["دولار", "دولاران", "دولارات"],
        ["سنت", "سنتان", "سنتات"],
        false,
        2,
        ["dollar", "dollars", "cent", "cents"],
    ),
    cur(
        "EUR",
        ["يورو", "يورو", "يورو"],
        ["سنت", "سنتان", "سنتات"],
        false,
        2,
        ["euro", "euros", "cent", "cents"],
    ),
];
fn counted(n: u64, forms: &[&str; 3], feminine: bool) -> String {
    match n {
        1 => return format!("{} {}", forms[0], if feminine { "واحدة" } else { "واحد" }),
        2 => return forms[1].into(),
        _ => {}
    }
    let w = arabic(n, feminine);
    match n % 100 {
        3..=10 => format!("{w} {}", forms[2]),
        0..=2 => format!("{w} {}", forms[0]),
        // Nouns after eleven to ninety-nine take the accusative.
        _ if forms[0].ends_with('ة') => format!("{w} {}ً", forms[0]),
        _ => format!("{w} {}اً", forms[0]),
    }
}
pub fn spell(v: f64, ar: bool, code: &str) -> Option<String> {
    let (neg, v) = (v < 0., v.abs());
    let c = CURRENCIES.iter().find(|c| c.code == code);
    let mut whole = (v + 1e-9).floor();
    let mut part = 0.;
    if let Some(c) = c {
        let unit = 10f64.powi(c.decimals);
        part = ((v - whole) * unit).round().max(0.);
        if part >= unit {
            whole += 1.;
            part = 0.;
        }
    }
    if !v.is_finite() || whole >= 1e15 {
        return None;
    }
    let (n, p) = (whole as u64, part as u64);
    let text = v.to_string();
    let tail = text
        .split_once('.')
        .map_or("", |x| x.1)
        .bytes()
        .map(|b| (b - b'0') as usize);
    let s = if ar {
        let s = match c {
            Some(c) => {
                let mut s = if n == 0 && p > 0 {
                    String::new()
                } else if n == 0 {
                    format!("صفر {}", c.main[0])
                } else {
                    counted(n, &c.main, false)
                };
                if p > 0 {
                    if !s.is_empty() {
                        s.push_str(" و");
                    }
                    s.push_str(&counted(p, &c.part, c.part_feminine));
                }
                format!("فقط {s} لا غير")
            }
            None if v != whole => format!(
                "{} فاصلة {}",
                arabic(n, false),
                tail.map(|d| if d == 0 { "صفر" } else { UNITS_M[d] })
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            None => arabic(n, false),
        };
        format!("{}{s}", if neg { "سالب " } else { "" })
    } else {
        let mut s = english(n);
        match c {
            Some(c) => {
                s = format!("{s} {}", c.en[if n == 1 { 0 } else { 1 }]);
                if p > 0 {
                    s = format!(
                        "{s} and {} {}",
                        english(p),
                        c.en[if p == 1 { 2 } else { 3 }]
                    );
                }
                s.push_str(" only");
            }
            None if v != whole => {
                s = format!(
                    "{s} point {}",
                    tail.map(|d| EN[d]).collect::<Vec<_>>().join(" ")
                )
            }
            None => {}
        }
        if neg {
            s = format!("minus {s}");
        }
        s[..1].to_uppercase() + &s[1..]
    };
    Some(s)
}
