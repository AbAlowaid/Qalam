//! Print dialog with a live preview of the sheets that will be printed.
use crate::{printer::*, sheet::*};
use std::{
    collections::HashMap,
    sync::mpsc::{channel, Receiver, Sender},
};
use warraq_ui::text::Align;
use warraq_ui::{edit::TextEdit, editor::Pages, gfx::*, theme::*, ui::*};
use windows::{
    core::Interface,
    Win32::Graphics::Direct2D::{Common::D2D1_COMPOSITE_MODE_SOURCE_OVER, *},
};

pub enum PrintAction {
    Print(PrintOptions),
    /// Ask for a file name, then call [`crate::pdf_with`].
    ExportPdf(PrintOptions),
    Cancel,
}
enum Loaded {
    Printers(Vec<Printer>),
    Capabilities(String, Capabilities),
}
struct Preview {
    options: PrintOptions,
    list: Vec<Sheet>,
    /// Recorded sheet, its index and the graphics device it belongs to.
    drawn: Option<(usize, usize, ID2D1CommandList)>,
}
/// Keep one instance while the dialog is open and call [`PrintDialog::ui`] every frame.
pub struct PrintDialog {
    title: String,
    current: usize,
    /// `None` until Windows has answered.
    printers: Option<Vec<Printer>>,
    known: HashMap<String, Capabilities>,
    channel: (Sender<Loaded>, Receiver<Loaded>),
    o: PrintOptions,
    which: usize,
    range: TextEdit,
    copies: TextEdit,
    sheet: usize,
    /// `None` fits the whole sheet.
    zoom: Option<f32>,
    pan: Point,
    drag: Option<(Point, Point)>,
    preview: Option<Preview>,
    focus: u64,
}
const PER_SHEET: [u8; 5] = [1, 2, 4, 6, 9];

impl PrintDialog {
    /// `title` names the document and `current` is the page in view, counted from 0. Printers are
    /// read in the background.
    pub fn new(title: &str, current: usize) -> PrintDialog {
        let d = Self::empty(title, current);
        let tx = d.channel.0.clone();
        std::thread::spawn(move || {
            let list = printers();
            let first = list.first().map(|p| p.name.clone());
            let _ = tx.send(Loaded::Printers(list));
            if let Some(name) = first {
                let caps = capabilities(&name);
                let _ = tx.send(Loaded::Capabilities(name, caps));
            }
        });
        d
    }
    /// A dialog for known printers, the first one selected.
    pub fn with_printers(
        title: &str,
        current: usize,
        printers: Vec<(Printer, Capabilities)>,
    ) -> PrintDialog {
        let mut d = Self::empty(title, current);
        let list = printers.iter().map(|p| p.0.clone()).collect();
        d.known = printers.into_iter().map(|p| (p.0.name, p.1)).collect();
        d.receive(Loaded::Printers(list));
        d
    }
    fn empty(title: &str, current: usize) -> PrintDialog {
        PrintDialog {
            title: title.into(),
            current,
            printers: None,
            known: HashMap::new(),
            channel: channel(),
            o: PrintOptions::default(),
            which: 0,
            range: TextEdit::default(),
            copies: TextEdit::new("1"),
            sheet: 0,
            zoom: None,
            pan: pt(0., 0.),
            drag: None,
            preview: None,
            focus: 0,
        }
    }
    fn receive(&mut self, l: Loaded) {
        match l {
            Loaded::Printers(v) => {
                let first = v.first().map(|p| p.name.clone());
                self.printers = Some(v);
                if let Some(n) = first {
                    self.o.printer = n;
                    self.adopt()
                }
            }
            Loaded::Capabilities(name, c) => {
                let mine = name == self.o.printer;
                self.known.insert(name, c);
                if mine {
                    self.adopt()
                }
            }
        }
    }
    /// Takes over the chosen printer's own colour, sides and paper.
    fn adopt(&mut self) {
        if let Some(c) = self.known.get(&self.o.printer) {
            self.o.color = c.default_color || !c.color;
            self.o.duplex = c.default_duplex;
            self.o.paper = None;
        }
    }
    fn choose(&mut self, name: String) {
        if !self.known.contains_key(&name) {
            let (tx, n) = (self.channel.0.clone(), name.clone());
            std::thread::spawn(move || {
                let c = capabilities(&n);
                let _ = tx.send(Loaded::Capabilities(n, c));
            });
        }
        self.o.printer = name;
        self.adopt()
    }
    /// The settings as shown, or `None` while a field is invalid.
    fn options(&self, count: usize, rtl: bool) -> Option<PrintOptions> {
        let pages = match self.which {
            0 => None,
            1 => Some(vec![self.current.min(count.saturating_sub(1))]),
            _ => Some(parse_range(&self.range.text, count)?),
        };
        Some(PrintOptions {
            pages,
            copies: copies(&self.copies.text)?,
            rtl,
            ..self.o.clone()
        })
    }
    /// Shows the dialog. Nothing is printed here: the caller acts on the returned choice.
    pub fn ui(&mut self, ui: &mut Ui, pages: &dyn Pages) -> Option<PrintAction> {
        while let Ok(l) = self.channel.1.try_recv() {
            self.receive(l)
        }
        if ui.ar && self.copies.text == "1" {
            self.copies.set("١")
        }
        let waiting = self.printers.is_none()
            || (!self.o.printer.is_empty() && !self.known.contains_key(&self.o.printer));
        if waiting {
            ui.wake(80)
        }
        let title = ui.tr("Print", "طباعة").to_owned();
        let (close, action) = ui.modal("print", 960., 660., &title, |ui, r| {
            let (foot, body) = r.bottom_strip(36.);
            let body = rect(body.x, body.y, body.w, body.h - 14.);
            let (side, rest) = body.end(if body.w > 760. { 300. } else { 272. }, ui.ar);
            let view = rest.end(16., ui.ar).1;
            self.settings(ui, side, pages.count());
            let valid = self.options(pages.count(), ui.ar);
            self.show(ui, view, pages, valid.as_ref());
            self.footer(ui, foot, valid, waiting)
        });
        if close {
            Some(PrintAction::Cancel)
        } else {
            action
        }
    }
    fn settings(&mut self, ui: &mut Ui, r: Rect, count: usize) {
        let caps = self.known.get(&self.o.printer).cloned();
        let custom = self.which == 2;
        let bad_range = custom && parse_range(&self.range.text, count).is_none();
        let bad_copies = copies(&self.copies.text).is_none();
        let many = copies(&self.copies.text).is_some_and(|c| c > 1);
        let (papers, color, sides) = caps.as_ref().map_or((false, false, false), |c| {
            (!c.papers.is_empty(), c.color, c.two_sided)
        });
        const ROW: f32 = 62.;
        let height = ROW * (5. + papers as u8 as f32 + (color || sides) as u8 as f32)
            + if custom { 60. } else { 0. };
        let view = r.h;
        let mut focused = None;
        ui.scroll("print-settings", r, height, |ui, a| {
            let ar = ui.ar;
            // Leaves room for the scroll bar and for focus rings.
            let a = if height > view {
                a.end(14., ar).1.inset(3., 0.)
            } else {
                a.inset(3., 0.)
            };
            let mut y = a.y;
            let mut row = |h: f32| {
                let o = rect(a.x, y, a.w, h);
                y += h;
                o
            };
            let mut see = |ui: &Ui, id: &str, r: Rect| {
                if ui.box_focused(id) {
                    focused = Some((ui.id(id), r.y - a.y, r.bottom() - a.y))
                }
            };
            // Printer
            let q = row(ROW);
            let f = named(ui, q, "Printer", "الطابعة");
            match &self.printers {
                Some(v) if !v.is_empty() => {
                    let names: Vec<&str> = v.iter().map(|p| p.name.as_str()).collect();
                    let sel = v.iter().position(|p| p.name == self.o.printer).unwrap_or(0);
                    let pick =
                        ui.select("p-printer", f, ui_tr(ar, "Printer", "الطابعة"), &names, sel);
                    see(ui, "p-printer", q);
                    if let Some(i) = pick {
                        let n = v[i].name.clone();
                        self.choose(n)
                    }
                }
                v => {
                    let s = if v.is_some() {
                        ui_tr(ar, "No printer is installed", "لا توجد طابعة مثبّتة")
                    } else {
                        ui_tr(ar, "Looking for printers…", "جارٍ البحث عن الطابعات…")
                    };
                    ui.label(f, s, 13.5, 400, ui.t.ink3, Align::Start)
                }
            }
            // Copies
            let q = row(ROW);
            let f = named(ui, q, "Copies", "عدد النسخ");
            let (less, rest) = f.start(32., ar);
            let (field, rest) = rest.inset(0., 0.).start(4. + 56. + 4., ar);
            let (more, rest) = rest.start(32., ar);
            let n = copies(&self.copies.text).unwrap_or(1);
            let step = |ui: &mut Ui, id: &str, r: Rect, icon: &str, tip: &str, on: bool| {
                ui.icon_button(id, r, icon, tip, false, on).clicked
            };
            if step(
                ui,
                "p-less",
                less,
                "minus",
                ui_tr(ar, "Fewer copies", "نسخ أقل"),
                n > 1,
            ) {
                self.copies.set(&digits(n - 1, ar))
            }
            ui.text_box(
                "p-copies",
                field.inset(4., 0.),
                ui_tr(ar, "Copies", "عدد النسخ"),
                "",
                &mut self.copies,
            );
            see(ui, "p-copies", q);
            if step(
                ui,
                "p-more",
                more,
                "plus",
                ui_tr(ar, "More copies", "نسخ أكثر"),
                n < 999,
            ) {
                self.copies.set(&digits(n + 1, ar))
            }
            let rest = rest.start(10., ar).1;
            if bad_copies {
                ui.label(
                    rest,
                    ui_tr(ar, "1 to 999", "من ١ إلى ٩٩٩"),
                    12.5,
                    500,
                    ui.t.bad,
                    Align::Start,
                )
            } else if many {
                ui.checkbox(
                    rest,
                    ui_tr(ar, "Collate", "ترتيب النسخ"),
                    &mut self.o.collate,
                );
            }
            // Pages
            let q = row(ROW);
            let f = named(ui, q, "Pages", "الصفحات");
            let options = if ar {
                ["كل الصفحات", "الصفحة الحالية", "صفحات محددة"]
            } else {
                ["All pages", "Current page", "Selected pages"]
            };
            if let Some(i) = ui.select(
                "p-pages",
                f,
                ui_tr(ar, "Pages", "الصفحات"),
                &options,
                self.which,
            ) {
                self.which = i;
                if i == 2 {
                    let id = ui.id("p-range");
                    ui.focus(id)
                }
            }
            see(ui, "p-pages", q);
            if custom {
                let q = row(60.);
                let f = rect(q.x, q.y - 4., q.w, 32.);
                ui.text_box(
                    "p-range",
                    f,
                    ui_tr(ar, "Page range", "نطاق الصفحات"),
                    ui_tr(ar, "For example 1-3, 5, 8", "مثال: ١-٣، ٥، ٨"),
                    &mut self.range,
                );
                see(ui, "p-range", q);
                let hint = rect(q.x, f.bottom() + 2., q.w, 20.);
                let total = digits(count, ar);
                if bad_range && !self.range.text.trim().is_empty() {
                    let s = if ar {
                        format!("اكتب صفحات من ١ إلى {total}، مثل ١-٣، ٥")
                    } else {
                        format!("Use pages 1 to {total}, such as 1-3, 5")
                    };
                    ui.label(hint, &s, 12., 500, ui.t.bad, Align::Start)
                } else {
                    let s = if ar {
                        format!("في المستند {total} من الصفحات")
                    } else {
                        format!("The document has {total} pages")
                    };
                    ui.label(hint, &s, 12., 400, ui.t.ink3, Align::Start)
                }
            }
            // Orientation and pages per sheet
            let q = row(ROW);
            let (left, right) = halves(q, ar);
            let f = named(ui, left, "Orientation", "الاتجاه");
            let options = if ar {
                ["تلقائي", "طولي", "عرضي"]
            } else {
                ["Automatic", "Portrait", "Landscape"]
            };
            let all = [
                Orientation::Auto,
                Orientation::Portrait,
                Orientation::Landscape,
            ];
            let sel = all
                .iter()
                .position(|x| *x == self.o.orientation)
                .unwrap_or(0);
            if let Some(i) = ui.select(
                "p-turn",
                f,
                ui_tr(ar, "Orientation", "الاتجاه"),
                &options,
                sel,
            ) {
                self.o.orientation = all[i]
            }
            see(ui, "p-turn", q);
            let f = named(ui, right, "Pages per sheet", "صفحات في الورقة");
            let names = PER_SHEET.map(|n| digits(n, ar));
            let names = names.each_ref().map(|s| s.as_str());
            let sel = PER_SHEET
                .iter()
                .position(|n| *n == self.o.per_sheet)
                .unwrap_or(0);
            if let Some(i) = ui.select(
                "p-nup",
                f,
                ui_tr(ar, "Pages per sheet", "صفحات في الورقة"),
                &names,
                sel,
            ) {
                self.o.per_sheet = PER_SHEET[i]
            }
            see(ui, "p-nup", q);
            // Paper
            if let Some(c) = caps.as_ref().filter(|_| papers) {
                let q = row(ROW);
                let f = named(ui, q, "Paper", "الورق");
                let mut names = vec![ui_tr(ar, "Match the document", "حسب المستند")];
                names.extend(c.papers.iter().map(|p| p.name.as_str()));
                let sel = self
                    .o
                    .paper
                    .as_ref()
                    .and_then(|p| c.papers.iter().position(|x| x.id == p.id))
                    .map_or(0, |i| i + 1);
                if let Some(i) = ui.select("p-paper", f, ui_tr(ar, "Paper", "الورق"), &names, sel)
                {
                    self.o.paper = i.checked_sub(1).map(|i| c.papers[i].clone())
                }
                see(ui, "p-paper", q);
            }
            // Scaling. Several pages per sheet always fit their part of it.
            let q = row(ROW);
            let f = named(ui, q, "Scale", "المقياس");
            if self.o.per_sheet > 1 {
                ui.label(
                    f,
                    ui_tr(ar, "Fitted to the sheet", "ملائم للورقة"),
                    13.5,
                    400,
                    ui.t.ink3,
                    Align::Start,
                )
            } else {
                let options = if ar {
                    [
                        "تصغير الصفحات الكبيرة",
                        "ملاءمة مساحة الطباعة",
                        "الحجم الفعلي",
                    ]
                } else {
                    [
                        "Shrink oversized pages",
                        "Fit to printable area",
                        "Actual size",
                    ]
                };
                let all = [Scaling::Shrink, Scaling::Fit, Scaling::Actual];
                let sel = all.iter().position(|x| *x == self.o.scaling).unwrap_or(0);
                if let Some(i) =
                    ui.select("p-scale", f, ui_tr(ar, "Scale", "المقياس"), &options, sel)
                {
                    self.o.scaling = all[i]
                }
                see(ui, "p-scale", q);
            }
            if color || sides {
                let q = row(ROW);
                let (left, right) = halves(q, ar);
                if color {
                    let f = named(ui, left, "Color", "الألوان");
                    let options = if ar {
                        ["ملوّن", "رمادي"]
                    } else {
                        ["Color", "Grayscale"]
                    };
                    if let Some(i) = ui.select(
                        "p-color",
                        f,
                        ui_tr(ar, "Color", "الألوان"),
                        &options,
                        !self.o.color as usize,
                    ) {
                        self.o.color = i == 0
                    }
                    see(ui, "p-color", q);
                }
                if sides {
                    let f = named(ui, if color { right } else { left }, "Two-sided", "الوجهان");
                    let options = if ar {
                        ["وجه واحد", "الحافة الطويلة", "الحافة القصيرة"]
                    } else {
                        ["One side", "Long edge", "Short edge"]
                    };
                    let all = [Duplex::Off, Duplex::LongEdge, Duplex::ShortEdge];
                    let sel = all.iter().position(|x| *x == self.o.duplex).unwrap_or(0);
                    if let Some(i) = ui.select(
                        "p-sides",
                        f,
                        ui_tr(ar, "Two-sided", "الوجهان"),
                        &options,
                        sel,
                    ) {
                        self.o.duplex = all[i]
                    }
                    see(ui, "p-sides", q);
                }
            }
        });
        // Bring a control reached with Tab into view, but let the wheel move away from it.
        if let Some((id, top, bottom)) = focused {
            if id != self.focus {
                self.focus = id;
                ui.scroll_to("print-settings", top, bottom, view);
                ui.again()
            }
        }
    }
    fn footer(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        valid: Option<PrintOptions>,
        waiting: bool,
    ) -> Option<PrintAction> {
        let ready = valid.is_some() && !waiting && !self.o.printer.is_empty();
        let (print, pdf, cancel) = if ui.ar {
            ("طباعة", "حفظ بصيغة PDF", "إلغاء")
        } else {
            ("Print", "Save as PDF", "Cancel")
        };
        let mut rest = r;
        let mut hit = [false; 3];
        let sheets = self.preview.as_ref().map_or(0, |p| p.list.len());
        let has_pages = sheets > 0;
        for (i, (label, icon, on)) in [
            (print, "print", ready && has_pages),
            (pdf, "download", valid.is_some() && has_pages),
            (cancel, "", true),
        ]
        .into_iter()
        .enumerate()
        {
            let w = ui.button_width(label, icon).max(84.);
            let (b, left) = rest.end(w, ui.ar);
            rest = left.end(8., ui.ar).1;
            hit[i] = ui.button(b, label, icon, i == 0, on);
        }
        ui.label(rest, &self.title, 12.5, 400, ui.t.ink3, Align::Start);
        match hit {
            [true, ..] => valid.map(PrintAction::Print),
            [_, true, _] => valid.map(PrintAction::ExportPdf),
            [_, _, true] => Some(PrintAction::Cancel),
            _ => None,
        }
    }
    fn show(&mut self, ui: &mut Ui, r: Rect, pages: &dyn Pages, o: Option<&PrintOptions>) {
        // An unfinished field keeps the last good preview on screen.
        if let Some(o) = o {
            if self.preview.as_ref().is_none_or(|p| p.options != *o) {
                let caps = self.known.get(&self.o.printer);
                let list = Sheets::new(
                    pages,
                    o,
                    caps.map_or(&[], |c| &c.papers),
                    caps.and_then(|c| c.paper.as_ref()),
                )
                .list;
                self.preview = Some(Preview {
                    options: o.clone(),
                    list,
                    drawn: None,
                });
            }
        }
        let count = self.preview.as_ref().map_or(0, |p| p.list.len());
        self.sheet = self.sheet.min(count.saturating_sub(1));
        let (bar, view) = r.bottom_strip(40.);
        ui.p.round(view, 8., ui.t.desk);
        let (w, h) = self
            .preview
            .as_ref()
            .and_then(|p| p.list.get(self.sheet))
            .map_or((794., 1123.), |s| (s.w, s.h));
        let fit = ((view.w - 36.) / w).min((view.h - 36.) / h).clamp(0.01, 4.);
        let id = ui.id("print-view");
        let of = if ui.ar {
            format!(
                "الورقة {} من {}",
                digits(self.sheet + 1, true),
                digits(count, true)
            )
        } else {
            format!("Sheet {} of {count}", self.sheet + 1)
        };
        let label = ui.tr("Print preview", "معاينة الطباعة").to_owned();
        let ev = ui.canvas(id, view, &label, Some(of.clone()));
        self.navigate(ui, view, (w, h), fit, count, ev);
        let k = self.zoom.unwrap_or(fit);
        self.pan = bounded(self.pan, view, (w, h), k);
        let c = view.center();
        let page = rect(
            c.x - w * k / 2. + self.pan.x,
            c.y - h * k / 2. + self.pan.y,
            w * k,
            h * k,
        );
        if count > 0 {
            ui.clip(view.inset(1., 1.), |ui| {
                ui.p.shadow(
                    page,
                    0.,
                    12.,
                    Color::BLACK.alpha(if ui.t.dark { 0.5 } else { 0.2 }),
                );
                ui.p.fill(page, Color::WHITE);
                ui.p.clip(page, |p| self.draw(p, pages, page, k))
            });
        } else {
            ui.label(
                view,
                ui_tr(ui.ar, "There are no pages to print", "لا توجد صفحات للطباعة"),
                14.,
                400,
                ui.t.ink3,
                Align::Center,
            )
        }
        ui.p.round_stroke(
            view,
            8.,
            if ui.focused(id) && ui.mem.key_nav {
                ui.t.accent
            } else {
                ui.t.line
            },
            1.,
        );
        // Paging and zoom
        let bar = rect(bar.x, bar.y + 8., bar.w, 32.);
        let ar = ui.ar;
        let (back, rest) = bar.start(32., ar);
        let (text, rest) = rest.start((bar.w - 64. - 64. - 40.).clamp(80., 130.), ar);
        let (next, rest) = rest.start(32., ar);
        let (b, n) = if ar {
            ("chevR", "chevL")
        } else {
            ("chevL", "chevR")
        };
        if ui
            .icon_button(
                "p-back",
                back,
                b,
                ui_tr(ar, "Previous sheet", "الورقة السابقة"),
                false,
                self.sheet > 0,
            )
            .clicked
        {
            self.sheet -= 1;
            ui.again()
        }
        ui.label(text, &of, 12.5, 500, ui.t.ink2, Align::Center);
        if ui
            .icon_button(
                "p-next",
                next,
                n,
                ui_tr(ar, "Next sheet", "الورقة التالية"),
                false,
                self.sheet + 1 < count,
            )
            .clicked
        {
            self.sheet += 1;
            ui.again()
        }
        let (whole, rest) = rest.end(32., ar);
        if ui
            .icon_button(
                "p-fit",
                whole,
                "expand",
                ui_tr(ar, "Show the whole sheet", "عرض الورقة كاملة"),
                false,
                self.zoom.is_some(),
            )
            .clicked
        {
            self.zoom = None;
            self.pan = pt(0., 0.);
            ui.again()
        }
        let mut z = k;
        if rest.w >= 220. {
            // The slider rounds its value, which is not a request to leave "fit".
            if ui.zoom_control(rest.end(210., ar).0, &mut z, (0.1, 4.))
                && (z / k - 1.).abs() > 0.004
            {
                self.zoom_to(z, k, c, c);
                ui.again()
            }
        } else {
            let (plus, rest) = rest.end(28., ar);
            let minus = rest.end(28., ar).0;
            if ui
                .icon_button(
                    "p-out",
                    minus,
                    "minus",
                    ui_tr(ar, "Zoom out", "تصغير"),
                    false,
                    k > 0.1,
                )
                .clicked
            {
                self.zoom_to(k / 1.25, k, c, c);
                ui.again()
            }
            if ui
                .icon_button(
                    "p-in",
                    plus,
                    "plus",
                    ui_tr(ar, "Zoom in", "تكبير"),
                    false,
                    k < 4.,
                )
                .clicked
            {
                self.zoom_to(k * 1.25, k, c, c);
                ui.again()
            }
        }
    }
    /// Keeps the point under `at` in place.
    fn zoom_to(&mut self, z: f32, old: f32, at: Point, center: Point) {
        let z = z.clamp(0.1, 4.);
        let g = z / old;
        let d = pt(at.x - center.x, at.y - center.y);
        self.pan = pt(d.x - (d.x - self.pan.x) * g, d.y - (d.y - self.pan.y) * g);
        self.zoom = Some(z)
    }
    fn navigate(
        &mut self,
        ui: &mut Ui,
        view: Rect,
        size: (f32, f32),
        fit: f32,
        count: usize,
        ev: Event,
    ) {
        let k = self.zoom.unwrap_or(fit);
        let old = (self.pan, self.sheet, self.zoom);
        let last = count.saturating_sub(1);
        let turn = |d: &mut Self, by: i32| {
            let n = (d.sheet as i32 + by).clamp(0, last as i32) as usize;
            if n != d.sheet {
                d.sheet = n;
                // Continue at the edge the reader arrives from.
                d.pan.y = if by > 0 { 1e6 } else { -1e6 }
            }
        };
        let scroll = |d: &mut Self, x: f32, y: f32| {
            let to = bounded(pt(d.pan.x + x, d.pan.y + y), view, size, k);
            if y != 0. && to.y == d.pan.y {
                turn(d, if y < 0. { 1 } else { -1 })
            } else {
                d.pan = to
            }
        };
        match ev {
            Event::Wheel { dx, dy } => scroll(self, dx, dy),
            Event::Zoom(f) => self.zoom_to(k * f, k, ui.pos(), view.center()),
            Event::Down { .. } => self.drag = Some((ui.pos(), self.pan)),
            Event::Move => {
                if let Some((from, pan)) = self.drag.filter(|_| ui.mem.captured()) {
                    let p = ui.pos();
                    self.pan = bounded(
                        pt(pan.x + p.x - from.x, pan.y + p.y - from.y),
                        view,
                        size,
                        k,
                    )
                }
                if bounded(pt(1e6, 1e6), view, size, k) != pt(0., 0.) {
                    ui.cursor(Cursor::Move)
                }
            }
            Event::Up { .. } => self.drag = None,
            Event::Cancel => {
                if let Some((_, pan)) = self.drag.take() {
                    self.pan = pan
                }
            }
            Event::Key(c) if ui.mods() == Mods::default() => match c {
                key::PGDN => scroll(self, 0., -view.h * 0.9),
                key::PGUP => scroll(self, 0., view.h * 0.9),
                key::DOWN => scroll(self, 0., -60.),
                key::UP => scroll(self, 0., 60.),
                key::LEFT => self.pan = bounded(pt(self.pan.x + 60., self.pan.y), view, size, k),
                key::RIGHT => self.pan = bounded(pt(self.pan.x - 60., self.pan.y), view, size, k),
                key::HOME => self.sheet = 0,
                key::END => self.sheet = last,
                _ => ui.give_back(Event::Key(c)),
            },
            Event::None => {}
            // Tab, Escape and shortcuts belong to the dialog.
            e @ (Event::Key(_) | Event::Text(_)) => ui.give_back(e),
            _ => {}
        }
        if old != (self.pan, self.sheet, self.zoom) {
            ui.again()
        }
    }
    /// Replays a recording so hovering a button never lays the page out again.
    fn draw(&mut self, p: &Painter, pages: &dyn Pages, page: Rect, k: f32) {
        let Some(v) = &mut self.preview else { return };
        let device = gfx().d2d_device().map_or(0, |d| d.as_raw() as usize);
        if !matches!(&v.drawn, Some((i, d, _)) if *i == self.sheet && *d == device) {
            let sheets = Sheets::arranged(pages, std::mem::take(&mut v.list));
            v.drawn = p
                .record(|| sheets.paint(self.sheet, p))
                .map(|l| (self.sheet, device, l));
            v.list = sheets.list;
        }
        let Some((_, _, list)) = &v.drawn else { return };
        p.with(then(scale(k, k), translate(page.x, page.y)), |p| {
            if v.options.color || grey(p, list).is_none() {
                p.replay(list)
            }
        })
    }
}
fn grey(p: &Painter, list: &ID2D1CommandList) -> Option<()> {
    unsafe {
        let e = p.ctx.CreateEffect(&CLSID_D2D1Grayscale).ok()?;
        e.SetInput(0, list, true);
        p.ctx.DrawImage(
            &e.GetOutput().ok()?,
            None,
            None,
            D2D1_INTERPOLATION_MODE_LINEAR,
            D2D1_COMPOSITE_MODE_SOURCE_OVER,
        );
    }
    Some(())
}
/// Limits panning so the sheet never leaves the view.
fn bounded(p: Point, view: Rect, (w, h): (f32, f32), k: f32) -> Point {
    let x = ((w * k + 36. - view.w) / 2.).max(0.);
    let y = ((h * k + 36. - view.h) / 2.).max(0.);
    pt(p.x.clamp(-x, x), p.y.clamp(-y, y))
}
fn ui_tr(ar: bool, en: &'static str, arabic: &'static str) -> &'static str {
    if ar {
        arabic
    } else {
        en
    }
}
/// Caption above a control. Returns the control's place.
fn named(ui: &mut Ui, r: Rect, en: &'static str, ar: &'static str) -> Rect {
    let s = ui_tr(ui.ar, en, ar);
    ui.label(
        rect(r.x, r.y, r.w, 20.),
        s,
        12.5,
        500,
        ui.t.ink2,
        Align::Start,
    );
    rect(r.x, r.y + 21., r.w, 32.)
}
fn halves(r: Rect, ar: bool) -> (Rect, Rect) {
    let w = (r.w - 10.) / 2.;
    (r.start(w, ar).0, r.end(w, ar).0)
}
fn copies(s: &str) -> Option<u16> {
    let v = parse_range(s.trim(), 999)?;
    // One plain number, so ranges and lists are refused.
    (v.len() == 1 && !s.contains(['-', ',', '،'])).then(|| v[0] as u16 + 1)
}
