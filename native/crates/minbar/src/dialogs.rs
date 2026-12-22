//! Dialogs and the find bar.
use crate::board as clipboard;
use crate::editor::*;
use crate::model::*;
use crate::render::{self, Cache};
use crate::templates;
use std::ops::Range;
use std::sync::Arc;
use warraq_chart as chart;
use warraq_ui::edit::{pos, TextEdit};
use warraq_ui::editor::*;
use warraq_ui::gfx::Image;
use warraq_ui::text::Align;
use warraq_ui::theme::{rect, Rect};
use warraq_ui::ui::*;

pub enum Dialog {
    Link(TextEdit),
    Alt(u32, TextEdit),
    Stats,
    /// Preview of each template, drawn when the dialog opens.
    Templates(Vec<Image>),
    /// Asks before mirroring every slide.
    Direction(bool),
    Chart(Box<ChartForm>),
}
pub struct ChartForm {
    obj: u32,
    chart: chart::Chart,
    title: TextEdit,
    x: TextEdit,
    y: TextEdit,
    names: Vec<TextEdit>,
    /// First column: categories, or horizontal values of a scatter chart.
    first: Vec<TextEdit>,
    /// By series, then row.
    values: Vec<Vec<TextEdit>>,
    across: f32,
    error: String,
}
const MAX_POINTS: usize = 500;
const MAX_SERIES: usize = 24;
fn num(v: f64) -> String {
    format!("{v}")
}
fn parse(s: &str) -> Result<Option<f64>, ()> {
    let s: String = s
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '٬' | ' ' | '\u{a0}'))
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - 0x660) as u8),
            '٫' => '.',
            c => c,
        })
        .collect();
    if s.is_empty() {
        return Ok(None);
    }
    // "1,250" groups thousands, "1,5" is a decimal comma.
    let s = match s.rsplit_once(',') {
        Some((_, b)) if b.len() == 3 || s.contains('.') => s.replace(',', ""),
        Some(_) => s.replacen(',', ".", 1),
        None => s,
    };
    let (s, k) = match s.strip_suffix(['%', '٪']) {
        Some(s) => (s, 0.01),
        None => (&*s, 1.),
    };
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 1e100)
        .map(|v| Some(v * k))
        .ok_or(())
}
impl ChartForm {
    fn new(obj: u32, c: &chart::Chart) -> ChartForm {
        let n = c.len().clamp(1, MAX_POINTS);
        let scatter = c.kind == chart::Kind::Scatter;
        let cell = |v: Option<&Option<f64>>| {
            TextEdit::new(v.copied().flatten().map(num).unwrap_or_default())
        };
        ChartForm {
            obj,
            title: TextEdit::new(&*c.title),
            x: TextEdit::new(&*c.x.title),
            y: TextEdit::new(&*c.y.title),
            names: c.series.iter().map(|s| TextEdit::new(&*s.name)).collect(),
            first: (0..n)
                .map(|i| match c.series.first() {
                    Some(s) if scatter => cell(s.x.get(i)),
                    _ => TextEdit::new(c.categories.get(i).cloned().unwrap_or_default()),
                })
                .collect(),
            values: c
                .series
                .iter()
                .map(|s| (0..n).map(|i| cell(s.values.get(i))).collect())
                .collect(),
            chart: c.clone(),
            across: 0.,
            error: String::new(),
        }
    }
    fn resize(&mut self, rows: usize, cols: usize, ar: bool) {
        let (rows, cols) = (rows.clamp(1, MAX_POINTS), cols.clamp(1, MAX_SERIES));
        let blank = || TextEdit::new("");
        self.first.resize_with(rows, blank);
        while self.names.len() < cols {
            let i = self.names.len() + 1;
            self.names.push(TextEdit::new(if ar {
                format!("سلسلة {}", digits(i, true))
            } else {
                format!("Series {i}")
            }));
            self.values.push(vec![]);
            self.chart.series.push(Default::default())
        }
        self.names.truncate(cols);
        self.values.truncate(cols);
        self.chart.series.truncate(cols);
        for v in &mut self.values {
            v.resize_with(rows, blank)
        }
    }
    /// Fills cells from copied spreadsheet text, starting at a cell.
    fn fill(&mut self, row: usize, col: usize, text: &str, ar: bool) {
        let lines: Vec<Vec<&str>> = text
            .trim_end_matches(['\n', '\r'])
            .lines()
            .take(MAX_POINTS)
            .map(|l| l.split('\t').take(MAX_SERIES + 1).collect())
            .collect();
        let w = lines.iter().map(Vec::len).max().unwrap_or(0);
        self.resize(
            self.first.len().max(row + lines.len()),
            self.names.len().max((col + w).saturating_sub(1)),
            ar,
        );
        for (i, l) in lines.iter().enumerate() {
            for (j, s) in l.iter().enumerate() {
                let (i, j) = (row + i, col + j);
                let e = if j == 0 {
                    self.first.get_mut(i)
                } else {
                    self.values.get_mut(j - 1).and_then(|v| v.get_mut(i))
                };
                if let Some(e) = e {
                    *e = TextEdit::new(s.trim())
                }
            }
        }
    }
    fn build(&mut self, ar: bool) -> Option<chart::Chart> {
        let mut c = self.chart.clone();
        let l = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        if c.kind.round() && self.names.len() != 1 {
            self.error = l(
                "Pie and doughnut charts need a single series. Remove the extra series or choose another chart type.",
                "تحتاج المخططات الدائرية والحلقية إلى سلسلة واحدة. احذف السلاسل الإضافية أو اختر نوعاً آخر.",
            );
            return None;
        }
        let bad = |c: &chart::Chart| {
            if c.kind.round() {
                l(
                    "Enter valid, non-negative numbers for a circular chart.",
                    "أدخل أرقاماً صحيحة غير سالبة للمخطط الدائري.",
                )
            } else {
                l(
                    "Enter valid numbers or leave the cells blank.",
                    "أدخل أرقاماً صحيحة أو اترك الخلايا فارغة.",
                )
            }
        };
        let read = |v: &[TextEdit]| -> Result<Vec<Option<f64>>, ()> {
            v.iter().map(|e| parse(&e.text)).collect()
        };
        let scatter = c.kind == chart::Kind::Scatter;
        let xs = if scatter {
            read(&self.first)
        } else {
            Ok(vec![])
        };
        let Ok(xs) = xs else {
            self.error = bad(&c);
            return None;
        };
        for (i, s) in c.series.iter_mut().enumerate() {
            s.name = self.names[i].text.trim().into();
            match read(&self.values[i]) {
                Ok(v) if !(self.chart.kind.round() && v.iter().flatten().any(|v| *v < 0.)) => {
                    s.values = v
                }
                _ => {
                    self.error = bad(&self.chart);
                    return None;
                }
            }
            s.x = xs.clone()
        }
        c.categories = if scatter {
            vec![]
        } else {
            self.first
                .iter()
                .map(|e| e.text.trim().to_owned())
                .collect()
        };
        c.title = self.title.text.trim().into();
        c.x.title = self.x.text.trim().into();
        c.y.title = self.y.text.trim().into();
        c.points.truncate(self.first.len());
        c.link();
        Some(c)
    }
}
impl Minbar {
    pub fn open_chart(&mut self) {
        if let Some(o) = self.only().filter(|o| !o.lock) {
            if let Kind::Chart(c) = &o.kind {
                self.leave_text();
                self.dialog = Some(Dialog::Chart(Box::new(ChartForm::new(o.id, c))))
            }
        }
    }
    pub fn dialog_ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let enter = matches!(ui.ev, Event::Key(key::ENTER)) && !ui.mods().ctrl;
        /// Two buttons at the end of the bottom row: (apply, cancel).
        fn foot(ui: &mut Ui, r: Rect, ok: &str, on: bool) -> (bool, bool) {
            let q = r.bottom_strip(34.).0;
            let w = ui.button_width(ok, "").max(84.);
            let (a, rest) = q.end(w, ui.ar);
            let yes = ui.button(a, ok, "", true, on);
            let no = ui.tr("Cancel", "إلغاء").to_owned();
            let w = ui.button_width(&no, "").max(84.);
            let b = rest.end(8., ui.ar).1.end(w, ui.ar).0;
            (yes, ui.button(b, &no, "", false, true))
        }
        let close = match &mut d {
            Dialog::Link(e) => {
                let had = self.link_at().is_some();
                let (x, (go, no, gone, bad)) =
                    ui.modal("link", 440., 220., l("Link", "رابط"), |ui, r| {
                        let (a, rest) = r.top(20.);
                        ui.label(
                            a,
                            l("Address", "العنوان"),
                            12.5,
                            400,
                            ui.t.ink2,
                            Align::Start,
                        );
                        let q = rest.top(36.).0;
                        ui.text_box("url", q, l("Address", "العنوان"), "https://", e);
                        let on = enter && ui.box_focused("url");
                        let bad = !e.text.trim().is_empty() && clean_url(&e.text).is_none();
                        if bad {
                            let q = rect(r.x, q.bottom() + 8., r.w, 40.);
                            let s = l(
                                "Use an address that starts with http, https, mailto or tel.",
                                "استخدم عنواناً يبدأ بـ http أو https أو mailto أو tel.",
                            );
                            ui.paragraph(q, s, 12.5, ui.t.bad);
                        }
                        let mut gone = false;
                        if had {
                            let s = l("Remove link", "إزالة الرابط");
                            let w = ui.button_width(s, "");
                            let q = r.bottom_strip(34.).0.start(w, ar).0;
                            gone = ui.link(q, s)
                        }
                        let ok = !bad && !e.text.trim().is_empty();
                        let (yes, no) = foot(ui, r, l("Apply", "تطبيق"), ok);
                        (yes || on, no, gone, bad)
                    });
                if gone {
                    self.set_link(None);
                    true
                } else if go && !bad {
                    match clean_url(&e.text) {
                        Some(u) => {
                            self.set_link(Some(u.into()));
                            true
                        }
                        None => false,
                    }
                } else {
                    x || no
                }
            }
            Dialog::Alt(id, e) => {
                let title = l("Alternative text", "نص بديل");
                let (x, (go, no)) = ui.modal("alt", 460., 260., title, |ui, r| {
                    let hint = l(
                        "Describe this for people who cannot see it",
                        "صف هذا لمن لا يستطيعون رؤيته",
                    );
                    ui.text_box("alt-text", r.top(r.h - 50.).0, title, hint, e);
                    foot(ui, r, l("Apply", "تطبيق"), true)
                });
                if go {
                    let s: String = e.text.trim().chars().take(2000).collect();
                    self.edit(0, &[*id], |o| o.alt = s.clone())
                }
                go || x || no
            }
            Dialog::Stats => {
                let (mut chars, mut objs) = (0, 0);
                for s in &self.deck.slides {
                    objs += s.objs.iter().filter(|o| !o.is_empty_ph()).count();
                    for o in &s.objs {
                        o.each_body(&mut |_, _, b| {
                            chars += b
                                .flow
                                .paras
                                .iter()
                                .flat_map(|p| p.text.chars())
                                .filter(|c| !c.is_whitespace())
                                .count()
                        })
                    }
                }
                let rows = [
                    (l("Slides", "الشرائح"), self.deck.slides.len()),
                    (l("Words", "الكلمات"), self.deck.words()),
                    (l("Characters (no spaces)", "الأحرف (بلا مسافات)"), chars),
                    (l("Objects", "العناصر"), objs),
                ];
                ui.modal(
                    "stats",
                    360.,
                    230.,
                    l("Word count", "عدد الكلمات"),
                    |ui, r| {
                        for (i, (k, v)) in rows.iter().enumerate() {
                            let q = rect(r.x, r.y + i as f32 * 36., r.w, 36.);
                            let v = digits(v, ar);
                            ui.label(q, k, 13.5, 400, ui.t.ink2, Align::Start);
                            ui.label(q, &v, 15., 600, ui.t.ink, Align::End);
                            ui.p.fill(rect(q.x, q.bottom(), q.w, ui.p.px()), ui.t.line)
                        }
                    },
                )
                .0
            }
            Dialog::Templates(pics) => {
                if pics.is_empty() {
                    let mut c = Cache::default();
                    c.wait = true;
                    for t in &templates::LIST {
                        let deck = templates::build(t.0, ar);
                        c.sync(&deck);
                        let px = 200. * ui.p.scale();
                        let v = render::pixels(&deck, 0, px, false, ar, &mut c);
                        let (w, h, v) = v.unwrap_or((1, 1, vec![0; 4]));
                        pics.push(Image::from_bgra(w, h, v))
                    }
                }
                let title = l("New from a template", "جديد من قالب");
                let (x, go) = ui.modal("templates", 700., 470., title, |ui, r| {
                    let cols = ((r.w + 16.) / 216.).max(1.) as usize;
                    let w = (r.w - 14. - 16. * (cols - 1) as f32) / cols as f32;
                    let h = w * 9. / 16.;
                    let all = templates::LIST.len().div_ceil(cols) as f32 * (h + 66.);
                    ui.scroll("tpl", r, all, |ui, r| {
                        let mut go = None;
                        for (i, t) in templates::LIST.iter().enumerate() {
                            let x = (i % cols) as f32 * (w + 16.);
                            let x = if ar { r.right() - 14. - x - w } else { r.x + x };
                            let y = r.y + (i / cols) as f32 * (h + 66.) + 3.;
                            let q = rect(x, y, w, h);
                            let name = if ar { t.2 } else { t.1 };
                            let id = ui.id(("tpl", t.0));
                            let o =
                                ui.interact(id, rect(x, y, w, h + 58.), Role::Button, name, true);
                            ui.p.image(&pics[i], q);
                            let edge = if o.hovered || o.focused {
                                ui.t.accent
                            } else {
                                ui.t.line_strong
                            };
                            ui.p.round_stroke(q, 2., edge, if o.focused { 2.5 } else { 1. });
                            let q = rect(x, q.bottom() + 4., w, 22.);
                            ui.label(q, name, 13.5, 600, ui.t.ink, Align::Start);
                            let q = rect(x, q.bottom(), w, 32.);
                            ui.paragraph(q, if ar { t.4 } else { t.3 }, 12., ui.t.ink2);
                            if o.clicked {
                                go = Some(t.0)
                            }
                        }
                        go
                    })
                });
                if let Some(t) = go {
                    self.command("template", t, cx);
                }
                x || go.is_some()
            }
            Dialog::Direction(rtl) => {
                let title = l("Change direction", "تغيير الاتجاه");
                let (x, (go, no)) = ui.modal("direction", 420., 170., title, |ui, r| {
                    let s = l(
                        "The layout of every slide will be mirrored.",
                        "سيُعكس تخطيط كل الشرائح.",
                    );
                    ui.paragraph(r, s, 14., ui.t.ink);
                    foot(ui, r, l("Change", "تغيير"), true)
                });
                if go || enter {
                    let v = *rtl;
                    self.change(0, |m| crate::layouts::set_direction(&mut m.deck, v))
                }
                go || enter || x || no
            }
            Dialog::Chart(f) => {
                let title = l("Edit chart", "تحرير المخطط");
                let (x, (go, no)) = ui.modal("chart", 720., 600., title, |ui, r| {
                    chart_form(ui, r, f, ar, foot)
                });
                let mut done = false;
                if go {
                    if let Some(c) = f.build(ar) {
                        let c = Arc::new(c);
                        self.edit(0, &[f.obj], |o| {
                            if matches!(&o.kind, Kind::Chart(old) if **old != *c) {
                                o.kind = Kind::Chart(c.clone())
                            }
                        });
                        done = true
                    }
                }
                done || x || no
            }
        };
        if close {
            self.focus_stage = true;
            ui.again()
        } else if self.dialog.is_none() {
            self.dialog = Some(d)
        }
    }
}
type Foot = fn(&mut Ui, Rect, &str, bool) -> (bool, bool);
fn chart_form(ui: &mut Ui, r: Rect, f: &mut ChartForm, ar: bool, foot: Foot) -> (bool, bool) {
    let l = |a: &'static str, b: &'static str| if ar { b } else { a };
    let round = f.chart.kind.round();
    let caption = |ui: &mut Ui, q: Rect, s: &str| {
        let (a, b) = q.top(18.);
        ui.label(a, s, 12., 400, ui.t.ink2, Align::Start);
        b
    };
    let half = |q: Rect| {
        let w = (q.w - 12.) / 2.;
        (q.start(w, ar).0, q.end(w, ar).0)
    };
    let narrow = r.h < 440.;
    let mut y = r.y;
    let mut row = |h: f32| {
        let q = rect(r.x, y, r.w, h);
        y += h + if narrow { 4. } else { 8. };
        q
    };
    let (a, b) = half(row(52.));
    let k = l("Chart title", "عنوان المخطط");
    let q = caption(ui, a, k);
    ui.text_box("title", q, k, "", &mut f.title);
    let (b, c) = half(b);
    let k = l("Chart type", "نوع المخطط");
    let q = caption(ui, b, k);
    let names = chart::Kind::ALL.map(|k| k.name(ar));
    let at = chart::Kind::ALL
        .iter()
        .position(|k| *k == f.chart.kind)
        .unwrap_or(0);
    if let Some(i) = ui.select("kind", q, k, &names, at) {
        let old = f.chart.kind;
        f.chart.kind = chart::Kind::ALL[i.min(6)];
        let was = old == chart::Kind::Scatter;
        if was != (f.chart.kind == chart::Kind::Scatter) {
            // Names cannot be positions and positions make poor names.
            for (i, e) in f.first.iter_mut().enumerate() {
                *e = TextEdit::new(if was {
                    format!("{} {}", l("Category", "فئة"), digits(i + 1, ar))
                } else {
                    (i + 1).to_string()
                })
            }
        }
        f.error.clear();
        ui.again()
    }
    let k = l("Legend", "وسيلة الإيضاح");
    let q = caption(ui, c, k);
    const L: [chart::Legend; 5] = [
        chart::Legend::None,
        chart::Legend::Bottom,
        chart::Legend::Top,
        chart::Legend::Left,
        chart::Legend::Right,
    ];
    let names = [
        l("None", "بلا"),
        l("Bottom", "أسفل"),
        l("Top", "أعلى"),
        l("Left", "يسار"),
        l("Right", "يمين"),
    ];
    let at = L.iter().position(|x| *x == f.chart.legend).unwrap_or(0);
    if let Some(i) = ui.select("legend", q, k, &names, at) {
        f.chart.legend = L[i.min(4)]
    }
    if !round {
        let (a, b) = half(row(52.));
        let k = l("Horizontal axis", "المحور الأفقي");
        let q = caption(ui, a, k);
        ui.text_box("x-title", q, k, "", &mut f.x);
        let k = l("Vertical axis", "المحور الرأسي");
        let q = caption(ui, b, k);
        ui.text_box("y-title", q, k, "", &mut f.y);
    }
    let mut q = row(28.);
    let mut check = |ui: &mut Ui, s: &str, v: &mut bool| {
        let w = ui.measure(s, 13.5, 400) + 44.;
        let (a, rest) = q.start(w, ar);
        q = rest;
        ui.checkbox(a, s, v)
    };
    if !round {
        check(ui, l("Grid lines", "خطوط الشبكة"), &mut f.chart.y.grid);
    }
    let stacks = matches!(
        f.chart.kind,
        chart::Kind::Column | chart::Kind::Bar | chart::Kind::Area
    );
    if stacks {
        let mut on = f.chart.grouping != chart::Grouping::Clustered;
        if check(ui, l("Stacked series", "سلاسل مكدّسة"), &mut on) {
            f.chart.grouping = if on {
                chart::Grouping::Stacked
            } else {
                chart::Grouping::Clustered
            }
        }
    }
    check(
        ui,
        l("Show values", "إظهار القيم"),
        &mut f.chart.labels.value,
    );
    let bottom = r.bottom() - 34. - 40. - if f.error.is_empty() { 0. } else { 40. };
    let top = row(0.).y;
    let grid = rect(r.x, top, r.w, (bottom - top - 6.).max(60.));
    data_grid(ui, grid, f, ar);
    let q = rect(r.x, bottom, r.w, 30.);
    let (rows, cols) = (f.first.len(), f.names.len());
    let mut q = q;
    let mut size = None;
    for (s, on, to) in [
        (
            l("Add category", "إضافة فئة"),
            rows < MAX_POINTS,
            (rows + 1, cols),
        ),
        (
            l("Remove last category", "حذف آخر فئة"),
            rows > 1,
            (rows - 1, cols),
        ),
        (
            l("Add series", "إضافة سلسلة"),
            !round && cols < MAX_SERIES,
            (rows, cols + 1),
        ),
        (
            l("Remove last series", "حذف آخر سلسلة"),
            cols > 1,
            (rows, cols - 1),
        ),
    ] {
        let w = (r.w - 24.) / 4.;
        let (a, rest) = q.start(w, ar);
        q = rest.start(8., ar).1;
        if ui.button(a, s, "", false, on) {
            size = Some(to)
        }
    }
    if let Some((a, b)) = size {
        f.resize(a, b, ar);
        f.error.clear();
        ui.again()
    }
    if !f.error.is_empty() {
        let q = rect(r.x, bottom + 34., r.w, 36.);
        let s = f.error.clone();
        ui.paragraph(q, &s, 12.5, ui.t.bad);
    }
    foot(ui, r, l("Apply", "تطبيق"), true)
}
fn data_grid(ui: &mut Ui, r: Rect, f: &mut ChartForm, ar: bool) {
    let l = |a: &'static str, b: &'static str| if ar { b } else { a };
    const H: f32 = 32.;
    let scatter = f.chart.kind == chart::Kind::Scatter;
    ui.p.round_stroke(r, 6., ui.t.line, 1.);
    let r = r.inset(1., 1.);
    let lead = 150f32.min(r.w * 0.35);
    let view = r.w - lead - 14.;
    let w = (view / f.names.len() as f32).max(112.);
    let wide = w * f.names.len() as f32;
    let (bar, r) = if wide > view + 1. {
        let (b, r) = r.bottom_strip(12.);
        (Some(b), r)
    } else {
        f.across = 0.;
        (None, r)
    };
    if let Some(b) = bar {
        let id = ui.id("grid-bar");
        let max = wide - view;
        let old = if ar { max - f.across } else { f.across };
        let new = ui.scrollbar_h(id, b, wide + b.w - view, old);
        f.across = if ar { max - new } else { new }.clamp(0., max)
    }
    let x = |j: usize, across: f32| {
        let x = lead + j as f32 * w - across;
        if ar {
            r.right() - x - w
        } else {
            r.x + x
        }
    };
    let (head, body) = r.top(H);
    ui.p.fill(head, ui.t.paper2);
    let k = if scatter {
        l("Horizontal value", "القيمة الأفقية")
    } else {
        l("Category", "الفئة")
    };
    let q = head.start(lead, ar).0;
    ui.label(q.inset(10., 0.), k, 12.5, 600, ui.t.ink2, Align::Start);
    let cells = head.end(head.w - lead, ar).0;
    let across = f.across;
    ui.clip(cells, |ui| {
        for (j, e) in f.names.iter_mut().enumerate() {
            let k = format!("{} {}", l("Series name", "اسم السلسلة"), digits(j + 1, ar));
            let q = rect(x(j, across), head.y, w, H).inset(2., 2.);
            ui.text_box(("name", j), q, &k, "", e);
        }
    });
    // Enter moves down a column. Pasted spreadsheet cells fill the grid.
    let rows = f.first.len();
    let focus = (0..=f.names.len())
        .flat_map(|j| (0..rows).map(move |i| (i, j)))
        .find(|(i, j)| ui.box_focused(("cell", *i, *j)));
    if let Some((i, j)) = focus {
        let to = match ui.ev {
            Event::Key(key::ENTER | key::DOWN) => Some((i + 1).min(rows - 1)),
            Event::Key(key::UP) => Some(i.saturating_sub(1)),
            Event::Key(k) if k == b'V' as u16 && ui.mods().ctrl => {
                if let Some(s) = clipboard::text().filter(|s| s.contains(['\t', '\n'])) {
                    f.fill(i, j, &s, ar);
                    ui.ev = Event::None;
                    ui.again()
                }
                None
            }
            _ => None,
        };
        if let Some(n) = to {
            let id = ui.id(("cell", n, j));
            ui.focus(id);
            ui.ev = Event::None;
            ui.scroll_to("grid", n as f32 * H, (n + 1) as f32 * H, body.h);
            ui.again()
        }
    }
    let rows = f.first.len();
    ui.scroll("grid", body, rows as f32 * H, |ui, a| {
        let v = ui.clip_rect();
        let from = ((v.y - a.y) / H).max(0.) as usize;
        let to = (((v.bottom() - a.y) / H) as usize + 1).min(rows);
        for (i, e) in f.first.iter_mut().enumerate().take(to).skip(from) {
            let y = a.y + i as f32 * H;
            let q = rect(a.x, y, a.w, H).start(lead, ar).0.inset(2., 2.);
            let name = format!("{k} {}", digits(i + 1, ar));
            let id = ui.id(("cell", i, 0usize));
            ui.field(id, q, &name, "", e, true);
        }
        let cells = rect(a.x, v.y, a.w, v.h).end(a.w - lead, ar).0;
        ui.clip(cells, |ui| {
            for i in from..to {
                for (j, v) in f.values.iter_mut().enumerate() {
                    let q = rect(x(j, across), a.y + i as f32 * H, w, H).inset(2., 2.);
                    if !q.overlaps(&cells) {
                        continue;
                    }
                    let name = if ar {
                        format!(
                            "القيمة، الصف {}، السلسلة {}",
                            digits(i + 1, ar),
                            digits(j + 1, ar)
                        )
                    } else {
                        format!("Value, row {}, series {}", i + 1, j + 1)
                    };
                    let id = ui.id(("cell", i, j + 1));
                    ui.field(id, q, &name, "", &mut v[i], true);
                }
            }
        })
    });
}
/// Checks a typed address. A plain domain gets https.
pub fn clean_url(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.len() > 2000 || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let low = s.to_ascii_lowercase();
    let known = ["http://", "https://", "mailto:", "tel:"];
    if known
        .iter()
        .any(|k| low.len() > k.len() && low.starts_with(k))
    {
        return Some(s.into());
    }
    let host = low.split(['/', '?', '#']).next().unwrap_or("");
    let domain = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains([':', '\\', '@']);
    domain.then(|| format!("https://{s}"))
}

// ---- find ----
/// Letters for comparison and the byte where each one starts. Case, Arabic vowel marks, tatweel
/// and the spelling of alef are ignored.
fn fold(s: &str) -> (Vec<char>, Vec<usize>) {
    let (mut c, mut at) = (vec![], vec![]);
    for (i, x) in s.char_indices() {
        if matches!(
            x,
            '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{640}' | '\u{200e}' | '\u{200f}'
        ) {
            continue;
        }
        let x = match x {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            BREAK | '\u{a0}' => ' ',
            x => x,
        };
        for y in x.to_lowercase() {
            c.push(y);
            at.push(i)
        }
    }
    at.push(s.len());
    (c, at)
}
pub fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let (q, _) = fold(query);
    let (t, at) = fold(text);
    let mut out = vec![];
    let mut i = 0;
    while !q.is_empty() && i + q.len() <= t.len() {
        if t[i..i + q.len()] == q[..] {
            out.push(at[i]..at[i + q.len()]);
            i += q.len()
        } else {
            i += 1
        }
    }
    out
}
impl Minbar {
    fn refresh_hits(&mut self) {
        let Some(f) = &mut self.find else { return };
        let k = (self.rev, f.query.text.clone());
        if f.key == k {
            return;
        }
        f.key = k;
        f.hits.clear();
        for (slide, s) in self.deck.slides.iter().enumerate() {
            for o in &s.objs {
                o.each_body(&mut |o, cell, b| {
                    for (para, p) in b.flow.paras.iter().enumerate() {
                        if f.hits.len() > 20_000 {
                            return;
                        }
                        for range in matches(&p.text, &f.query.text) {
                            f.hits.push(Hit {
                                slide,
                                obj: o.id,
                                cell,
                                para,
                                range,
                            })
                        }
                    }
                })
            }
        }
        f.at = f.at.min(f.hits.len().saturating_sub(1))
    }
    fn show_hit(&mut self) {
        let Some(h) = self.find.as_ref().and_then(|f| f.hits.get(f.at).cloned()) else {
            return;
        };
        if h.slide != self.cur {
            self.go(h.slide)
        }
        self.start_typing(h.obj, h.cell, None);
        if let Some(t) = self.typing.as_mut().filter(|t| t.id == h.obj) {
            t.a = pos(h.para, h.range.start);
            t.b = pos(h.para, h.range.end)
        }
        // Typing stays in the find box.
        self.focus_stage = false
    }
    fn step_hit(&mut self, back: bool) {
        self.refresh_hits();
        let here = self.hit_index();
        let cur = self.cur;
        let Some(f) = &mut self.find else { return };
        let n = f.hits.len();
        if n == 0 {
            return;
        }
        f.at = match here {
            Some(i) if back => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
            // Continue from the slide on screen.
            None if back => f.hits.iter().rposition(|h| h.slide <= cur).unwrap_or(n - 1),
            None => f.hits.iter().position(|h| h.slide >= cur).unwrap_or(0),
        };
        self.show_hit()
    }
    /// The match that is selected now.
    fn hit_index(&self) -> Option<usize> {
        let (f, t) = (self.find.as_ref()?, self.typing.as_ref()?);
        f.hits.iter().position(|h| {
            h.slide == self.cur
                && h.obj == t.id
                && h.cell == t.cell
                && t.a == pos(h.para, h.range.start)
                && t.b == pos(h.para, h.range.end)
        })
    }
    fn replace_hit(&mut self) {
        self.refresh_hits();
        if self.hit_index().is_none() {
            return self.step_hit(false);
        }
        let with = self
            .find
            .as_ref()
            .map_or(String::new(), |f| f.with.text.clone());
        self.edit_text(0, |b, t| {
            let (a, e) = (t.a, t.b);
            let s = b.flow.paras[a.para].style_at(a.byte + 1).clone();
            let at = b.flow.delete(a, e);
            t.b = b.flow.insert(at, &with, &s);
            t.a = t.b
        });
        self.refresh_hits();
        let (cur, t) = (self.cur, self.typing.as_ref().map(|t| (t.id, t.b)));
        if let (Some(f), Some((id, b))) = (&mut self.find, t) {
            // The next match after the replacement, not the one that may be inside it.
            let next = f.hits.iter().position(|h| {
                h.slide > cur || h.slide == cur && (h.obj != id || pos(h.para, h.range.start) >= b)
            });
            f.at = next.unwrap_or(0)
        }
        self.show_hit()
    }
    pub fn replace_all(&mut self) -> usize {
        self.refresh_hits();
        self.leave_text();
        let Some(f) = &self.find else { return 0 };
        let (query, with) = (f.query.text.clone(), f.with.text.clone());
        let mut slides: Vec<usize> = f.hits.iter().map(|h| h.slide).collect();
        slides.dedup();
        let mut n = 0;
        self.change(0, |m| {
            let rtl = m.deck.rtl;
            for i in slides {
                let pal = m.deck.pal(&m.deck.slides[i]).clone();
                let s = Arc::make_mut(&mut m.deck.slides[i]);
                for o in &mut s.objs {
                    let mut has = false;
                    o.each_body(&mut |_, _, b| {
                        has |= b
                            .flow
                            .paras
                            .iter()
                            .any(|p| !matches(&p.text, &query).is_empty())
                    });
                    if !has {
                        continue;
                    }
                    let o = Arc::make_mut(o);
                    o.each_body_mut(&mut |b| {
                        for p in &mut b.flow.paras {
                            for r in matches(&p.text, &query).into_iter().rev() {
                                let s = p.style_at(r.start + 1).clone();
                                p.delete(r.clone());
                                p.insert(r.start, &with, &s);
                                n += 1
                            }
                        }
                    });
                    render::settle(o, &pal, rtl)
                }
                s.reconnect()
            }
        });
        n
    }
    /// Find bar above the slide. Returns the space that is left.
    pub fn find_ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) -> Rect {
        if self.find.is_none() {
            return area;
        }
        self.refresh_hits();
        let here = self.hit_index();
        let Some(mut f) = self.find.take() else {
            return area;
        };
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let (bar, rest) = area.top(if f.replace { 84. } else { 44. });
        ui.p.fill(bar, ui.t.paper);
        ui.p.fill(rect(bar.x, bar.bottom() - 1., bar.w, 1.), ui.t.line);
        let row = |i: f32| rect(bar.x + 8., bar.y + 6. + i * 40., bar.w - 16., 32.);
        #[derive(PartialEq)]
        enum Act {
            None,
            Next,
            Back,
            Close,
            One,
            All,
        }
        let mut act = Act::None;
        if std::mem::take(&mut f.focus) {
            let id = ui.id("find-query");
            ui.focus(id);
            f.query.select_all()
        }
        let (q, with) = (ui.box_focused("find-query"), ui.box_focused("find-with"));
        if q || with {
            match ui.ev {
                Event::Key(key::ENTER) => {
                    act = match (with, ui.mods().shift) {
                        (true, _) => Act::One,
                        (_, true) => Act::Back,
                        _ => Act::Next,
                    };
                    ui.ev = Event::None
                }
                Event::Key(key::ESC) => {
                    act = Act::Close;
                    ui.ev = Event::None
                }
                _ => {}
            }
        }
        let (x, r) = row(0.).end(32., ar);
        if ui
            .icon_button("find-close", x, "close", l("Close", "إغلاق"), false, true)
            .clicked
        {
            act = Act::Close
        }
        let some = !f.hits.is_empty();
        let (b, r) = r.end(32., ar);
        let tip = l("Next match", "التطابق التالي");
        if ui
            .icon_button("find-next", b, "chevD", tip, false, some)
            .clicked
        {
            act = Act::Next
        }
        let (b, r) = r.end(32., ar);
        let tip = l("Previous match", "التطابق السابق");
        if ui
            .icon_button("find-prev", b, "chevU", tip, false, some)
            .clicked
        {
            act = Act::Back
        }
        let (b, r) = r.end(32., ar);
        let tip = l("Replace", "استبدال");
        if ui
            .icon_button("find-more", b, "replace", tip, f.replace, true)
            .clicked
        {
            f.replace = !f.replace;
            ui.again()
        }
        let (n, r) = r.end(96f32.min(r.w * 0.35), ar);
        let s = if f.query.text.is_empty() {
            String::new()
        } else if !some {
            l("No matches", "لا نتائج").into()
        } else {
            let i = here.unwrap_or(f.at) + 1;
            digits(
                if ar {
                    format!("{i} من {}", f.hits.len())
                } else {
                    format!("{i} of {}", f.hits.len())
                },
                ar,
            )
        };
        ui.label(n, &s, 12.5, 400, ui.t.ink2, Align::Center);
        let k = l("Find in the slides", "البحث في الشرائح");
        let w = r.w.min(420.);
        ui.text_box("find-query", r.start(w, ar).0, k, k, &mut f.query);
        if f.replace {
            let r = row(1.);
            let k = l("Replace all", "استبدال الكل");
            let (b, r) = r.end(ui.button_width(k, ""), ar);
            if ui.button(b, k, "", false, some) {
                act = Act::All
            }
            let r = r.end(8., ar).1;
            let k = l("Replace", "استبدال");
            // Ids come from labels, and the toggle above has the same name.
            let (b, r) = r.end(ui.button_width(k, ""), ar);
            if ui.scope("one", |ui| ui.button(b, k, "", false, some)) {
                act = Act::One
            }
            let r = r.end(8., ar).1;
            let k = l("Replace with", "استبدال بـ");
            let w = r.w.min(420.);
            ui.text_box("find-with", r.start(w, ar).0, k, k, &mut f.with);
        }
        self.find = Some(f);
        match act {
            Act::None => {}
            Act::Next => self.step_hit(false),
            Act::Back => self.step_hit(true),
            Act::One => self.replace_hit(),
            Act::All => {
                let n = self.replace_all();
                cx.toast(if ar {
                    format!("استُبدل {} من المواضع", digits(n, true))
                } else {
                    format!("Replaced {n}")
                })
            }
            Act::Close => {
                self.find = None;
                self.focus_stage = true
            }
        }
        if act != Act::None {
            ui.again()
        }
        rest
    }
}
