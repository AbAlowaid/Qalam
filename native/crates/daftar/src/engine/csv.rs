//! Comma, semicolon, tab and pipe separated text.
use super::book::Book;
use super::input;
use super::value::*;

const W1256: &str = "€پ‚ƒ„…†‡ˆ‰ٹ‹Œچژڈگ‘’“”•–—ک™ڑ›œ\u{200c}\u{200d}ں\u{a0}،¢£¤¥¦§¨©ھ«¬\u{ad}®¯°±²³´µ¶·¸¹؛»¼½¾؟ہءآأؤإئابةتثجحخدذرزسشصض×طظعغـفقكàلâمنهوçèéêëىيîï\u{64b}\u{64c}\u{64d}\u{64e}ô\u{64f}\u{650}÷\u{651}ù\u{652}ûü\u{200e}\u{200f}ے";
const W1252: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

/// Reads text in UTF-8, UTF-16 or the Arabic and Western Windows encodings.
pub fn decode(b: &[u8]) -> String {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(
            &b.as_chunks::<2>()
                .0
                .iter()
                .map(|x| f([x[0], x[1]]))
                .collect::<Vec<_>>(),
        )
    };
    match b {
        [0xEF, 0xBB, 0xBF, rest @ ..] => return String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => return wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => return wide(rest, u16::from_be_bytes),
        _ => {}
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return s.into();
    }
    let arabic = b
        .iter()
        .take(4000)
        .filter(|x| (0xC1..=0xED).contains(*x))
        .count()
        > 8;
    let table: Vec<char> = if arabic {
        W1256.chars().collect()
    } else {
        W1252
            .chars()
            .chain((0xA0..=0xFFu8).map(char::from))
            .collect()
    };
    b.iter()
        .map(|&x| {
            if x < 128 {
                x as char
            } else {
                table.get(x as usize - 128).copied().unwrap_or('\u{fffd}')
            }
        })
        .collect()
}
pub fn delimiter(text: &str) -> char {
    let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).take(8).collect();
    let (mut best, mut score) = (',', 0);
    for d in [',', ';', '\t', '|'] {
        let count = |l: &&str| {
            let mut q = false;
            l.chars()
                .filter(|c| {
                    q ^= *c == '"';
                    *c == d && !q
                })
                .count()
        };
        let n: Vec<usize> = lines.iter().map(count).collect();
        let first = n.first().copied().unwrap_or(0);
        let s = first * if n.iter().all(|x| *x == first) { 10 } else { 1 };
        if s > score {
            (best, score) = (d, s);
        }
    }
    best
}
/// Visits every field with its row and column.
pub fn parse(text: &str, d: char, mut f: impl FnMut(u32, u32, &str)) {
    let (mut r, mut c, mut field, mut quoted, mut open) = (0, 0, String::new(), false, false);
    let mut it = text.chars().peekable();
    while let Some(ch) = it.next() {
        if quoted {
            match ch {
                '"' if it.peek() == Some(&'"') => {
                    field.push('"');
                    it.next();
                }
                '"' => quoted = false,
                ch => field.push(ch),
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() && !open => {
                quoted = true;
                open = true;
            }
            '\r' if it.peek() == Some(&'\n') => {}
            ch if ch == d || ch == '\n' || ch == '\r' => {
                f(r, c, &field);
                field.clear();
                open = false;
                if ch == d {
                    c += 1
                } else {
                    r += 1;
                    c = 0;
                }
            }
            ch => field.push(ch),
        }
    }
    if !field.is_empty() || c > 0 {
        f(r, c, &field);
    }
}
/// Fills a sheet from text. Returns false when rows or columns did not fit.
pub fn load(b: &mut Book, i: usize, at: Cell, text: &str, d: char) -> bool {
    let mut fits = true;
    parse(text, d, |r, c, t| {
        let (r, c) = (at.r + r, at.c + c);
        if r >= MAX_ROWS || c >= MAX_COLS {
            fits = false;
        } else if !t.is_empty() {
            put_plain(b, i, r, c, t);
        }
    });
    fits
}
/// Types a value, keeping formulas from other programs as formulas and broken ones as text.
pub fn put_plain(b: &mut Book, i: usize, r: u32, c: u32, t: &str) {
    match input::read(t, "General", b.day_first) {
        // Codes such as 00123 and long card numbers stay as written.
        Ok(p)
            if p.format.is_none()
                && p.formula.is_none()
                && matches!(p.value, Value::Num(_))
                && keeps_text(t) =>
        {
            b.sheet_mut(i).set_value(r, c, t.into())
        }
        Ok(p) if p.format.is_none() && p.formula.is_none() => {
            b.sheet_mut(i).set_value(r, c, p.value)
        }
        Ok(_) => _ = b.put(i, r, c, t),
        Err(_) => b.sheet_mut(i).set_value(r, c, t.into()),
    }
}
fn keeps_text(t: &str) -> bool {
    let digits = t.bytes().filter(u8::is_ascii_digit).count();
    (t.len() > 1 && t.starts_with('0') && t.bytes().all(|b| b.is_ascii_digit()))
        || (digits > 15 && digits == t.len())
}
pub fn write(b: &Book, i: usize, d: char, bom: bool) -> String {
    let s = &b.sheets[i];
    let mut out = String::from(if bom { "\u{feff}" } else { "" });
    let (rows, cols) = s.extent();
    write_range(
        b,
        i,
        range(0, 0, rows.max(1) - 1, cols.max(1) - 1),
        d,
        &mut out,
    );
    out
}
pub fn write_range(b: &Book, i: usize, g: Range, d: char, out: &mut String) {
    let s = &b.sheets[i];
    for r in g.r1..=g.r2 {
        if r > g.r1 {
            out.push_str("\r\n");
        }
        for c in g.c1..=g.c2 {
            if c > g.c1 {
                out.push(d);
            }
            let t = b.text(s, r, c);
            if t.contains(['"', '\n', '\r', d])
                || t.starts_with(char::is_whitespace)
                || t.ends_with(char::is_whitespace)
            {
                out.push('"');
                out.push_str(&t.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(&t);
            }
        }
    }
}
