//! Text functions.
use super::super::eval::{Args, Array, Cx, R, V};
use super::super::value::*;
use super::stat::{lower, values, wildcard};
use super::{functions, words, Lift::All, Lift::None as Whole};
use warraq_chart::numfmt;

const LONGEST: usize = 32_767;

fn count(cx: &Cx, a: Args, i: usize, d: f64) -> Result<usize, Error> {
    let n = a.num_or(cx, i, d)?;
    if n < 0. {
        return Err(Error::Value);
    }
    Ok(n.min(1e7) as usize)
}
fn map(cx: &Cx, a: Args, f: fn(&str) -> String) -> R {
    Ok(f(&a.text(cx, 0)?).into())
}
fn joined(it: impl Iterator<Item = Value>) -> R {
    let mut s = String::new();
    for v in it {
        match v {
            Value::Err(e) => return Err(e),
            v => s.push_str(&v.text()),
        }
        if s.len() > LONGEST * 4 {
            return Err(Error::Calc);
        }
    }
    Ok(s.into())
}
/// Byte offset of a one-based character position.
fn start(t: &str, n: f64) -> Result<usize, Error> {
    let n = n.trunc();
    if n < 1. {
        return Err(Error::Value);
    }
    t.char_indices()
        .map(|x| x.0)
        .chain([t.len()])
        .nth(n as usize - 1)
        .ok_or(Error::Value)
}
/// Splits text around the k-th delimiter, counting from the end for negative k.
fn around(cx: &Cx, a: Args, after: bool) -> R {
    let (t, d) = (a.text(cx, 0)?, a.text(cx, 1)?);
    let k = a.num_or(cx, 2, 1.)?.trunc() as i64;
    if k == 0 {
        return Err(Error::Value);
    }
    let fold = a.num_or(cx, 3, 0.)? == 1.;
    if d.is_empty() {
        return Ok(if (k > 0) == after {
            t.to_string()
        } else {
            String::new()
        }
        .into());
    }
    let (hay, needle) = if fold {
        (t.to_lowercase(), d.to_lowercase())
    } else {
        (t.to_string(), d.to_string())
    };
    let hits: Vec<usize> = hay.match_indices(&needle).map(|x| x.0).collect();
    let i = if k > 0 { k - 1 } else { hits.len() as i64 + k };
    let found = usize::try_from(i).ok().and_then(|i| hits.get(i)).copied();
    match found {
        // Lowercasing can change byte lengths, so the cut is made by characters.
        Some(b) => {
            let n = hay[..b].chars().count();
            Ok(if after {
                t.chars().skip(n + d.chars().count()).collect::<String>()
            } else {
                t.chars().take(n).collect()
            }
            .into())
        }
        None if a.num_or(cx, 4, 0.)? == 1. => Ok(if (k > 0) != after {
            t.to_string()
        } else {
            String::new()
        }
        .into()),
        None if a.has(5) => Ok(a.get(5).clone()),
        None => Err(Error::Na),
    }
}
fn split_any<'a>(s: &'a str, by: &[String]) -> Vec<&'a str> {
    if by.is_empty() {
        return vec![s];
    }
    let (mut out, mut from, mut i) = (vec![], 0, 0);
    while i < s.len() {
        if let Some(d) = by
            .iter()
            .filter(|d| s[i..].starts_with(d.as_str()))
            .max_by_key(|d| d.len())
        {
            out.push(&s[from..i]);
            i += d.len();
            from = i;
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out.push(&s[from..]);
    out
}
fn proper(s: &str) -> String {
    let mut start = true;
    s.chars()
        .flat_map(|c| {
            let up = start;
            start = !(c.is_alphanumeric() || c == '\'');
            if up {
                c.to_uppercase().collect::<Vec<_>>()
            } else {
                c.to_lowercase().collect()
            }
        })
        .collect()
}
fn money(prefix: &str, d: f64, group: bool) -> String {
    let d = d.trunc().clamp(0., 30.) as usize;
    format!(
        "{prefix}{}{}{}",
        if group { "#,##0" } else { "0" },
        if d > 0 { "." } else { "" },
        "0".repeat(d)
    )
}
fn number(cx: &Cx, t: &str) -> Option<f64> {
    parse_number(t)
        .or_else(|| parse_date(t, cx.book.day_first))
        .or_else(|| parse_time(t))
}
/// Compiled patterns are kept because the same one usually runs on every row.
fn regex(p: &str) -> Result<regex::Regex, Error> {
    use std::{cell::RefCell, collections::HashMap};
    thread_local!(static C: RefCell<HashMap<String, Option<regex::Regex>>> = Default::default());
    C.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 200 {
            c.clear();
        }
        c.entry(p.to_string())
            .or_insert_with(|| regex::RegexBuilder::new(p).size_limit(1 << 22).build().ok())
            .clone()
            .ok_or(Error::Value)
    })
}

functions! {
    "LEN" | "TEXTLEN" (1, 1) All => |c, a| Ok((a.text(c, 0)?.chars().count() as f64).into());
    "LOWER" (1, 1) All => |c, a| map(c, a, str::to_lowercase);
    "UPPER" (1, 1) All => |c, a| map(c, a, str::to_uppercase);
    "PROPER" (1, 1) All => |c, a| map(c, a, proper);
    "TRIM" (1, 1) All => |c, a| map(c, a, |s| s.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
    "CLEAN" (1, 1) All => |c, a| map(c, a, |s| s.chars().filter(|c| *c >= ' ').collect());
    "LEFT" (1, 2) All => |c, a| { let n = count(c, a, 1, 1.)?; Ok(a.text(c, 0)?.chars().take(n).collect::<String>().into()) };
    "RIGHT" (1, 2) All => |c, a| {
        let (t, n) = (a.text(c, 0)?, count(c, a, 1, 1.)?);
        Ok(t.chars().skip(t.chars().count().saturating_sub(n)).collect::<String>().into())
    };
    "MID" (3, 3) All => |c, a| {
        let (s, n) = (a.num(c, 1)?, count(c, a, 2, 0.)?);
        if s < 1. { return Err(Error::Value); }
        Ok(a.text(c, 0)?.chars().skip(s as usize - 1).take(n).collect::<String>().into())
    };
    "REPT" (2, 2) All => |c, a| {
        let (t, n) = (a.text(c, 0)?, count(c, a, 1, 0.)?);
        if t.chars().count() * n > LONGEST { return Err(Error::Value); }
        Ok(t.repeat(n).into())
    };
    "EXACT" (2, 2) All => |c, a| Ok((a.text(c, 0)? == a.text(c, 1)?).into());
    "CHAR" (1, 1) All => |c, a| {
        let n = a.num(c, 0)?.trunc();
        if !(1. ..=255.).contains(&n) { return Err(Error::Value); }
        Ok(char::from(n as u8).to_string().into())
    };
    "UNICHAR" (1, 1) All => |c, a| Ok(u32::try_from(a.int(c, 0)?).ok().and_then(char::from_u32).filter(|c| *c != '\0').ok_or(Error::Value)?.to_string().into());
    "CODE" | "UNICODE" (1, 1) All => |c, a| a.text(c, 0)?.chars().next().map(|x| (x as u32 as f64).into()).ok_or(Error::Value);
    "FIND" (2, 3) All => |c, a| {
        let (f, t) = (a.text(c, 0)?, a.text(c, 1)?);
        let s = start(&t, a.num_or(c, 2, 1.)?)?;
        let i = t[s..].find(&*f).ok_or(Error::Value)?;
        Ok((t[..s + i].chars().count() as f64 + 1.).into())
    };
    "SEARCH" (2, 3) All => |c, a| {
        let (f, t) = (lower(&a.text(c, 0)?), a.text(c, 1)?);
        let from = a.num_or(c, 2, 1.)?.trunc();
        let t: Vec<char> = t.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
        if from < 1. || from > t.len() as f64 + 1. { return Err(Error::Value); }
        let mut p = f;
        p.push('*');
        (from as usize - 1..=t.len()).find(|i| wildcard(&p, &t[*i..])).map(|i| (i as f64 + 1.).into()).ok_or(Error::Value)
    };
    "SUBSTITUTE" (3, 4) All => |c, a| {
        let (t, old, new) = (a.text(c, 0)?, a.text(c, 1)?, a.text(c, 2)?);
        if old.is_empty() { return Ok(V::Val(Value::Text(t))); }
        if !a.has(3) { return Ok(t.replace(&*old, &new).into()); }
        let k = a.num(c, 3)?.trunc();
        if k < 1. { return Err(Error::Value); }
        let hit = t.match_indices(&*old).nth(k as usize - 1).map(|x| x.0);
        Ok(match hit { Some(i) => format!("{}{new}{}", &t[..i], &t[i + old.len()..]), None => t.to_string() }.into())
    };
    "REPLACE" (4, 4) All => |c, a| {
        let (t, s, n) = (a.text(c, 0)?, a.num(c, 1)?, count(c, a, 2, 0.)?);
        if s < 1. { return Err(Error::Value); }
        let s = s as usize - 1;
        let mut o: String = t.chars().take(s).collect();
        o.push_str(&a.text(c, 3)?);
        o.extend(t.chars().skip(s + n));
        Ok(o.into())
    };
    "CONCATENATE" (1, 255) All => |c, a| joined((0..a.len()).map(|i| a.value(c, i)));
    "CONCAT" (1, 255) Whole => |c, a| joined(values(c, a.0).into_iter());
    "TEXTJOIN" (3, 255) Whole => |c, a| {
        let (d, skip) = (a.text(c, 0)?, a.flag(c, 1)?);
        let mut out = vec![];
        for v in values(c, a.from(2)) {
            if let Some(e) = v.error() { return Err(e); }
            if !(skip && v.is_blank()) { out.push(v.text()); }
        }
        let s = out.join(&*d);
        if s.len() > LONGEST * 4 { return Err(Error::Calc); }
        Ok(s.into())
    };
    "JOIN" (2, 255) Whole => |c, a| {
        let d = a.text(c, 0)?;
        Ok(values(c, a.from(1)).into_iter().filter(|v| !v.is_blank()).map(|v| v.text()).collect::<Vec<_>>().join(&*d).into())
    };
    "VALUE" (1, 1) All => |c, a| match a.value(c, 0) {
        Value::Num(n) => Ok(n.into()),
        v => number(c, &v.text()).map(V::from).ok_or(Error::Value),
    };
    "NUMBERVALUE" (1, 3) All => |c, a| {
        let mut s: String = a.text(c, 0)?.chars().filter(|c| !c.is_whitespace()).collect();
        let dec = if a.has(1) { a.text(c, 1)? } else { ".".into() };
        let group = if a.has(2) { a.text(c, 2)? } else { ",".into() };
        if !group.is_empty() { s = s.replace(&*group, ""); }
        if !dec.is_empty() { s = s.replace(&*dec, "."); }
        if s.is_empty() { return Ok(0f64.into()); }
        let body = s.trim_end_matches('%');
        Ok((parse_number(body).ok_or(Error::Value)? / 100f64.powi((s.len() - body.len()) as i32)).into())
    };
    "TEXT" (2, 2) All => |c, a| {
        let code = a.text(c, 1)?;
        let mut v = a.value(c, 0);
        if let Value::Text(t) = &v { if let Some(n) = parse_number(t) { v = Value::Num(n); } }
        if v.is_empty() { v = Value::Num(0.); }
        if code.is_empty() { return Ok("".into()); }
        Ok(super::super::book::show(&v, &code, &numfmt::Options::default()).text.into())
    };
    "FIXED" (1, 3) All => |c, a| {
        let (mut v, d) = (a.num(c, 0)?, a.num_or(c, 1, 2.)?);
        if d < 0. { v = numfmt::round_half_up(v, d.max(-300.) as i32); }
        Ok(numfmt::number_text(v, &money("", d, !a.flag(c, 2)?), &numfmt::Options::default()).text.into())
    };
    "DOLLAR" (1, 2) All => |c, a| {
        let (mut v, d) = (a.num(c, 0)?, a.num_or(c, 1, 2.)?);
        if d < 0. { v = numfmt::round_half_up(v, d.max(-300.) as i32); }
        let m = money("\"$\"", d, true);
        Ok(numfmt::number_text(v, &format!("{m};({m})"), &numfmt::Options::default()).text.into())
    };
    "TEXTBEFORE" (2, 6) All => |c, a| around(c, a, false);
    "TEXTAFTER" (2, 6) All => |c, a| around(c, a, true);
    "TEXTSPLIT" (2, 6) Whole => |c, a| {
        let t = a.text(c, 0)?;
        let by = |i: usize| -> Vec<String> { if a.has(i) { c.array(a.get(i)).data.iter().map(|v| v.text().to_string()).filter(|s| !s.is_empty()).collect() } else { vec![] } };
        let (cols, rows, skip) = (by(1), by(2), a.flag(c, 3)?);
        let pad = if a.has(5) { a.value(c, 5) } else { Error::Na.into() };
        let mut out: Vec<Vec<&str>> = split_any(&t, &rows).into_iter().map(|r| split_any(r, &cols)).collect();
        if skip { out.iter_mut().for_each(|r| r.retain(|x| !x.is_empty())); out.retain(|r| !r.is_empty()); }
        let w = out.iter().map(Vec::len).max().ok_or(Error::Calc)?;
        Ok(Array::build(out.len() as u32, w as u32, |r, k| out[r as usize].get(k as usize).map_or(pad.clone(), |s| (*s).into())).into())
    };
    "SPLIT" (2, 4) Whole => |c, a| {
        let (t, d) = (a.text(c, 0)?, a.text(c, 1)?);
        let each = !a.has(2) || a.flag(c, 2)?;
        let drop = !a.has(3) || a.flag(c, 3)?;
        if d.is_empty() { return Err(Error::Value); }
        let by = if each { d.chars().map(String::from).collect() } else { vec![d.to_string()] };
        let v: Vec<Value> = split_any(&t, &by).into_iter().filter(|p| !(drop && p.is_empty())).map(|p| parse_number(p).map_or_else(|| p.into(), Value::Num)).collect();
        Ok(if v.is_empty() { "".into() } else { Array::row(v).into() })
    };
    "REGEXMATCH" | "REGEXTEST" (2, 2) All => |c, a| Ok(regex(&a.text(c, 1)?)?.is_match(&a.text(c, 0)?).into());
    "REGEXEXTRACT" (2, 2) All => |c, a| {
        let t = a.text(c, 0)?;
        let m = regex(&a.text(c, 1)?)?.captures(&t).ok_or(Error::Na)?;
        Ok(m.get(1).or(m.get(0)).map_or("", |x| x.as_str()).into())
    };
    "REGEXREPLACE" (3, 3) All => |c, a| {
        let r = regex(&a.text(c, 1)?)?;
        Ok(r.replace_all(&a.text(c, 0)?, replacement(&a.text(c, 2)?)).to_string().into())
    };
    "ARRAYFORMULA" (1, 1) Whole => |_, a| Ok(a.get(0).clone());
    "SPELLNUMBER" | "تفقيط" | "NUMBERTOWORDS" (1, 3) All => |c, a| {
        let n = a.num(c, 0)?;
        let mut lang = if a.has(1) { a.text(c, 1)?.to_lowercase() } else { "ar".into() };
        let mut cur = if a.has(2) { a.text(c, 2)?.to_uppercase() } else { String::new() };
        if !a.has(2) && lang.len() == 3 && lang.is_ascii() { cur = lang.to_uppercase(); lang = "ar".into(); }
        words::spell(n, !lang.starts_with("en"), &cur).map(V::from).ok_or(Error::Num)
    };
    "T" (1, 1) All => |c, a| Ok(match a.value(c, 0) { v @ Value::Text(_) => v, _ => "".into() }.into());
}
/// Accepts `$1` and `\1` group references and keeps letters after them apart from the group name.
pub fn replacement(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('$' | '\\', Some(d)) if d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(d) = it.next_if(|d| d.is_ascii_digit() && n.len() < 2) {
                    n.push(d);
                }
                out.push_str(&format!("${{{n}}}"));
            }
            ('$', Some('&')) => {
                it.next();
                out.push_str("${0}");
            }
            ('$', _) => out.push_str("$$"),
            _ => out.push(c),
        }
    }
    out
}
