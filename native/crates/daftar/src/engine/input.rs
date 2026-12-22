//! Reads what a person types into a cell, and writes a cell back as editable text.
use super::book::{show, Book};
use super::parse::{parse, SyntaxError};
use super::value::*;
use warraq_chart::numfmt;

#[derive(Debug, PartialEq, Clone)]
pub struct Input {
    pub value: Value,
    pub formula: Option<String>,
    /// A number format that suits what was typed.
    pub format: Option<&'static str>,
}
fn plain(value: Value) -> Input {
    Input {
        value,
        formula: None,
        format: None,
    }
}
pub fn read(text: &str, code: &str, day_first: bool) -> Result<Input, SyntaxError> {
    if text.is_empty() {
        return Ok(plain(Value::Empty));
    }
    if code == "@" {
        return Ok(plain(text.into()));
    }
    if let Some(t) = text.strip_prefix('\'') {
        return Ok(plain(t.into()));
    }
    if let Some(f) = text.strip_prefix('=').filter(|f| !f.trim().is_empty()) {
        parse(f)?;
        return Ok(Input {
            value: Value::Empty,
            formula: Some(f.into()),
            format: None,
        });
    }
    let t = text.trim();
    if t.is_empty() {
        return Ok(plain(text.into()));
    }
    if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
        return Ok(plain(t.eq_ignore_ascii_case("true").into()));
    }
    if let Some(e) = t
        .starts_with('#')
        .then(|| Error::parse(&t.to_uppercase()))
        .flatten()
    {
        return Ok(plain(e.into()));
    }
    let first = t.chars().next().unwrap_or(' ');
    let last = t.chars().last().unwrap_or(' ');
    // Most cells of a long import are plain words.
    if t.len() > 60 || !(t.chars().any(|c| c.is_numeric())) {
        return Ok(plain(text.into()));
    }
    let s = latin_digits(t);
    let with = |n: f64, f: Option<&'static str>| {
        Ok(Input {
            value: Value::Num(n),
            formula: None,
            format: f,
        })
    };
    if let Some(n) = parse_number(&s) {
        let dot = s.contains('.');
        let f = if last == '%' || last == '٪' {
            Some(if dot { "0.00%" } else { "0%" })
        } else if first == '$' {
            Some("\"$\"#,##0.00")
        } else if first == '€' {
            Some("\"€\"#,##0.00")
        } else if first == '£' {
            Some("\"£\"#,##0.00")
        } else if s.ends_with("ر.س") || s.ends_with('﷼') || s.to_uppercase().ends_with("SAR") {
            Some("#,##0.00\" ر.س\"")
        } else if s.contains(',') {
            Some(if dot { "#,##0.00" } else { "#,##0" })
        } else {
            None
        };
        return with(n, f);
    }
    if let Some(n) = parse_time(&s) {
        let half = s.contains(['ص', 'م'])
            || s.to_ascii_lowercase().contains("am")
            || s.to_ascii_lowercase().contains("pm");
        return with(
            n,
            Some(if half {
                "h:mm AM/PM"
            } else if s.matches(':').count() > 1 {
                "hh:mm:ss"
            } else {
                "hh:mm"
            }),
        );
    }
    if let Some(n) = parse_date(&s, day_first) {
        let iso = s.as_bytes().get(4) == Some(&b'-');
        return with(
            n,
            Some(match (n.fract() != 0., iso, day_first) {
                (true, _, true) => "dd/mm/yyyy hh:mm",
                (true, _, false) => "m/d/yyyy h:mm",
                (_, true, _) => "yyyy-mm-dd",
                (_, _, true) => "dd/mm/yyyy",
                _ => "m/d/yyyy",
            }),
        );
    }
    Ok(plain(text.into()))
}

/// The text shown in the formula bar.
pub fn edit_text(b: &Book, sheet: usize, r: u32, c: u32) -> String {
    let s = &b.sheets[sheet];
    if let Some(f) = s.formula(r, c) {
        return format!("={}", f.text);
    }
    let style = b.style_at(s, r, c);
    let code = style.code();
    match s.value(r, c) {
        Value::Num(n) if numfmt::is_date(code) => {
            show(
                &Value::Num(n),
                if n.fract() == 0. {
                    "yyyy-mm-dd"
                } else {
                    "yyyy-mm-dd hh:mm:ss"
                },
                &Default::default(),
            )
            .text
        }
        Value::Num(n) if code.contains('%') && !code.contains(';') => {
            format!("{}%", numfmt::num_to_str((n * 1e14).round() / 1e12))
        }
        Value::Text(t)
            if code != "@"
                && (t.starts_with(['=', '\''])
                    || (!t.trim().is_empty()
                        && !matches!(
                            read(&t, code, b.day_first),
                            Ok(Input {
                                value: Value::Text(_),
                                ..
                            })
                        ))) =>
        {
            format!("'{t}")
        }
        v => v.text().to_string(),
    }
}
