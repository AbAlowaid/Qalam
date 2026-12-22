//! Local numeric expressions only. No external references, code, or file access.
use super::{Cell, Sheet, COLS, ROWS};
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, &'static str>;
const LIMIT: &str = "#LIMIT!";
const SYNTAX: &str = "#ERROR!";
const REF: &str = "#REF!";
const ZERO: &str = "#DIV/0!";
const MAX_DEPTH: usize = 40;

#[derive(Default)]
pub(super) struct Calculator {
    rev: u64,
    values: HashMap<Cell, Result<f64>>,
    visiting: HashSet<Cell>,
    budget: usize,
}
impl Calculator {
    pub(super) fn begin(&mut self, s: &Sheet) {
        if s.rev != self.rev || self.values.len() > 50_000 {
            self.values.clear();
            self.rev = s.rev;
        }
        self.budget = 500_000;
    }
    fn spend(&mut self, cost: usize) -> Result<()> {
        self.budget = self.budget.checked_sub(cost).ok_or(LIMIT)?;
        Ok(())
    }
    pub(super) fn display(&mut self, s: &Sheet, at: Cell) -> String {
        match self.number(s, at, 0) {
            Ok(Some(0.0)) => "0".into(),
            Ok(Some(n)) => n.to_string(),
            Ok(None) => String::new(),
            Err(e) => e.into(),
        }
    }
    fn number(&mut self, s: &Sheet, at: Cell, depth: usize) -> Result<Option<f64>> {
        self.spend(1)?;
        if let Some(v) = self.values.get(&at) {
            return v.map(Some);
        }
        let raw = s.value(at);
        let Some(expr) = raw.strip_prefix('=') else {
            self.spend(raw.len() / 16)?;
            return raw.trim().parse::<f64>().ok().map(finite).transpose();
        };
        if depth > MAX_DEPTH || expr.len() > 8192 {
            return Err(LIMIT);
        }
        self.spend(expr.len())?;
        if !self.visiting.insert(at) {
            return Err("#CYCLE!");
        }
        let mut parser = Parser {
            src: expr,
            s,
            calc: self,
        };
        let value = parser.expression(0, depth).and_then(|v| {
            if parser.src.trim().is_empty() {
                Ok(v)
            } else {
                Err(SYNTAX)
            }
        });
        self.visiting.remove(&at);
        if value != Err(LIMIT) {
            self.values.insert(at, value);
        }
        value.map(Some)
    }
}
fn finite(n: f64) -> Result<f64> {
    if n.is_finite() {
        Ok(n)
    } else {
        Err("#NUM!")
    }
}
struct Parser<'a, 'b> {
    src: &'a str,
    s: &'a Sheet,
    calc: &'b mut Calculator,
}
impl<'a> Parser<'a, '_> {
    fn take(&mut self, token: char) -> bool {
        self.src = self.src.trim_start();
        if let Some(rest) = self.src.strip_prefix(token) {
            self.src = rest;
            true
        } else {
            false
        }
    }
    fn scan(&mut self, test: impl Fn(&u8) -> bool) -> &'a str {
        let n = self.src.as_bytes().iter().take_while(|b| test(b)).count();
        let (token, rest) = self.src.split_at(n);
        self.src = rest;
        token
    }
    fn reference(&mut self) -> Result<Cell> {
        self.take('$');
        let col = self.scan(u8::is_ascii_alphabetic);
        if col.is_empty() {
            return Err(SYNTAX);
        }
        if col.len() > 2 {
            return Err(REF);
        }
        let c = col.bytes().fold(0i32, |n, b| {
            n * 26 + i32::from(b.to_ascii_uppercase() - b'A' + 1)
        });
        self.take('$');
        let r = self
            .scan(u8::is_ascii_digit)
            .parse::<i32>()
            .map_err(|_| REF)?;
        if !(1..=ROWS).contains(&r) || c > COLS {
            return Err(REF);
        }
        Ok((r - 1, c - 1))
    }
    fn literal(&mut self) -> Result<f64> {
        let src = self.src;
        self.scan(u8::is_ascii_digit);
        if self.src.starts_with('.') {
            self.src = &self.src[1..];
            self.scan(u8::is_ascii_digit);
        }
        if self.src.starts_with(['e', 'E']) {
            self.src = &self.src[1..];
            if self.src.starts_with(['+', '-']) {
                self.src = &self.src[1..];
            }
            self.scan(u8::is_ascii_digit);
        }
        finite(
            src[..src.len() - self.src.len()]
                .parse()
                .map_err(|_| SYNTAX)?,
        )
    }
    fn expression(&mut self, min: u8, depth: usize) -> Result<f64> {
        if depth > MAX_DEPTH {
            return Err(LIMIT);
        }
        let mut n = if self.take('(') {
            let v = self.expression(0, depth + 1)?;
            if !self.take(')') {
                return Err(SYNTAX);
            }
            v
        } else if self.take('-') {
            -self.expression(4, depth + 1)?
        } else if self.take('+') {
            self.expression(4, depth + 1)?
        } else if self.src.starts_with('$')
            || self
                .src
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
        {
            let start = self.src;
            let word = self.scan(u8::is_ascii_alphabetic);
            if self.take('(') {
                self.aggregate(&word.to_ascii_uppercase(), depth + 1)?
            } else {
                self.src = start;
                let at = self.reference()?;
                self.calc
                    .number(self.s, at, depth + 1)?
                    .ok_or("#VALUE!")
                    .or_else(|e| {
                        if self.s.value(at).trim().is_empty() {
                            Ok(0.)
                        } else {
                            Err(e)
                        }
                    })?
            }
        } else {
            self.literal()?
        };
        loop {
            if self.take('%') {
                n /= 100.;
                continue;
            }
            let Some(&op) = self.src.as_bytes().first() else {
                break;
            };
            let prec = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                b'^' => 3,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.src = &self.src[1..];
            let rhs = self.expression(prec + 1, depth + 1)?;
            n = finite(match op {
                b'+' => n + rhs,
                b'-' => n - rhs,
                b'*' => n * rhs,
                b'/' if rhs == 0. => return Err(ZERO),
                b'/' => n / rhs,
                _ => n.powf(rhs),
            })?;
        }
        Ok(n)
    }
    fn aggregate(&mut self, name: &str, depth: usize) -> Result<f64> {
        if depth > MAX_DEPTH {
            return Err(LIMIT);
        }
        if !matches!(name, "SUM" | "AVERAGE" | "MIN" | "MAX" | "COUNT") {
            return Err("#NAME?");
        }
        let mut n = 0.0f64;
        let mut count = 0;
        let mut add = |v: f64| {
            n = match name {
                "COUNT" => 0.,
                "MIN" | "MAX" if count == 0 => v,
                "MIN" => n.min(v),
                "MAX" => n.max(v),
                _ => n + v,
            };
            count += 1;
        };
        loop {
            let start = self.src;
            let range = match self.reference() {
                Ok(a) if self.take(':') => Some((a, self.reference()?)),
                Ok(a) if self.src.trim_start().starts_with([',', ';', ')']) => Some((a, a)),
                _ => None,
            };
            if let Some(((r, c), (y, x))) = range {
                for i in r.min(y)..=r.max(y) {
                    for j in c.min(x)..=c.max(x) {
                        if let Some(v) = self.calc.number(self.s, (i, j), depth + 1)? {
                            add(v)
                        }
                    }
                }
            } else {
                self.src = start;
                add(self.expression(0, depth + 1)?)
            }
            if self.take(')') {
                break;
            }
            if !self.take(',') && !self.take(';') {
                return Err(SYNTAX);
            }
        }
        match name {
            "COUNT" => Ok(count as f64),
            "AVERAGE" if count == 0 => Err(ZERO),
            "AVERAGE" => finite(n / count as f64),
            _ => finite(n),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calculation() {
        let mut s=Sheet::parse("2\t3\t=SUM(A1:B2)\t=$C$1*2+AVERAGE(B2:A1)\n4\t5\t=COUNT(A1:B2;A3)\t=MAX(A1:B2)-MIN(A1:B2)\ntext\t=A1/0\t=B3\t=D3",b'\t').unwrap();
        let mut calc = Calculator::default();
        calc.begin(&s);
        for (at, expected) in [
            ((0, 2), "14"),
            ((0, 3), "31.5"),
            ((1, 2), "4"),
            ((1, 3), "3"),
            ((2, 1), ZERO),
            ((2, 2), ZERO),
            ((2, 3), "#CYCLE!"),
        ] {
            assert_eq!(calc.display(&s, at), expected);
        }
        s.edit((0, 0), "6".into());
        calc.begin(&s);
        assert_eq!(calc.display(&s, (0, 2)), "18");
        s.undo(false);
        calc.begin(&s);
        assert_eq!(calc.display(&s, (0, 2)), "14");
        s.undo(true);
        calc.begin(&s);
        assert_eq!(calc.display(&s, (0, 2)), "18");
    }
    #[test]
    fn invalid_and_limits() {
        let mut s = Sheet::default();
        let mut c = Calculator::default();
        for (expr, expected) in [
            ("=a0", REF),
            ("=IW1", REF),
            ("=1e309", "#NUM!"),
            ("=1+ع", SYNTAX),
            ("=WEBSERVICE(1)", "#NAME?"),
            ("=2*(3+1)^2-50%", "31.5"),
            ("=SUM(B1:IV100000)", LIMIT),
            (&format!("={}1", "-".repeat(200)), LIMIT),
        ] {
            s.edit((0, 0), expr.into());
            c.begin(&s);
            assert_eq!(c.display(&s, (0, 0)), expected, "{expr}");
        }
    }
}
