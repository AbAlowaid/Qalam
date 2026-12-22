//! Pivot tables. The result is ordinary formulas on a sheet of its own, so it follows the data and opens the same
//! way in other programs. Refreshing reads the source again to find new rows and groups.
use super::book::Book;
use super::edit::Clear;
use super::func::line_order;
use super::sheet::Formula;
use super::style::*;
use super::value::*;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Total {
    #[default]
    Sum,
    Count,
    Average,
    Min,
    Max,
}
impl Total {
    pub const ALL: [(Total, &'static str, &'static str); 5] = [
        (Total::Sum, "Sum", "مجموع"),
        (Total::Count, "Count", "عدد"),
        (Total::Average, "Average", "متوسط"),
        (Total::Min, "Min", "الأدنى"),
        (Total::Max, "Max", "الأعلى"),
    ];
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pivot {
    pub sheet: u32,
    pub src: Range,
    pub row: u32,
    pub col: Option<u32>,
    pub value: u32,
    pub total: Total,
    pub totals: bool,
}
#[derive(Debug, PartialEq)]
pub enum Problem {
    NoData,
    TooBig,
}
impl Problem {
    pub fn text(&self, ar: bool) -> &'static str {
        match (self, ar) {
            (Problem::NoData, false) => "The source has no data rows under its headings.",
            (Problem::NoData, true) => "لا توجد صفوف بيانات تحت العناوين في المصدر.",
            (Problem::TooBig, false) => {
                "This pivot would be too large. Choose a field with fewer distinct values."
            }
            (Problem::TooBig, true) => {
                "سيكون هذا الجدول المحوري كبيراً جداً. اختر حقلاً بقيم متميزة أقل."
            }
        }
    }
}
pub fn fields(b: &Book, sheet: usize, src: Range, ar: bool) -> Vec<String> {
    let s = &b.sheets[sheet];
    (src.c1..=src.c2)
        .map(|c| {
            Some(b.text(s, src.r1, c))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| {
                    format!("{} {}", if ar { "عمود" } else { "Column" }, col_name(c))
                })
        })
        .collect()
}
fn criterion(at: &str, key: &Value) -> String {
    match key {
        v if v.is_blank() => "\"\"".into(),
        Value::Text(t) if t.contains(['*', '?', '~']) || t.starts_with(['<', '>', '=']) => {
            format!("\"=\"&SUBSTITUTE(SUBSTITUTE(SUBSTITUTE({at},\"~\",\"~~\"),\"*\",\"~*\"),\"?\",\"~?\")")
        }
        _ => at.into(),
    }
}
/// Writes the pivot over a sheet. The sheet is cleared first.
pub fn write(b: &mut Book, target: usize, p: &Pivot, ar: bool) -> Result<(), Problem> {
    let src = b.by_id(p.sheet).ok_or(Problem::NoData)?;
    let s = b.sheets[src].clone();
    let (r1, r2) = (p.src.r1 + 1, p.src.r2.min(s.extent().0.max(1) - 1));
    if r2 < r1 {
        return Err(Problem::NoData);
    }
    let names = fields(b, src, p.src, ar);
    let groups = |c: u32| {
        let mut seen = HashSet::new();
        let mut v: Vec<Value> = (r1..=r2)
            .map(|r| s.value(r, c))
            .filter(|v| {
                seen.insert(if v.is_blank() {
                    Some(super::eval::Key::Blank)
                } else {
                    super::eval::Key::of(v)
                })
            })
            .collect();
        v.sort_by(|a, b| line_order(a, b, false));
        v
    };
    let (rows, cols) = (groups(p.row), p.col.map(groups));
    if rows.len() * cols.as_ref().map_or(1, Vec::len) > 200_000
        || cols
            .as_ref()
            .is_some_and(|c| c.len() + 2 > MAX_COLS as usize)
    {
        return Err(Problem::TooBig);
    }
    let q = quote_sheet(&s.name);
    let area = |c: u32| format!("{q}!{}", range(r1, c, r2, c).abs_name());
    let (rr, cr, vr) = (area(p.row), p.col.map(area), area(p.value));
    let field = |c: u32| names[(c - p.src.c1) as usize].clone();
    let t = Total::ALL
        .iter()
        .find(|t| t.0 == p.total)
        .unwrap_or(&Total::ALL[0]);
    let label = if ar {
        format!("{} لـ {}", t.2, field(p.value))
    } else {
        format!("{} of {}", t.1, field(p.value))
    };
    let grand = if ar {
        "المجموع الكلي"
    } else {
        "Grand total"
    };
    let body = |rk: Option<(&str, &Value)>, ck: Option<(&str, &Value)>| {
        let mut c = vec![];
        if let Some((at, k)) = rk {
            c.push(format!("{rr},{}", criterion(at, k)));
        }
        if let (Some((at, k)), Some(cr)) = (ck, &cr) {
            c.push(format!("{cr},{}", criterion(at, k)));
        }
        let c = c.join(",");
        match (p.total, c.is_empty()) {
            (Total::Sum, true) => format!("SUM({vr})"),
            (Total::Sum, _) => format!("SUMIFS({vr},{c})"),
            (Total::Count, true) => format!("COUNTIFS({vr},\"<>\")"),
            (Total::Count, _) => format!("COUNTIFS({c},{vr},\"<>\")"),
            (Total::Average, true) => format!("IFERROR(AVERAGE({vr}),\"\")"),
            (Total::Average, _) => format!("IFERROR(AVERAGEIFS({vr},{c}),\"\")"),
            (Total::Min, true) => format!("IF(COUNT({vr})=0,\"\",MIN({vr}))"),
            (Total::Min, _) => format!("IF(COUNTIFS({c})=0,\"\",MINIFS({vr},{c}))"),
            (Total::Max, true) => format!("IF(COUNT({vr})=0,\"\",MAX({vr}))"),
            (Total::Max, _) => format!("IF(COUNTIFS({c})=0,\"\",MAXIFS({vr},{c}))"),
        }
    };
    let code = |c: u32| b.styles.get(s.style(r1, c)).format.clone();
    let (row_code, col_code, value_code) = (
        code(p.row),
        p.col.and_then(code),
        if p.total == Total::Count {
            None
        } else {
            code(p.value)
        },
    );
    if let Some(u) = b.sheets[target].used() {
        b.clear(target, &[u], Clear::All);
    }
    let top = if cols.is_some() { 2 } else { 1 };
    let n_cols = cols.as_ref().map_or(1, Vec::len) as u32;
    let across = cols.is_some() && p.totals;
    let (last_row, last_col) = (
        top + rows.len() as u32 - 1 + p.totals as u32,
        n_cols + across as u32,
    );
    let shown = |k: &Value| {
        if k.is_blank() {
            if ar { "(فارغ)" } else { "(blank)" }.into()
        } else {
            k.clone()
        }
    };
    let mut cells: Vec<(u32, u32, Result<Value, String>)> = vec![];
    if let (Some(c), Some(keys)) = (p.col, &cols) {
        cells.extend([
            (0, 0, Ok(label.into())),
            (0, 1, Ok(field(c).into())),
            (1, 0, Ok(field(p.row).into())),
        ]);
        cells.extend(
            keys.iter()
                .enumerate()
                .map(|(j, k)| (1, 1 + j as u32, Ok(shown(k)))),
        );
        if p.totals {
            cells.push((1, last_col, Ok(grand.into())));
        }
    } else {
        cells.extend([(0, 0, Ok(field(p.row).into())), (0, 1, Ok(label.into()))]);
    }
    let heads: Vec<(String, Option<&Value>)> = (0..n_cols)
        .map(|j| {
            (
                format!("{}$2", col_name(1 + j)),
                cols.as_ref().map(|c| &c[j as usize]),
            )
        })
        .collect();
    let lines = rows.iter().map(Some).chain(p.totals.then_some(None));
    for (i, k) in lines.enumerate() {
        let r = top + i as u32;
        let at = format!("$A{}", r + 1);
        cells.push((r, 0, Ok(k.map_or(grand.into(), shown))));
        let rk = k.map(|k| (at.as_str(), k));
        for (j, (h, ck)) in heads.iter().enumerate() {
            cells.push((r, 1 + j as u32, Err(body(rk, ck.map(|k| (h.as_str(), k))))));
        }
        if across {
            cells.push((r, last_col, Err(body(rk, None))));
        }
    }
    let x = b.sheet_mut(target);
    for (r, c, v) in cells {
        match v {
            Ok(v) => x.set_value(r, c, v),
            Err(f) => x.set_formula(r, c, Some(Formula::new(&f))),
        }
    }
    let mut widths = (*x.widths).clone();
    widths.edit(0..=last_col, |c, w| {
        w.size = if c == 0 { 170. } else { 120. }
    });
    x.widths = Arc::new(widths);
    x.freeze = cell(top, 1);
    x.pivot = Some(Arc::new(p.clone()));
    let edge = |line| {
        Some(Border {
            line,
            color: Some(0x7A8589),
        })
    };
    b.restyle(target, &[range(0, 0, top - 1, last_col)], |s| {
        s.bold = true;
        s.borders[BOTTOM] = edge(Line::Medium)
    });
    b.restyle(target, &[range(top, 0, last_row, 0)], |s| {
        s.bold = true;
        s.format.clone_from(&row_code)
    });
    b.restyle(target, &[range(top, 1, last_row, last_col)], |s| {
        s.format.clone_from(&value_code)
    });
    if p.totals {
        b.restyle(target, &[range(last_row, 0, last_row, last_col)], |s| {
            s.bold = true;
            s.borders[TOP] = edge(Line::Thin)
        });
        if across {
            b.restyle(target, &[range(top, last_col, last_row, last_col)], |s| {
                s.bold = true
            });
        }
    }
    b.restyle(target, &[range(top - 1, 1, top - 1, last_col)], |s| {
        s.halign = HAlign::Right;
        if cols.is_some() {
            s.format.clone_from(&col_code)
        }
    });
    Ok(())
}
