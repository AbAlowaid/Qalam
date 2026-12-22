//! Dialogs. Each keeps its own fields and changes the document once, when it is confirmed.
use crate::{commands::KEYS, editor::*, model::*};
use warraq_ui::{edit::TextEdit, text::Align, theme::*, ui::*};
pub enum Dialog {
    Link {
        url: TextEdit,
        text: TextEdit,
        had: bool,
        sel: bool,
    },
    Page(Box<PageForm>),
    Para(Box<ParaForm>),
    Picture(Box<PicForm>),
    Table {
        rows: usize,
        cols: usize,
    },
    TableProps(Box<TableForm>),
    Stats([(usize, usize); 6]),
    Chars,
    Keys,
}
pub struct PageForm {
    paper: usize,
    w: TextEdit,
    h: TextEdit,
    wide: bool,
    margin: [TextEdit; 4],
    head: TextEdit,
    foot: TextEdit,
    cols: usize,
    first: bool,
    even: bool,
    rtl: bool,
    all: bool,
    many: bool,
}
pub struct ParaForm {
    align: usize,
    dir: usize,
    start: TextEdit,
    end: TextEdit,
    first: TextEdit,
    before: TextEdit,
    after: TextEdit,
    line: usize,
    value: TextEdit,
    keep_next: bool,
    keep_lines: bool,
    widow: bool,
    brk: bool,
    contextual: bool,
}
pub struct PicForm {
    w: TextEdit,
    h: TextEdit,
    ratio: f32,
    lock: bool,
    alt: TextEdit,
    wrap: usize,
    rot: TextEdit,
}
pub struct TableForm {
    width: TextEdit,
    align: usize,
    border: usize,
    color: Color,
    apply_border: bool,
    header: bool,
    rtl: bool,
    pad: TextEdit,
    height: TextEdit,
}
/// Accepts Arabic digits and either decimal separator.
fn parse(e: &TextEdit) -> Option<f32> {
    let s: String = e
        .text
        .trim()
        .chars()
        .map(|c| match c {
            '٠'..='٩' => (b'0' + (c as u32 - 0x660) as u8) as char,
            ',' | '٫' => '.',
            '−' => '-',
            c => c,
        })
        .collect();
    s.parse()
        .ok()
        .filter(|v: &f32| v.is_finite() && v.abs() < 2000.)
}
fn show(v: f32, unit: f32) -> TextEdit {
    let v = (v / unit * 100.).round() / 100.;
    TextEdit::new(format!("{v}"))
}
const LABEL: f32 = 13.;
struct Form<'a, 'b> {
    ui: &'a mut Ui<'b>,
    r: Rect,
    bad: bool,
    id: u32,
}
impl Form<'_, '_> {
    fn row(&mut self, h: f32) -> Rect {
        let (a, b) = self.r.top(h);
        self.r = b.top(8.).1;
        self.id += 1;
        a
    }
    fn half(&self, r: Rect, k: usize) -> Rect {
        let w = (r.w - 16.) / 2.;
        if k == 0 {
            r.start(w, self.ui.ar).0
        } else {
            r.end(w, self.ui.ar).0
        }
    }
    fn field(
        &mut self,
        r: Rect,
        k: usize,
        label: &str,
        unit: &str,
        e: &mut TextEdit,
        range: (f32, f32),
    ) {
        let ar = self.ui.ar;
        let (f, l) = r.end(92., ar);
        let c = self.ui.t.ink;
        self.ui.label(l, label, LABEL, 400, c, Align::Start);
        self.ui
            .text_box((self.id, k), f.start(62., ar).0, label, "", e);
        let ok = parse(e).is_some_and(|v| (range.0..=range.1).contains(&v));
        let c = if ok { self.ui.t.ink3 } else { self.ui.t.bad };
        self.ui
            .label(f.end(26., ar).0, unit, 11.5, 400, c, Align::Start);
        self.bad |= !ok
    }
    fn pair(
        &mut self,
        unit: &str,
        a: (&str, &mut TextEdit, (f32, f32)),
        b: (&str, &mut TextEdit, (f32, f32)),
    ) {
        let r = self.row(30.);
        let (x, y) = (self.half(r, 0), self.half(r, 1));
        self.field(x, 0, a.0, unit, a.1, a.2);
        self.field(y, 1, b.0, unit, b.1, b.2)
    }
    fn select(&mut self, label: &str, options: &[&str], v: &mut usize) {
        let r = self.row(30.);
        let ar = self.ui.ar;
        let (f, l) = r.end(r.w * 0.62, ar);
        let c = self.ui.t.ink;
        self.ui.label(l, label, LABEL, 400, c, Align::Start);
        if let Some(i) = self.ui.select(self.id, f, label, options, *v) {
            *v = i
        }
    }
    fn segments(&mut self, label: &str, options: &[&str], v: &mut usize) {
        let r = self.row(30.);
        let ar = self.ui.ar;
        let (f, l) = r.end(r.w * 0.62, ar);
        let c = self.ui.t.ink;
        self.ui.label(l, label, LABEL, 400, c, Align::Start);
        self.ui.segments(self.id, f, options, v);
    }
    fn check(&mut self, label: &str, v: &mut bool) {
        let r = self.row(24.);
        self.ui.checkbox(r, label, v);
    }
    fn title(&mut self, s: &str) {
        let r = self.row(20.);
        let c = self.ui.t.ink2;
        self.ui.label(r, s, 12., 600, c, Align::Start)
    }
}
fn foot(ui: &mut Ui, r: Rect, ok: &str, on: bool) -> (bool, bool) {
    let q = r.bottom_strip(34.).0;
    let enter = matches!(ui.ev, Event::Key(key::ENTER)) && on && !ui.mods().shift;
    let w = ui.button_width(ok, "").max(84.);
    let (a, rest) = q.end(w, ui.ar);
    let yes = ui.button(a, ok, "", true, on);
    let no = ui.tr("Cancel", "إلغاء").to_owned();
    let w = ui.button_width(&no, "").max(84.);
    let b = rest.end(8., ui.ar).1.end(w, ui.ar).0;
    let no = ui.button(b, &no, "", false, true);
    (yes || (enter && !no), no)
}
const CHARS: [(&str, &str, &[&str]); 4] = [
    (
        "Arabic",
        "عربية",
        &[
            "ﷺ", "ﷻ", "﷽", "ﷲ", "؟", "؛", "،", "«", "»", "﴿", "﴾", "ـ", "٪", "٫", "٬", "ً", "ٌ", "ٍ",
            "َ", "ُ", "ِ", "ّ", "ْ", "ٰ", "ٱ", "پ", "چ", "ڤ", "گ", "﷼",
        ],
    ),
    (
        "Punctuation",
        "ترقيم",
        &[
            "–", "—", "…", "•", "·", "†", "‡", "§", "¶", "“", "”", "‘", "’", "‹", "›", "©", "®",
            "™", "°", "№",
        ],
    ),
    (
        "Math",
        "رياضيات",
        &[
            "±", "×", "÷", "≠", "≈", "≤", "≥", "∞", "√", "∑", "∏", "∫", "∂", "π", "µ", "Ω", "Δ",
            "α", "β", "γ", "¼", "½", "¾", "²", "³",
        ],
    ),
    (
        "Symbols",
        "رموز",
        &[
            "←", "→", "↑", "↓", "↔", "⇐", "⇒", "✓", "✗", "★", "☆", "☐", "☑", "●", "○", "■", "□",
            "▲", "▼", "◆", "€", "£", "¥", "¢", "♥",
        ],
    ),
];
impl Midad {
    pub fn page_form(&self) -> Dialog {
        let (_, s) = self.section_here();
        let (a, b) = (s.w.min(s.h), s.w.max(s.h));
        let paper = PAPERS
            .iter()
            .position(|p| (p.1 * PT - a).abs() < 3. && (p.2 * PT - b).abs() < 3.)
            .unwrap_or(PAPERS.len());
        Dialog::Page(Box::new(PageForm {
            paper,
            w: show(s.w, CM),
            h: show(s.h, CM),
            wide: s.w > s.h,
            margin: s.margin.map(|m| show(m, CM)),
            head: show(s.header_at, CM),
            foot: show(s.footer_at, CM),
            cols: s.cols.clamp(1, 3) as usize - 1,
            first: s.first,
            even: self.doc.even_odd,
            rtl: self.doc.rtl,
            all: true,
            many: self.doc.sections().len() > 1,
        }))
    }
    pub fn para_form(&self) -> Dialog {
        let l = self.look();
        let r = &l.res;
        let (line, value) = match r.line {
            Spacing::Times(k) => match k {
                k if (k - 1.).abs() < 0.01 => (0, k),
                k if (k - 1.15).abs() < 0.01 => (1, k),
                k if (k - 1.5).abs() < 0.01 => (2, k),
                k if (k - 2.).abs() < 0.01 => (3, k),
                k => (4, k),
            },
            Spacing::Exact(h) => (5, h / PT),
            Spacing::AtLeast(h) => (6, h / PT),
        };
        let p = self.para_at(&self.sel().0.path);
        Dialog::Para(Box::new(ParaForm {
            align: match r.align {
                Align::Center => 1,
                Align::End | Align::Right => 2,
                Align::Justify => 3,
                _ => 0,
            },
            dir: match p.and_then(|p| p.fmt.rtl) {
                None => 0,
                Some(true) => 1,
                Some(false) => 2,
            },
            start: show(r.start, CM),
            end: show(r.end, CM),
            first: show(r.first, CM),
            before: show(r.before, PT),
            after: show(r.after, PT),
            line,
            value: show(value, 1.),
            keep_next: r.keep_next,
            keep_lines: r.keep_lines,
            widow: r.widow,
            brk: r.break_before,
            contextual: r.contextual,
        }))
    }
    pub fn picture_form(&self) -> Option<Dialog> {
        let p = self.doc.picture(self.picture()?.1)?;
        Some(Dialog::Picture(Box::new(PicForm {
            w: show(p.w, CM),
            h: show(p.h, CM),
            ratio: p.w / p.h.max(0.1),
            lock: true,
            alt: TextEdit::multi(p.alt.as_str()),
            wrap: match p.wrap {
                ImgWrap::Inline => 0,
                ImgWrap::Square => 1,
                ImgWrap::TopBottom => 2,
                ImgWrap::Behind => 3,
                ImgWrap::Front => 4,
            },
            rot: show(p.rot, 1.),
        })))
    }
    pub fn table_form(&self) -> Option<Dialog> {
        let (path, rows, _) = self.cells()?;
        let t = table(self.blocks(), &path)?;
        let e = t.rows.first()?.cells.first()?.borders[0];
        Some(Dialog::TableProps(Box::new(TableForm {
            width: show(t.cols.iter().sum(), CM),
            align: match t.align {
                Align::Center => 1,
                Align::End | Align::Right => 2,
                _ => 0,
            },
            border: match e.w / PT {
                _ if e.kind == LineKind::None => 0,
                w if w < 0.75 => 1,
                w if w < 1.25 => 2,
                w if w < 1.9 => 3,
                _ => 4,
            },
            color: e.color,
            apply_border: false,
            header: t.rows[0].header,
            rtl: t.rtl,
            pad: show(t.pad[3], CM),
            height: show(t.rows.get(rows.0)?.height, CM),
        })))
    }
    pub fn stats(&self) -> Dialog {
        let count = |ps: Vec<(String, bool)>| {
            let (mut w, mut c, mut n, mut p, mut lines) = (0, 0, 0, 0, 0);
            for (t, _) in &ps {
                w += warraq_ui::edit::word_count(t);
                c += t.chars().filter(|c| !c.is_control()).count();
                n += t.chars().filter(|c| !c.is_whitespace()).count();
                p += !t.trim().is_empty() as usize;
                lines += 1
            }
            [w, c, n, p, lines]
        };
        let clean = |t: &str| (t.replace(OBJ, ""), true);
        let mut all = vec![];
        each_para(&self.doc.body, &mut vec![], &mut |_, p| {
            all.push(clean(&p.text))
        });
        let sel = if self.has_sel() {
            self.paras()
                .into_iter()
                .filter_map(|(p, r)| Some(clean(self.para_at(&p)?.text.get(r)?)))
                .collect()
        } else {
            vec![]
        };
        let (a, s) = (count(all), count(sel));
        let k = |i: usize| (a[i], s[i]);
        Dialog::Stats([(self.pages.list.len(), 0), k(0), k(1), k(2), k(3), (0, 0)])
    }
    pub fn dialogs(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        if self.dialog_ui(&mut d, ui) {
            self.focus = true;
            ui.again()
        } else if self.dialog.is_none() {
            self.dialog = Some(d)
        }
    }
    fn dialog_ui(&mut self, d: &mut Dialog, ui: &mut Ui) -> bool {
        let ar = ui.ar;
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let (cm, point) = (l("cm", "سم"), l("pt", "نقطة"));
        let apply = l("Apply", "تطبيق");
        match d {
            Dialog::Link {
                url,
                text,
                had,
                sel,
            } => {
                let h = if *sel { 200. } else { 262. };
                let (x, (go, no, gone, ok)) =
                    ui.modal("link", 440., h, l("Link", "رابط"), |ui, r| {
                        let mut rest = r;
                        let mut put =
                            |ui: &mut Ui, id: &str, s: &str, hint: &str, e: &mut TextEdit| {
                                let (a, b) = rest.top(20.);
                                ui.label(a, s, 12.5, 400, ui.t.ink2, Align::Start);
                                let (q, b) = b.top(34.);
                                ui.text_box(id, q, s, hint, e);
                                rest = b.top(8.).1
                            };
                        if !*sel {
                            put(ui, "link-text", l("Text", "النص"), "", text)
                        }
                        put(ui, "link-url", l("Address", "العنوان"), "https://", url);
                        let u = address(&url.text);
                        if !url.text.trim().is_empty() && u.is_none() {
                            let s = l(
                                "Use an address that starts with http, https, mailto or tel.",
                                "استخدم عنواناً يبدأ بـ http أو https أو mailto أو tel.",
                            );
                            ui.label(rest.top(18.).0, s, 12., 400, ui.t.bad, Align::Start)
                        }
                        let mut gone = false;
                        if *had {
                            let s = l("Remove link", "إزالة الرابط");
                            let w = ui.button_width(s, "");
                            gone = ui.link(r.bottom_strip(34.).0.start(w, ar).0, s)
                        }
                        let (yes, no) = foot(ui, r, apply, u.is_some());
                        (yes, no, gone, u)
                    });
                if gone {
                    self.set_link(None, None)
                } else if let (true, Some(u)) = (go, ok) {
                    let t = text.text.trim();
                    let t = if t.is_empty() { u.as_str() } else { t };
                    self.set_link(Some(&u), (!*sel).then_some(t))
                }
                x || go || no || gone
            }
            Dialog::Page(f) => {
                let h = if f.many { 540. } else { 508. };
                let (x, (go, no)) = ui.modal(
                    "page",
                    500.,
                    h,
                    l("Page setup", "إعداد الصفحة"),
                    |ui, r| {
                        let mut u = Form {
                            ui,
                            r,
                            bad: false,
                            id: 0,
                        };
                        let mut names: Vec<&str> = PAPERS.iter().map(|p| p.0).collect();
                        names.push(l("Custom", "مخصص"));
                        let old = (f.paper, f.wide);
                        u.select(l("Paper", "الورق"), &names, &mut f.paper);
                        let mut w = f.wide as usize;
                        u.segments(
                            l("Orientation", "الاتجاه"),
                            &[l("Portrait", "عمودي"), l("Landscape", "أفقي")],
                            &mut w,
                        );
                        f.wide = w == 1;
                        if old != (f.paper, f.wide) {
                            let (a, b) = match PAPERS.get(f.paper) {
                                Some(p) => (p.1 * PT, p.2 * PT),
                                None => {
                                    let v = |e: &TextEdit| parse(e).unwrap_or(20.) * CM;
                                    let (a, b) = (v(&f.w), v(&f.h));
                                    (a.min(b), a.max(b))
                                }
                            };
                            let (a, b) = if f.wide { (b, a) } else { (a, b) };
                            f.w = show(a, CM);
                            f.h = show(b, CM)
                        }
                        let was = (f.w.text.clone(), f.h.text.clone());
                        let range = (3., 60.);
                        u.pair(
                            cm,
                            (l("Width", "العرض"), &mut f.w, range),
                            (l("Height", "الارتفاع"), &mut f.h, range),
                        );
                        if was != (f.w.text.clone(), f.h.text.clone()) {
                            f.paper = PAPERS.len()
                        }
                        u.title(l("Margins", "الهوامش"));
                        let m = (0., 15.);
                        let [t, r1, b, l1] = &mut f.margin;
                        u.pair(cm, (l("Top", "أعلى"), t, m), (l("Bottom", "أسفل"), b, m));
                        if ar {
                            u.pair(cm, ("يمين", r1, m), ("يسار", l1, m))
                        } else {
                            u.pair(cm, ("Left", l1, m), ("Right", r1, m))
                        }
                        u.pair(
                            cm,
                            (l("Header", "الترويسة"), &mut f.head, m),
                            (l("Footer", "التذييل"), &mut f.foot, m),
                        );
                        let one = digits(1, ar);
                        let two = digits(2, ar);
                        let three = digits(3, ar);
                        u.segments(l("Columns", "الأعمدة"), &[&one, &two, &three], &mut f.cols);
                        u.check(l("Different first page", "صفحة أولى مختلفة"), &mut f.first);
                        u.check(
                            l("Different odd and even pages", "صفحات فردية وزوجية مختلفة"),
                            &mut f.even,
                        );
                        u.check(
                            l("Right-to-left document", "المستند من اليمين لليسار"),
                            &mut f.rtl,
                        );
                        if f.many {
                            u.check(
                                l("Apply to all sections", "تطبيق على كل المقاطع"),
                                &mut f.all,
                            )
                        }
                        let v = |e: &TextEdit| parse(e).unwrap_or(0.);
                        let fits = v(&f.w) - v(&f.margin[1]) - v(&f.margin[3]) >= 2.
                            && v(&f.h) - v(&f.margin[0]) - v(&f.margin[2]) >= 2.;
                        if !fits && !u.bad {
                            let s = l(
                                "The margins leave no room for text.",
                                "لا تترك الهوامش مساحة للنص.",
                            );
                            let q = r.bottom_strip(34.).0.start(r.w - 190., ar).0;
                            let c = u.ui.t.bad;
                            u.ui.label(q, s, 12., 400, c, Align::Start)
                        }
                        let ok = !u.bad && fits;
                        foot(u.ui, r, apply, ok)
                    },
                );
                if go {
                    let v = |e: &TextEdit| parse(e).unwrap_or(0.) * CM;
                    let i = if f.all {
                        None
                    } else {
                        Some(self.section_here().0)
                    };
                    let f = &**f;
                    self.edit(0, |e| {
                        e.section_mut(i, |s| {
                            // Untouched values keep the exact size from the file.
                            let set = |to: &mut f32, e: &TextEdit| {
                                if (v(e) - *to).abs() > 0.2 {
                                    *to = v(e)
                                }
                            };
                            set(&mut s.w, &f.w);
                            set(&mut s.h, &f.h);
                            for k in 0..4 {
                                set(&mut s.margin[k], &f.margin[k])
                            }
                            set(&mut s.header_at, &f.head);
                            set(&mut s.footer_at, &f.foot);
                            if f.cols > 0 || s.cols <= 3 {
                                s.cols = f.cols as u32 + 1
                            }
                            s.first = f.first;
                            s.rtl = f.rtl
                        });
                        e.doc.even_odd = f.even;
                        e.doc.rtl = f.rtl
                    });
                    self.eng.clear()
                }
                x || go || no
            }
            Dialog::Para(f) => {
                let (x, (go, no)) = ui.modal(
                    "para",
                    500.,
                    520.,
                    l("Paragraph", "الفقرة"),
                    |ui, r| {
                        let mut u = Form {
                            ui,
                            r,
                            bad: false,
                            id: 0,
                        };
                        u.segments(
                            l("Alignment", "المحاذاة"),
                            &[
                                l("Start", "البداية"),
                                l("Center", "وسط"),
                                l("End", "النهاية"),
                                l("Justify", "ضبط"),
                            ],
                            &mut f.align,
                        );
                        u.segments(
                            l("Direction", "الاتجاه"),
                            &[
                                l("Automatic", "تلقائي"),
                                l("Right to left", "من اليمين"),
                                l("Left to right", "من اليسار"),
                            ],
                            &mut f.dir,
                        );
                        u.title(l("Indents", "المسافات البادئة"));
                        let m = (-10., 30.);
                        u.pair(
                            cm,
                            (l("Start", "البداية"), &mut f.start, m),
                            (l("End", "النهاية"), &mut f.end, m),
                        );
                        let q = u.row(30.);
                        let q = u.half(q, 0);
                        u.field(q, 0, l("First line", "السطر الأول"), cm, &mut f.first, m);
                        u.title(l("Spacing", "التباعد"));
                        let s = (0., 400.);
                        u.pair(
                            point,
                            (l("Before", "قبل"), &mut f.before, s),
                            (l("After", "بعد"), &mut f.after, s),
                        );
                        u.select(
                            l("Line spacing", "تباعد الأسطر"),
                            &[
                                l("Single", "مفرد"),
                                l("1.15", "١٫١٥"),
                                l("1.5", "١٫٥"),
                                l("Double", "مزدوج"),
                                l("Multiple", "مضاعف"),
                                l("Exactly", "تام"),
                                l("At least", "على الأقل"),
                            ],
                            &mut f.line,
                        );
                        if f.line > 3 {
                            let q = u.row(30.);
                            let q = u.half(q, 0);
                            let unit = if f.line == 4 { "×" } else { point };
                            u.field(q, 0, l("Value", "القيمة"), unit, &mut f.value, (0.2, 400.))
                        }
                        let q = u.row(24.);
                        let (a, b) = (u.half(q, 0), u.half(q, 1));
                        u.ui.checkbox(a, l("Keep with next", "الإبقاء مع التالي"), &mut f.keep_next);
                        u.ui.checkbox(
                            b,
                            l("Keep lines together", "إبقاء الأسطر معاً"),
                            &mut f.keep_lines,
                        );
                        let q = u.row(24.);
                        let (a, b) = (u.half(q, 0), u.half(q, 1));
                        u.ui.checkbox(
                            a,
                            l("Avoid single lines", "منع الأسطر المنفردة"),
                            &mut f.widow,
                        );
                        u.ui.checkbox(b, l("Page break before", "فاصل صفحة قبلها"), &mut f.brk);
                        u.check(
                            l(
                                "No space between paragraphs of the same style",
                                "بلا مسافة بين الفقرات ذات النمط نفسه",
                            ),
                            &mut f.contextual,
                        );
                        let ok = !u.bad;
                        foot(u.ui, r, apply, ok)
                    },
                );
                if go {
                    let v = |e: &TextEdit, unit: f32| parse(e).unwrap_or(0.) * unit;
                    let old = self.look().res;
                    let f = &**f;
                    let style = self.doc.styles.clone();
                    self.fmt(|x| {
                        // Only what differs from the paragraph as it was becomes direct formatting.
                        let near = |a: f32, b: f32| (a - b).abs() < 0.2;
                        macro_rules! len {
                            ($k:ident, $u:expr) => {{
                                let n = v(&f.$k, $u);
                                if !near(n, old.$k) {
                                    x.$k = Some(n)
                                }
                            }};
                        }
                        len!(start, CM);
                        len!(end, CM);
                        len!(first, CM);
                        len!(before, PT);
                        len!(after, PT);
                        let a = [Align::Start, Align::Center, Align::End, Align::Justify][f.align];
                        if a != old.align {
                            x.align = Some(a)
                        }
                        x.rtl = [None, Some(true), Some(false)][f.dir];
                        let n = parse(&f.value).unwrap_or(1.);
                        let line = match f.line {
                            0 => Spacing::Times(1.),
                            1 => Spacing::Times(1.15),
                            2 => Spacing::Times(1.5),
                            3 => Spacing::Times(2.),
                            4 => Spacing::Times(n),
                            5 => Spacing::Exact(n * PT),
                            _ => Spacing::AtLeast(n * PT),
                        };
                        if line != old.line {
                            x.line = Some(line)
                        }
                        let base = style.get(x.style_id());
                        macro_rules! flag {
                            ($k:ident, $f:ident, $d:expr) => {
                                x.$k = Some(f.$f).filter(|v| *v != base.p.$k.unwrap_or($d))
                            };
                        }
                        flag!(keep_next, keep_next, false);
                        flag!(keep_lines, keep_lines, false);
                        flag!(widow, widow, true);
                        flag!(break_before, brk, false);
                        flag!(contextual, contextual, false)
                    })
                }
                x || go || no
            }
            Dialog::Picture(f) => {
                let (x, (go, no)) = ui.modal(
                    "picture",
                    460.,
                    390.,
                    l("Picture", "الصورة"),
                    |ui, r| {
                        let mut u = Form {
                            ui,
                            r,
                            bad: false,
                            id: 0,
                        };
                        let (w, h) = (f.w.text.clone(), f.h.text.clone());
                        let m = (0.1, 100.);
                        u.pair(
                            cm,
                            (l("Width", "العرض"), &mut f.w, m),
                            (l("Height", "الارتفاع"), &mut f.h, m),
                        );
                        if f.lock {
                            if f.w.text != w {
                                if let Some(v) = parse(&f.w) {
                                    f.h = show(v / f.ratio, 1.)
                                }
                            } else if f.h.text != h {
                                if let Some(v) = parse(&f.h) {
                                    f.w = show(v * f.ratio, 1.)
                                }
                            }
                        }
                        u.check(l("Keep proportions", "الحفاظ على التناسب"), &mut f.lock);
                        u.select(
                            l("Text wrapping", "التفاف النص"),
                            &[
                                l("In line with text", "ضمن سطر النص"),
                                l("Text around", "النص حولها"),
                                l("Text above and below", "النص أعلى وأسفل"),
                                l("Behind text", "خلف النص"),
                                l("In front of text", "أمام النص"),
                            ],
                            &mut f.wrap,
                        );
                        let q = u.row(30.);
                        let q = u.half(q, 0);
                        u.field(
                            q,
                            0,
                            l("Rotation", "التدوير"),
                            "°",
                            &mut f.rot,
                            (-360., 360.),
                        );
                        let q = u.row(18.);
                        let c = u.ui.t.ink2;
                        u.ui.label(
                            q,
                            l("Alternative text", "نص بديل"),
                            12.5,
                            400,
                            c,
                            Align::Start,
                        );
                        let hint = l(
                            "Describe the picture for people who cannot see it",
                            "صف الصورة لمن لا يستطيع رؤيتها",
                        );
                        let q = u.row(66.);
                        u.ui.text_box("alt", q, l("Alternative text", "نص بديل"), hint, &mut f.alt);
                        let ok = !u.bad;
                        // Enter adds a line in the description.
                        if u.ui.box_focused("alt") && matches!(u.ui.ev, Event::Key(key::ENTER)) {
                            u.ui.ev = Event::None
                        }
                        foot(u.ui, r, apply, ok)
                    },
                );
                if go {
                    let f = &**f;
                    self.set_picture(|p| {
                        let (w, h) = (
                            parse(&f.w).unwrap_or(1.) * CM,
                            parse(&f.h).unwrap_or(1.) * CM,
                        );
                        if (w - p.w).abs() > 0.3 {
                            p.w = w
                        }
                        if (h - p.h).abs() > 0.3 {
                            p.h = h
                        }
                        p.rot = parse(&f.rot).unwrap_or(0.);
                        p.alt = f.alt.text.trim().chars().take(2000).collect();
                        let wrap = [
                            ImgWrap::Inline,
                            ImgWrap::Square,
                            ImgWrap::TopBottom,
                            ImgWrap::Behind,
                            ImgWrap::Front,
                        ][f.wrap];
                        if wrap != p.wrap {
                            set_wrap(p, wrap)
                        }
                    })
                }
                x || go || no
            }
            Dialog::Table { rows, cols } => {
                let (x, pick) = ui.modal(
                    "table",
                    300.,
                    312.,
                    l("Insert table", "إدراج جدول"),
                    |ui, r| {
                        let cell = 24.;
                        let n = 10;
                        let gx = r.x + (r.w - cell * n as f32) / 2.;
                        let grid = rect(gx, r.y, cell * n as f32, cell * 8.);
                        let mut done = false;
                        if ui.over(grid) {
                            let p = ui.pos();
                            let c = ((p.x - grid.x) / cell) as usize;
                            *cols = (if ar { n - 1 - c.min(n - 1) } else { c } + 1).clamp(1, n);
                            *rows = (((p.y - grid.y) / cell) as usize + 1).clamp(1, 8)
                        }
                        let m = Mods::default();
                        for (k, dr, dc) in [
                            (key::DOWN, 1, 0),
                            (key::UP, -1, 0),
                            (key::RIGHT, 0, if ar { -1 } else { 1 }),
                            (key::LEFT, 0, if ar { 1 } else { -1 }),
                        ] {
                            if ui.pressed(k, m) {
                                *rows = (*rows as i32 + dr).clamp(1, 8) as usize;
                                *cols = (*cols as i32 + dc).clamp(1, n as i32) as usize
                            }
                        }
                        for i in 0..8 {
                            for j in 0..n {
                                let k = if ar { n - 1 - j } else { j };
                                let q = rect(
                                    grid.x + k as f32 * cell,
                                    grid.y + i as f32 * cell,
                                    cell,
                                    cell,
                                )
                                .inset(2., 2.);
                                let on = i < *rows && j < *cols;
                                ui.p.round(q, 3., if on { ui.t.accent_soft } else { ui.t.raised });
                                ui.p.round_stroke(
                                    q,
                                    3.,
                                    if on { ui.t.accent } else { ui.t.line_strong },
                                    1.,
                                )
                            }
                        }
                        let id = ui.id("grid");
                        let name = l("Table size", "حجم الجدول");
                        if ui.interact(id, grid, Role::Button, name, true).clicked {
                            done = true
                        }
                        let q = rect(r.x, grid.bottom() + 6., r.w, 22.);
                        let s = digits(format!("{} × {}", *cols, *rows), ar);
                        ui.label(q, &s, 13., 500, ui.t.ink, Align::Center);
                        let (yes, no) = foot(ui, r, l("Insert", "إدراج"), true);
                        (done || yes, no)
                    },
                );
                if pick.0 {
                    let (r, c) = (*rows, *cols);
                    self.insert_table(r, c)
                }
                x || pick.0 || pick.1
            }
            Dialog::TableProps(f) => {
                let (x, (go, no)) = ui.modal(
                    "table-props",
                    480.,
                    400.,
                    l("Table properties", "خصائص الجدول"),
                    |ui, r| {
                        let mut u = Form {
                            ui,
                            r,
                            bad: false,
                            id: 0,
                        };
                        u.pair(
                            cm,
                            (l("Table width", "عرض الجدول"), &mut f.width, (1., 100.)),
                            (l("Row height", "ارتفاع الصف"), &mut f.height, (0., 50.)),
                        );
                        let q = u.row(30.);
                        let q = u.half(q, 0);
                        u.field(
                            q,
                            0,
                            l("Cell padding", "حشوة الخلايا"),
                            cm,
                            &mut f.pad,
                            (0., 5.),
                        );
                        u.segments(
                            l("Position", "الموضع"),
                            &[
                                l("Start", "البداية"),
                                l("Center", "وسط"),
                                l("End", "النهاية"),
                            ],
                            &mut f.align,
                        );
                        u.title(l("Borders", "الحدود"));
                        let old = f.border;
                        let pts =
                            ["0.5", "1", "1.5", "2.25"].map(|v| digits(format!("{v} {point}"), ar));
                        u.select(
                            l("Line", "الخط"),
                            &[l("None", "بلا"), &pts[0], &pts[1], &pts[2], &pts[3]],
                            &mut f.border,
                        );
                        f.apply_border |= old != f.border;
                        let q = u.row(30.);
                        let (b, a) = q.end(q.w * 0.62, ar);
                        let c = u.ui.t.ink;
                        u.ui.label(a, l("Colour", "اللون"), LABEL, 400, c, Align::Start);
                        let id = u.ui.id("border-color");
                        let sw = b.start(64., ar).0.inset(0., 2.);
                        if u.ui
                            .interact(
                                id,
                                sw,
                                Role::Button,
                                l("Border colour", "لون الحدود"),
                                f.border > 0,
                            )
                            .clicked
                        {
                            u.ui.open_popup(id, sw)
                        }
                        u.ui.p.round(sw, 5., f.color);
                        let c = u.ui.t.line_strong;
                        u.ui.p.round_stroke(sw, 5., c, 1.);
                        if let Some(Some(c)) = u.ui.color_popup(id, Some(f.color), false) {
                            f.color = c;
                            f.apply_border = true
                        }
                        u.check(
                            l(
                                "Repeat the first row on every page",
                                "تكرار الصف الأول في كل صفحة",
                            ),
                            &mut f.header,
                        );
                        u.check(
                            l("Right-to-left table", "الجدول من اليمين لليسار"),
                            &mut f.rtl,
                        );
                        let ok = !u.bad;
                        foot(u.ui, r, apply, ok)
                    },
                );
                if go {
                    let f = &**f;
                    self.table_edit(|t, rows, _| {
                        let v = |e: &TextEdit| parse(e).unwrap_or(0.) * CM;
                        let (w, sum) = (v(&f.width), t.cols.iter().sum::<f32>());
                        if (w - sum).abs() > 0.5 {
                            t.cols.iter_mut().for_each(|c| *c = (*c * w / sum).max(8.))
                        }
                        t.align = [Align::Start, Align::Center, Align::End][f.align];
                        if f.align > 0 {
                            t.indent = 0.
                        }
                        let p = v(&f.pad);
                        if (p - t.pad[3]).abs() > 0.2 {
                            t.pad[1] = p;
                            t.pad[3] = p;
                            edited(&mut t.src)
                        }
                        for r in rows.0..=rows.1.min(t.rows.len() - 1) {
                            if (v(&f.height) - t.rows[r].height).abs() > 0.2 {
                                t.rows[r].height = v(&f.height)
                            }
                        }
                        t.rows[0].header = f.header;
                        t.rtl = f.rtl;
                        if f.apply_border {
                            let e = match f.border {
                                0 => NO_EDGE,
                                k => edge([0.5, 1., 1.5, 2.25][k - 1], f.color),
                            };
                            for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                                c.borders = [e; 4];
                                edited(&mut c.src)
                            }
                        }
                        Some((rows.0, 0))
                    })
                }
                x || go || no
            }
            Dialog::Stats(v) => {
                let sel = v[1].1 > 0;
                let names = [
                    l("Pages", "الصفحات"),
                    l("Words", "الكلمات"),
                    l("Characters with spaces", "الأحرف مع المسافات"),
                    l("Characters without spaces", "الأحرف بلا مسافات"),
                    l("Paragraphs", "الفقرات"),
                ];
                let (x, ok) = ui.modal(
                    "stats",
                    380.,
                    if sel { 300. } else { 276. },
                    l("Word count", "عدد الكلمات"),
                    |ui, r| {
                        let mut rest = r;
                        if sel {
                            let (a, b) = rest.top(24.);
                            rest = b;
                            let (s, w) = a.end(90., ar);
                            ui.label(
                                s,
                                l("Selection", "التحديد"),
                                12.,
                                600,
                                ui.t.ink2,
                                Align::End,
                            );
                            ui.label(
                                w.end(90., ar).0,
                                l("Document", "المستند"),
                                12.,
                                600,
                                ui.t.ink2,
                                Align::End,
                            )
                        }
                        for (i, n) in names.iter().enumerate() {
                            let (a, b) = rest.top(30.);
                            rest = b;
                            ui.label(a, n, 13., 400, ui.t.ink, Align::Start);
                            let mut a = a;
                            if sel {
                                let (s, w) = a.end(90., ar);
                                if i > 0 {
                                    ui.label(s, &digits(v[i].1, ar), 13., 500, ui.t.ink, Align::End)
                                }
                                a = w
                            }
                            ui.label(
                                a.end(90., ar).0,
                                &digits(v[i].0, ar),
                                13.,
                                500,
                                ui.t.ink,
                                Align::End,
                            );
                            ui.p.fill(rect(r.x, rest.y - 1., r.w, 1.), ui.t.line)
                        }
                        close(ui, r)
                    },
                );
                x || ok
            }
            Dialog::Chars => {
                let (x, pick) = ui.modal(
                    "chars",
                    460.,
                    470.,
                    l("Special characters", "رموز خاصة"),
                    |ui, r| {
                        let mut y = r.y;
                        let mut pick = None;
                        for (en, a, set) in CHARS {
                            ui.label(
                                rect(r.x, y, r.w, 20.),
                                l(en, a),
                                12.,
                                600,
                                ui.t.ink2,
                                Align::Start,
                            );
                            y += 22.;
                            for (i, s) in set.iter().enumerate() {
                                let (c, k) = (i % 15, i / 15);
                                let x = if ar {
                                    r.right() - (c + 1) as f32 * 28.
                                } else {
                                    r.x + c as f32 * 28.
                                };
                                let q = rect(x, y + k as f32 * 30., 27., 28.);
                                // Marks need a letter to sit on.
                                let mark = s.chars().all(|c| matches!(c as u32, 0x64b..=0x670));
                                let shown = if mark {
                                    format!("ـ{s}")
                                } else {
                                    (*s).to_owned()
                                };
                                let id = ui.id((en, i));
                                let o = ui.interact(id, q, Role::Button, &shown, true);
                                ui.p.round(
                                    q,
                                    4.,
                                    if o.hovered {
                                        ui.t.accent_soft
                                    } else {
                                        ui.t.raised
                                    },
                                );
                                // The basmala is one very wide character.
                                let st = warraq_ui::text::Style::new(
                                    "Arial",
                                    if *s == "﷽" { 6. } else { 16. },
                                );
                                ui.styled(q, &shown, &st, ui.t.ink, Align::Center);
                                if o.clicked {
                                    pick = Some(*s)
                                }
                            }
                            y += set.len().div_ceil(15) as f32 * 30. + 6.
                        }
                        (pick, close(ui, r))
                    },
                );
                if let Some(s) = pick.0 {
                    self.insert_text(s, 0)
                }
                x || pick.1
            }
            Dialog::Keys => {
                let (x, ok) = ui.modal(
                    "keys",
                    520.,
                    460.,
                    l("Keyboard shortcuts", "اختصارات لوحة المفاتيح"),
                    |ui, r| {
                        let list = rect(r.x, r.y, r.w, r.h - 46.);
                        ui.scroll("keys", list, KEYS.len() as f32 * 28., |ui, q| {
                            for (i, (k, en, a)) in KEYS.iter().enumerate() {
                                let row = rect(q.x, q.y + i as f32 * 28., q.w - 14., 28.);
                                let row = if ar { row.offset(14., 0.) } else { row };
                                if !row.overlaps(&list) {
                                    continue;
                                }
                                ui.label(row, l(en, a), 13., 400, ui.t.ink, Align::Start);
                                // Key names read left to right in both languages.
                                let s = format!("\u{2066}{k}\u{2069}");
                                ui.label(row, &s, 12.5, 500, ui.t.ink2, Align::End);
                                ui.p.fill(rect(row.x, row.bottom() - 1., row.w, 1.), ui.t.line)
                            }
                        });
                        close(ui, r)
                    },
                );
                x || ok
            }
        }
    }
}
fn close(ui: &mut Ui, r: Rect) -> bool {
    let s = ui.tr("Close", "إغلاق").to_owned();
    let w = ui.button_width(&s, "").max(84.);
    ui.button(r.bottom_strip(34.).0.end(w, ui.ar).0, &s, "", true, true)
}
/// Completes an address typed without its scheme.
pub fn address(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(u) = safe_href(s) {
        return Some(u);
    }
    if s.contains("://") || s.contains(char::is_whitespace) || s.split('/').next()?.contains(':') {
        return None;
    }
    if s.contains('@') && !s.contains('/') {
        return safe_href(&format!("mailto:{s}"));
    }
    s.contains('.')
        .then(|| safe_href(&format!("https://{s}")))?
}
/// Changes how text flows and gives a floating picture a place.
pub fn set_wrap(p: &mut Picture, w: ImgWrap) {
    if p.wrap == ImgWrap::Inline && w != ImgWrap::Inline {
        p.x = (Anchor::Margin, Place::Start);
        p.y = (Anchor::Text, Place::At(0.))
    }
    p.wrap = w
}
#[test]
fn addresses() {
    assert_eq!(
        address("example.com/a").as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(address("a@b.co").as_deref(), Some("mailto:a@b.co"));
    assert_eq!(address("javascript:alert(1)"), None);
    assert_eq!(address("file:///c:/x"), None);
    assert_eq!(address("word"), None);
    assert_eq!(parse(&TextEdit::new("٢٫٥")), Some(2.5));
}
