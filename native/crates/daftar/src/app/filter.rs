//! The filter list under a heading, and sorting from it.
use super::*;
use std::collections::HashSet;
use warraq_ui::edit::TextEdit;
use warraq_ui::text::Align;

pub struct Popup {
    pub col: u32,
    values: Vec<(Arc<str>, usize)>,
    off: HashSet<Arc<str>>,
    search: TextEdit,
    cond: usize,
    a: TextEdit,
    b: TextEdit,
}
pub const CONDITIONS: [(Option<FilterOp>, &str, &str, u8); 18] = [
    (None, "No condition", "بلا شرط", 0),
    (Some(FilterOp::Equal), "Is", "يساوي", 1),
    (Some(FilterOp::NotEqual), "Is not", "لا يساوي", 1),
    (Some(FilterOp::Contains), "Contains", "يحتوي على", 1),
    (
        Some(FilterOp::NotContains),
        "Does not contain",
        "لا يحتوي على",
        1,
    ),
    (Some(FilterOp::Begins), "Begins with", "يبدأ بـ", 1),
    (Some(FilterOp::Ends), "Ends with", "ينتهي بـ", 1),
    (Some(FilterOp::Greater), "Greater than", "أكبر من", 1),
    (
        Some(FilterOp::GreaterEqual),
        "Greater or equal",
        "أكبر من أو يساوي",
        1,
    ),
    (Some(FilterOp::Less), "Less than", "أصغر من", 1),
    (
        Some(FilterOp::LessEqual),
        "Less or equal",
        "أصغر من أو يساوي",
        1,
    ),
    (Some(FilterOp::Between), "Between", "بين", 2),
    (Some(FilterOp::Blank), "Empty", "فارغ", 0),
    (Some(FilterOp::NotBlank), "Not empty", "غير فارغ", 0),
    (Some(FilterOp::Top), "Largest", "الأكبر", 1),
    (Some(FilterOp::Bottom), "Smallest", "الأصغر", 1),
    (Some(FilterOp::Above), "Above average", "فوق المتوسط", 0),
    (Some(FilterOp::Below), "Below average", "تحت المتوسط", 0),
];
impl Daftar {
    pub fn toggle_filter(&mut self, cx: &mut Cx) {
        if self.sheet().filter.is_some() {
            return self.change(|b, i| {
                b.sheet_mut(i).filter = None;
                b.filter(i);
            });
        }
        let g = self.region();
        let Some(g) = self.sheet().clamp(g).filter(|g| g.rows() > 1) else {
            return cx.toast(cx.tr(
                "Select a list with a heading row first.",
                "حدّد أولاً قائمة لها صف عناوين.",
            ));
        };
        self.change(|b, i| {
            b.sheet_mut(i).filter = Some(Arc::new(Filter {
                range: g,
                cols: Default::default(),
            }))
        });
    }
    pub fn clear_filters(&mut self) {
        self.change(|b, i| {
            if let Some(f) = &mut b.sheet_mut(i).filter {
                Arc::make_mut(f).cols.clear();
            }
            b.filter(i);
        });
    }
    pub fn open_filter(&mut self, ui: &mut Ui, c: u32, at: Rect) {
        let values = self.book().choices(self.i(), c);
        let now = self
            .sheet()
            .filter
            .as_ref()
            .and_then(|f| f.cols.get(&c).cloned());
        let (mut off, mut cond, mut a, mut b) = (HashSet::new(), 0, String::new(), String::new());
        match now {
            Some(FilterBy::Hide(h)) => off = h,
            Some(FilterBy::Cond { op, a: x, b: y }) => {
                cond = CONDITIONS.iter().position(|k| k.0 == Some(op)).unwrap_or(0);
                (a, b) = (x, y);
            }
            None => {}
        }
        self.popup = Some(Popup {
            col: c,
            values,
            off,
            search: TextEdit::new(""),
            cond,
            a: TextEdit::new(a),
            b: TextEdit::new(b),
        });
        let id = ui.id("filter-popup");
        ui.open_popup(id, at);
    }
    fn set_filter(&mut self, c: u32, by: Option<FilterBy>) {
        self.change(|b, i| {
            if let Some(f) = &mut b.sheet_mut(i).filter {
                let f = Arc::make_mut(f);
                match by {
                    Some(v) => _ = f.cols.insert(c, v),
                    None => _ = f.cols.remove(&c),
                }
            }
            b.filter(i);
        });
    }
    pub fn filter_popup(&mut self, ui: &mut Ui) {
        let id = ui.id("filter-popup");
        let Some(mut q) = self.popup.take() else {
            return;
        };
        if !ui.popup_open(id) {
            return;
        }
        enum Do {
            Sort(bool),
            Apply,
            Clear,
        }
        let h = 456_f32.min(ui.size.h - 40.);
        let act = ui.popup(id, 280., h, |ui, r| {
            let t = ui.t;
            let b = r.inset(8., 8.);
            let mut act = None;
            let (s1, b) = b.top(30.);
            let (s2, b) = b.top(34.);
            let l = ui.tr("Sort A → Z", "ترتيب أ → ي").to_string();
            if ui.button(s1, &l, "sortAsc", false, true) {
                act = Some(Do::Sort(false));
            }
            let l = ui.tr("Sort Z → A", "ترتيب ي → أ").to_string();
            if ui.button(
                rect(s2.x, s2.y + 4., s2.w, 30.),
                &l,
                "sortDesc",
                false,
                true,
            ) {
                act = Some(Do::Sort(true));
            }
            let (_, b) = b.top(8.);
            let (c, b) = b.top(30.);
            let names: Vec<&str> = CONDITIONS.iter().map(|k| ui.tr(k.1, k.2)).collect();
            let label = ui.tr("Condition", "الشرط").to_string();
            if let Some(k) = ui.select("filter-cond", c, &label, &names, q.cond) {
                q.cond = k;
            }
            let needs = CONDITIONS[q.cond].3;
            let mut b = b.top(6.).1;
            if needs > 0 {
                let (f, rest) = b.top(30.);
                b = rest.top(6.).1;
                let label = ui.tr("Value", "القيمة").to_string();
                let (f1, f2) = if needs == 2 {
                    (
                        f.start(f.w / 2. - 3., ui.ar).0,
                        Some(f.end(f.w / 2. - 3., ui.ar).0),
                    )
                } else {
                    (f, None)
                };
                ui.text_box("filter-a", f1, &label, &label, &mut q.a);
                if let Some(f2) = f2 {
                    ui.text_box("filter-b", f2, &label, &label, &mut q.b);
                }
            }
            let (foot, mut b) = b.bottom_strip(34.);
            if q.cond == 0 {
                let (f, rest) = b.top(30.);
                let label = ui.tr("Search values", "بحث في القيم").to_string();
                ui.text_box("filter-search", f, &label, &label, &mut q.search);
                b = rest.top(4.).1;
                let find = q.search.text.trim().to_lowercase();
                let shown: Vec<usize> = (0..q.values.len())
                    .filter(|k| find.is_empty() || q.values[*k].0.to_lowercase().contains(&find))
                    .collect();
                let list = b.bottom_strip(4.).1;
                ui.p.round_stroke(list, 6., t.line, 1.);
                let row = 26.;
                ui.scroll(
                    "filter-list",
                    list.inset(2., 2.),
                    (shown.len() + 1) as f32 * row,
                    |ui, b| {
                        let all = !shown.iter().any(|k| q.off.contains(&q.values[*k].0));
                        let mut v = all;
                        let label = ui.tr("Select all", "تحديد الكل").to_string();
                        if ui.checkbox(rect(b.x + 6., b.y, b.w - 20., row), &label, &mut v) {
                            for k in &shown {
                                if v {
                                    q.off.remove(&q.values[*k].0);
                                } else {
                                    q.off.insert(q.values[*k].0.clone());
                                }
                            }
                        }
                        let clip = ui.clip_rect();
                        for (n, k) in shown.iter().enumerate() {
                            let y = b.y + (n + 1) as f32 * row;
                            if y + row < clip.y || y > clip.bottom() {
                                continue;
                            }
                            let (name, count) = &q.values[*k];
                            let label = if name.is_empty() {
                                ui.tr("(Blank)", "(فارغ)").to_string()
                            } else {
                                name.to_string()
                            };
                            let r = rect(b.x + 6., y, b.w - 20., row);
                            let (num, r) = r.end(44., ui.ar);
                            ui.label(num, &digits(count, ui.ar), 11.5, 400, t.ink3, Align::End);
                            let mut on = !q.off.contains(name);
                            if ui.checkbox(r, &label, &mut on) {
                                if on {
                                    q.off.remove(name);
                                } else {
                                    q.off.insert(name.clone());
                                }
                            }
                        }
                    },
                );
            }
            let w = foot.w / 2. - 4.;
            let l = ui.tr("Apply", "تطبيق").to_string();
            if ui.button(foot.start(w, ui.ar).0, &l, "", true, true) {
                act = Some(Do::Apply);
            }
            let l = ui.tr("Clear", "مسح").to_string();
            if ui.button(foot.end(w, ui.ar).0, &l, "", false, true) {
                act = Some(Do::Clear);
            }
            act
        });
        let c = q.col;
        match act.flatten() {
            None => {
                self.popup = Some(q);
                return;
            }
            Some(Do::Sort(down)) => {
                if let Some(f) = self.sheet().filter.clone() {
                    self.change(|b, i| b.sort(i, f.range, &[(c, down)], true));
                }
            }
            Some(Do::Clear) => self.set_filter(c, None),
            Some(Do::Apply) => {
                let by = match CONDITIONS[q.cond].0 {
                    Some(op) => Some(FilterBy::Cond {
                        op,
                        a: q.a.text.trim().into(),
                        b: q.b.text.trim().into(),
                    }),
                    None => Some(FilterBy::Hide(q.off))
                        .filter(|f| !matches!(f, FilterBy::Hide(h) if h.is_empty())),
                };
                self.set_filter(c, by);
            }
        }
        ui.close_popup(id);
        self.refocus = true;
    }
    pub fn quick_sort(&mut self, down: bool, cx: &mut Cx) {
        let sel = self.sel();
        let g = self.region();
        let g = if sel.last().is_cell() {
            g
        } else {
            self.sheet().clamp(sel.last()).unwrap_or(g)
        };
        if g.rows() < 2 {
            return cx.toast(cx.tr("There is nothing to sort here.", "لا يوجد ما يُرتب هنا."));
        }
        let header = self.has_header(g);
        let c = sel.at.c;
        self.change(|b, i| b.sort(i, g, &[(c, down)], header));
        if !sel.last().is_cell() {
            self.view().sel = sel;
        }
    }
    /// Whether the first row looks like headings: text above other kinds of values, or a filter's first row.
    pub fn has_header(&self, g: Range) -> bool {
        let s = self.sheet();
        if g.rows() < 2 {
            return false;
        }
        if s.filter.as_ref().is_some_and(|f| f.range.r1 == g.r1)
            || self
                .book()
                .table_at(s.id, g.r1, g.c1)
                .is_some_and(|t| t.headers && t.range.r1 == g.r1)
        {
            return true;
        }
        let kinds = |r: u32| (g.c1..=g.c2).map(|c| s.value(r, c)).collect::<Vec<_>>();
        let (a, b) = (kinds(g.r1), kinds(g.r1 + 1));
        let text = |v: &Value| matches!(v, Value::Text(_)) || v.is_empty();
        let bold = |r: u32| {
            (g.c1..=g.c2)
                .filter(|c| !s.value(r, *c).is_empty())
                .all(|c| self.book().style_at(s, r, c).bold)
        };
        a.iter().all(text)
            && a.iter().any(|v| !v.is_empty())
            && (b.iter().any(|v| !text(v)) || (bold(g.r1) && !bold(g.r1 + 1)))
    }
}
