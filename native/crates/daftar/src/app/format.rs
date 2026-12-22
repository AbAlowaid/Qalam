//! Looks of cells: fonts, colours, number formats, borders and sizes that follow the content.
use super::view::*;
use super::*;
use crate::engine::edit::*;
use crate::engine::style::*;
use warraq_chart::numfmt;
use warraq_ui::text::{Para, TextLayout};

pub const FORMATS: [(&str, &str, &str, &str); 17] = [
    ("General", "Automatic", "تلقائي", "1234.5"),
    ("#,##0.00", "Number", "رقم", "1234.5"),
    ("#,##0", "Number, no decimals", "رقم بدون كسور", "1234.5"),
    ("0%", "Percent", "نسبة مئوية", "0.12"),
    ("currency", "Currency", "عملة", "1234.5"),
    ("accounting", "Accounting", "محاسبي", "1234.5"),
    ("0.00E+00", "Scientific", "علمي", "1234.5"),
    ("# ?/?", "Fraction", "كسر", "1.5"),
    ("dd/mm/yyyy", "Date", "تاريخ", "45356"),
    ("d mmmm yyyy", "Long date", "تاريخ طويل", "45356"),
    ("[$-hijri]d/m/yyyy", "Hijri date", "تاريخ هجري", "45356"),
    (
        "[$-hijri]d mmmm yyyy",
        "Hijri date, long",
        "تاريخ هجري طويل",
        "45356",
    ),
    ("hh:mm", "Time", "وقت", "0.6042"),
    ("dd/mm/yyyy hh:mm", "Date and time", "تاريخ ووقت", "45356.6"),
    ("[h]:mm:ss", "Duration", "مدة", "1.5"),
    ("@", "Plain text", "نص عادي", "نص"),
    (
        "[$-arab]#,##0.00",
        "Arabic digits (٠١٢)",
        "الأرقام العربية (٠١٢)",
        "1234.5",
    ),
];
/// The currency of the interface language, as a format.
pub fn currency(ar: bool, accounting: bool) -> &'static str {
    match (ar, accounting) {
        (true, false) => "#,##0.00 \"ر.س\"",
        (true, true) => "_-* #,##0.00 \"ر.س\"_-;-* #,##0.00 \"ر.س\"_-;_-* \"-\" \"ر.س\"_-;_-@_-",
        (false, false) => "\"$\"#,##0.00",
        (false, true) => "_(\"$\"* #,##0.00_);_(\"$\"* (#,##0.00);_(\"$\"* \"-\"??_);_(@_)",
    }
}

impl Daftar {
    pub fn style(&self) -> Arc<Style> {
        let at = self.at();
        self.book().style_at(self.sheet(), at.r, at.c)
    }
    /// Restyles the selection as one undo step. Steps with the same key join.
    pub fn restyle(&mut self, key: u64, f: impl Fn(&mut Style)) {
        let (i, sel) = (self.i(), self.sel());
        self.doc.join(key, |b| b.restyle(i, &sel.ranges, f));
        self.fit_changed(&sel.ranges);
    }
    pub fn set_format(&mut self, code: &str) {
        let code = match code {
            "currency" => currency(self.ar, false),
            "accounting" => currency(self.ar, true),
            c => c,
        }
        .to_string();
        self.restyle(0, |s| s.set_format(&code));
    }
    pub fn step_decimals(&mut self, by: i32) {
        let at = self.at();
        let code = self.style().code().to_string();
        let code = if code == "General" {
            // Start from the decimals now shown.
            let t = numfmt::num_to_str(self.sheet().value(at.r, at.c).num().unwrap_or(0.));
            let n = (t.split_once('.').map_or(0, |x| x.1.len()) as i32 + by).clamp(0, 15) as usize;
            if n == 0 {
                "0".to_string()
            } else {
                format!("0.{}", "0".repeat(n))
            }
        } else {
            numfmt::change_decimals(&code, by)
        };
        self.restyle(0, |s| s.set_format(&code));
    }
    pub fn set_size(&mut self, pt: f32) {
        let v = (pt.clamp(1., 400.) * 2.).round() as u16;
        self.restyle(0x51, |s| s.size = v);
    }
    /// The height a row needs for its content.
    fn row_height(b: &Book, i: usize, r: u32) -> f32 {
        let s = &b.sheets[i];
        let mut h = s.heights.default;
        let mut known: HashMap<u32, f32> = HashMap::new();
        for (_, c) in s.cells_in(range(r, 0, r, MAX_COLS - 1)) {
            if s.merge_at(r, c).is_some_and(|m| m.rows() > 1) {
                continue;
            }
            let v = s.value(r, c);
            let st = b.style_at(s, r, c);
            let text = matches!(v, Value::Text(_));
            let ts = text_style(b, &st, 1.);
            let line = *known.entry(ts.size.to_bits()).or_insert_with(|| {
                if ts.size <= 17. {
                    0.
                } else {
                    TextLayout::plain("Xغ", &ts, &Para::default()).height + 4.
                }
            });
            h = h.max(line);
            if st.rotation != 0 && !v.is_blank() {
                let l = TextLayout::plain(&b.text(s, r, c), &ts, &Para::default());
                let a = (st.rotation as f32).to_radians();
                h = h.max(l.width * a.sin().abs() + l.height * a.cos() + 6.);
            } else if text && (st.wrap || v.text().contains('\n')) {
                let w = s.block(r, c);
                let w = (w.c1..=w.c2).map(|c| s.widths.get(c)).sum::<f32>()
                    - 10.
                    - st.indent as f32 * 9.;
                let l = TextLayout::plain(
                    &v.text(),
                    &ts,
                    &Para {
                        width: w.max(8.),
                        wrap: st.wrap,
                        ..Default::default()
                    },
                );
                h = h.max(l.height + 5.);
            }
        }
        h.ceil().min(545.)
    }
    /// Rows whose height was not set by hand follow what changed in them. Part of the same undo step.
    pub fn fit_changed(&mut self, ranges: &[Range]) {
        let i = self.i();
        let s = self.sheet();
        let mut rows: Vec<u32> = vec![];
        for g in ranges.iter().filter_map(|g| s.clamp(*g)) {
            rows.extend((g.r1..=g.r2).take(2000));
        }
        rows.dedup();
        let b = self.book();
        let new: Vec<(u32, f32)> = rows
            .into_iter()
            .filter(|r| !s.heights.full(*r).fixed && !s.heights.hidden(*r))
            .map(|r| (r, Self::row_height(b, i, r)))
            .filter(|(r, h)| (s.heights.get(*r) - h).abs() > 0.5)
            .collect();
        if !new.is_empty() {
            self.doc.amend(|b| {
                for (r, h) in new {
                    b.resize(i, true, [r], h, false);
                }
            });
        }
    }
    /// Wrapped rows after a column changed width.
    pub fn refit_wrapped(&mut self) {
        if let Some(g) = self.sheet().used().filter(|g| g.rows() <= 2000) {
            self.fit_changed(&[g]);
        }
    }
    /// Sizes rows or columns to their content.
    pub fn fit(&mut self, rows: bool, lines: &[Range]) {
        let i = self.i();
        let b = self.book();
        let s = self.sheet();
        let Some(u) = s.used() else { return };
        let mut new = vec![];
        for g in lines {
            if rows {
                new.extend(
                    (g.r1..=g.r2.min(u.r2))
                        .take(5000)
                        .map(|r| (r, Self::row_height(b, i, r))),
                );
                continue;
            }
            for c in g.c1..=g.c2.min(u.c2) {
                let mut widest = 0f32;
                let mut seen = 0;
                // The longest texts decide, so only those are measured.
                let mut best: Vec<(usize, u32)> = vec![];
                s.each_value(range(0, c, MAX_ROWS - 1, c), |r, _, v| {
                    if !v.is_empty()
                        && !s.heights.hidden(r)
                        && s.merge_at(r, c).is_none_or(|m| m.cols() == 1)
                    {
                        let n = b
                            .text(s, r, c)
                            .lines()
                            .map(|l| l.chars().count())
                            .max()
                            .unwrap_or(0)
                            * pt_size(b, &b.style_at(s, r, c)) as usize;
                        best.push((n, r));
                        seen += 1;
                    }
                    seen < 200_000
                });
                best.sort_unstable_by(|a, b| b.cmp(a));
                for (_, r) in best.into_iter().take(24) {
                    let st = b.style_at(s, r, c);
                    let l = TextLayout::plain(
                        &b.text(s, r, c),
                        &text_style(b, &st, 1.),
                        &Para::default(),
                    );
                    let button = if s.filter.as_ref().is_some_and(|f| f.range.r1 == r) {
                        20.
                    } else {
                        0.
                    };
                    widest = widest.max(l.width + 13. + st.indent as f32 * 9. + button);
                }
                if widest > 0. {
                    new.push((c, widest.ceil().clamp(24., 800.)));
                }
            }
        }
        self.change(|b, i| {
            for (l, size) in new {
                b.resize(i, rows, [l], size, !rows);
            }
        });
        if !rows {
            self.refit_wrapped();
        }
    }
    /// The stored side for a side on screen. Right-to-left sheets are mirrored.
    pub fn stored_side(&self, e: Edges) -> Edges {
        match e {
            Edges::Left if self.sheet().rtl => Edges::Right,
            Edges::Right if self.sheet().rtl => Edges::Left,
            e => e,
        }
    }
    pub fn borders(&mut self, edges: Edges, line: Line, color: Option<u32>) {
        let sel = self.sel();
        let edges = self.stored_side(edges);
        self.change(|b, i| {
            for g in &sel.ranges {
                b.border(
                    i,
                    *g,
                    edges,
                    (edges != Edges::None).then_some(Border { line, color }),
                );
            }
        });
    }
}
