//! Fills charts from the cells they refer to.
use super::book::Book;
use super::parse::{parse, Expr};
use super::value::*;
use warraq_chart::Chart;

/// Finds the cells of a chart reference such as `Sheet1!$A$1:$A$5`. Several areas may be joined in parentheses.
pub fn areas(b: &Book, own: usize, text: &str) -> Vec<(usize, Range)> {
    let mut out = vec![];
    let whole = text.trim().trim_start_matches('=');
    let parts: Vec<&str> = match whole.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(t) => t.split(',').collect(),
        None => vec![whole],
    };
    for p in parts {
        match parse(p) {
            Ok(Expr::Ref(r)) => {
                if let Some(s) = r.sheet.as_ref().map_or(Some(own), |n| b.find(n)) {
                    out.push((s, r.range()));
                }
            }
            Ok(Expr::Name { name, .. }) => {
                if let Some(Ok(Expr::Ref(r))) =
                    b.name(&name, b.sheets[own].id).map(|n| parse(&n.text))
                {
                    if let Some(s) = r.sheet.as_ref().map_or(Some(own), |n| b.find(n)) {
                        out.push((s, r.range()));
                    }
                }
            }
            _ => {}
        }
    }
    out
}
/// Cells hidden by a filter or by hand are left out, as in other spreadsheet programs.
fn each(b: &Book, own: usize, text: &str, mut f: impl FnMut(usize, u32, u32)) {
    for (s, g) in areas(b, own, text) {
        let x = &b.sheets[s];
        let g = if g.whole_cols() || g.whole_rows() || g.area() > 200_000 {
            x.clamp(g).unwrap_or(range(g.r1, g.c1, g.r1, g.c1))
        } else {
            g
        };
        g.cells()
            .take(200_000)
            .filter(|(r, c)| !x.heights.hidden(*r) && !x.widths.hidden(*c))
            .for_each(|(r, c)| f(s, r, c));
    }
}
pub fn refresh(b: &Book, own: usize, c: &mut Chart) {
    let nums = |t: &str| {
        let mut v = vec![];
        each(b, own, t, |s, r, c| {
            v.push(match b.sheets[s].value(r, c) {
                Value::Num(n) => Some(n),
                Value::Bool(x) => Some(x as u8 as f64),
                _ => None,
            })
        });
        v
    };
    let texts = |t: &str| {
        let mut v = vec![];
        each(b, own, t, |s, r, c| v.push(b.text(&b.sheets[s], r, c)));
        v
    };
    for s in &mut c.series {
        if let Some(t) = &s.name_ref {
            s.name = texts(t).join(" ");
        }
        if let Some(t) = &s.values_ref {
            s.values = nums(t);
            if let Some((i, g)) = areas(b, own, t).first() {
                s.format = b.style_at(&b.sheets[*i], g.r1, g.c1).code().into();
            }
        }
        if let Some(t) = &s.x_ref {
            s.x = nums(t);
        }
    }
    if let Some(t) = &c.categories_ref {
        // Several rows or columns of labels are joined for each point.
        let a = areas(b, own, t);
        let n = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
        let v = texts(t);
        c.categories = match a.first() {
            Some((_, g)) if a.len() == 1 && n > 0 && v.len() > n && v.len() % n == 0 => {
                let k = v.len() / n;
                if g.cols() as usize == k {
                    v.chunks(k)
                        .map(|x| x.join(" ").trim().to_string())
                        .collect()
                } else {
                    (0..n)
                        .map(|i| {
                            v.iter()
                                .skip(i)
                                .step_by(n)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(" ")
                                .trim()
                                .to_string()
                        })
                        .collect()
                }
            }
            _ => v,
        };
    }
}
