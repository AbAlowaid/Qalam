//! The function library.
mod date;
mod finance;
mod logic;
mod lookup;
mod math;
mod stat;
mod text;
mod words;

use super::eval::{Args, Cx, R};
use super::parse::Expr;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Which arguments turn a list into a list of results.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lift {
    None,
    All,
    At(&'static [u8]),
}
#[derive(Clone, Copy)]
pub enum Body {
    Eager(fn(&Cx, Args) -> R),
    /// Evaluates its own arguments, so unused branches are never calculated.
    Lazy(fn(&Cx, &[Expr]) -> R),
}
pub struct Func {
    pub name: &'static str,
    pub min: u8,
    pub max: u8,
    pub lift: Lift,
    /// Receives errors as values instead of returning the first one.
    pub errors: bool,
    pub body: Body,
}
impl std::fmt::Debug for Func {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// `"NAME" | "ALIAS" (min, max) Lift => |cx, args| ...;`
macro_rules! functions {
    ($( $name:literal $(| $alias:literal)* ($min:literal, $max:literal) $lift:ident => $body:expr; )*) => {
        pub const LIST: &[super::Func] = &[ $(
            super::eager($name, $min, $max, $lift, $body),
            $( super::eager($alias, $min, $max, $lift, $body), )*
        )* ];
    };
}
use functions;

const fn eager(name: &'static str, min: u8, max: u8, lift: Lift, body: fn(&Cx, Args) -> R) -> Func {
    Func {
        name,
        min,
        max,
        lift,
        errors: false,
        body: Body::Eager(body),
    }
}
const fn errors(
    name: &'static str,
    min: u8,
    max: u8,
    lift: Lift,
    body: fn(&Cx, Args) -> R,
) -> Func {
    Func {
        name,
        min,
        max,
        lift,
        errors: true,
        body: Body::Eager(body),
    }
}
const fn lazy(name: &'static str, min: u8, max: u8, body: fn(&Cx, &[Expr]) -> R) -> Func {
    Func {
        name,
        min,
        max,
        lift: Lift::None,
        errors: true,
        body: Body::Lazy(body),
    }
}

fn all() -> &'static HashMap<&'static str, &'static Func> {
    static MAP: OnceLock<HashMap<&'static str, &'static Func>> = OnceLock::new();
    MAP.get_or_init(|| {
        let lists: [&'static [Func]; 9] = [
            math::LIST,
            stat::LIST,
            logic::LIST,
            logic::LAZY,
            lookup::LIST,
            lookup::ERRORS,
            text::LIST,
            date::LIST,
            finance::LIST,
        ];
        lists.into_iter().flatten().map(|f| (f.name, f)).collect()
    })
}
/// Finds a function by its uppercase name.
pub fn find(name: &str) -> Option<&'static Func> {
    all().get(name).copied()
}
pub fn names() -> Vec<&'static str> {
    let mut v: Vec<_> = all().keys().copied().collect();
    v.sort_unstable();
    v
}

pub struct Doc {
    pub name: &'static str,
    pub category: &'static str,
    pub signature: &'static str,
    en: &'static str,
    ar: &'static str,
}
impl Doc {
    pub fn about(&self, ar: bool) -> &'static str {
        if ar {
            self.ar
        } else {
            self.en
        }
    }
}
pub const CATEGORIES: [(&str, &str); 8] = [
    ("Math", "رياضية"),
    ("Statistical", "إحصائية"),
    ("Logical", "منطقية"),
    ("Lookup", "بحث ومراجع"),
    ("Text", "نصية"),
    ("Date & time", "تاريخ ووقت"),
    ("Financial", "مالية"),
    ("Information", "معلومات"),
];
pub fn docs() -> &'static [Doc] {
    static DOCS: OnceLock<Vec<Doc>> = OnceLock::new();
    DOCS.get_or_init(|| {
        include_str!("docs.txt")
            .lines()
            .filter_map(|l| {
                let mut p = l.split('|');
                Some(Doc {
                    name: p.next()?,
                    category: p.next()?,
                    signature: p.next()?,
                    en: p.next()?,
                    ar: p.next()?,
                })
            })
            .collect()
    })
}
pub fn doc(name: &str) -> Option<&'static Doc> {
    docs().iter().find(|d| d.name.eq_ignore_ascii_case(name))
}
pub use lookup::line_order;
pub use text::replacement;
