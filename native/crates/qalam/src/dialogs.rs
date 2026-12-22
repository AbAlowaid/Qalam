//! Dialogs: password, link and QR, notes, dates, page numbers, crop, export and picture cutout.
use crate::{
    date::{self, Stamp},
    draw,
    editor::{trim, Act, Qalam},
    model::*,
    picture, raster,
    read::Source,
    sign::Sign,
    write,
};
use std::{any::Any, io::Write, sync::Arc};
use warraq_ui::{
    edit::TextEdit,
    editor::{Cx, Request, SaveJob},
    gfx::{gfx, Image},
    text::Align,
    theme::*,
    ui::*,
};

const MM: f32 = 72. / 25.4;
const NUMBERS: &str = "numbers";

pub struct Numbers {
    /// 0 to 5: top left, center, right, then bottom.
    place: usize,
    arabic: bool,
    total: bool,
    size: usize,
    color: Color,
}
pub struct Crop {
    page: usize,
    /// Left, top, right and bottom margin of the page as shown, in points.
    m: [f32; 4],
    edit: [TextEdit; 4],
    all: usize,
    grab: Option<(u8, Point, [f32; 4])>,
    empty: bool,
}
pub struct Export {
    format: usize,
    pages: usize,
    range: TextEdit,
    level: usize,
    dpi: usize,
    flatten: bool,
}
pub struct Cutout {
    id: u64,
    strength: f32,
    inner: bool,
    /// Settings of the running or finished job.
    asked: Option<(u32, bool)>,
    busy: bool,
    result: Option<(Arc<Asset>, Option<Image>, f32)>,
    failed: bool,
}
type CutResult = ((u32, bool), Option<(Asset, f32)>);
pub enum Dialog {
    Date,
    Note {
        new: Option<(usize, Box<Obj>)>,
        edit: TextEdit,
    },
    Link {
        qr: bool,
        edit: TextEdit,
    },
    Numbers(Numbers),
    Crop(Box<Crop>),
    Export(Export),
    Cutout(Cutout),
    Sign(Box<Sign>),
}
impl Dialog {
    pub fn note(new: Option<(usize, Obj)>, text: String) -> Dialog {
        Dialog::Note {
            new: new.map(|(p, o)| (p, Box::new(o))),
            edit: TextEdit::multi(text),
        }
    }
}
/// Accept and cancel buttons at the end of a dialog.
pub fn foot(ui: &mut Ui, r: Rect, ok: &str, on: bool) -> (bool, bool) {
    let q = r.bottom_strip(34.).0;
    let w = ui.button_width(ok, "").max(84.);
    let (a, rest) = q.end(w, ui.ar);
    let yes = ui.button(a, ok, "", true, on);
    let no = ui.tr("Cancel", "إلغاء").to_owned();
    let w = ui.button_width(&no, "").max(84.);
    let b = rest.end(8., ui.ar).1.end(w, ui.ar).0;
    (yes, ui.button(b, &no, "", false, true))
}
/// Caption at the start of a row and the space left for its control.
pub fn row(ui: &mut Ui, r: &mut Rect, label: &str, lead: f32) -> Rect {
    let (a, rest) = r.top(32.);
    *r = rest.top(8.).1;
    let (c, q) = a.start(lead, ui.ar);
    ui.label(c, label, 13., 400, ui.t.ink2, Align::Start);
    q
}
/// Swatch that opens the colour picker.
pub fn color_box(ui: &mut Ui, r: Rect, label: &str, value: Color) -> Option<Color> {
    let id = ui.id(("color", label));
    let b = r.start(52., ui.ar).0;
    let o = ui.interact(id, b, Role::Button, label, true);
    let t = ui.t;
    ui.p.round(b, 6., t.raised);
    let on = o.hovered || o.focused;
    ui.p.round_stroke(
        b,
        6.,
        if on { t.accent } else { t.line_strong },
        if o.focused { 2. } else { 1. },
    );
    ui.p.round(b.inset(5., 5.), 3., value);
    ui.p.round_stroke(b.inset(5., 5.), 3., t.line_strong, 1.);
    if o.clicked {
        ui.open_popup(id, b)
    }
    ui.color_popup(id, Some(value), false).flatten()
}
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
    if host.contains([':', '\\'])
        || host.starts_with('.')
        || host.ends_with('.')
        || !host.contains('.')
    {
        return None;
    }
    if host.contains('@') {
        return Some(format!("mailto:{s}"));
    }
    Some(format!("https://{s}"))
}
/// Page indexes from text such as "1-3, 5". `None` when it is not a valid list.
pub fn page_range(s: &str, count: usize) -> Option<Vec<usize>> {
    let s: String = s
        .chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '،' | '؛' | ';' => ',',
            '–' | '—' | '−' => '-',
            c => c,
        })
        .collect();
    let mut v = vec![];
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let one = |s: &str| {
            s.trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=count).contains(n))
        };
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (one(a)?, one(b)?);
                v.extend(a.min(b) - 1..a.max(b))
            }
            None => v.push(one(part)? - 1),
        }
    }
    v.sort();
    v.dedup();
    (!v.is_empty()).then_some(v)
}
fn mm(e: &TextEdit) -> Option<f32> {
    let s: String = e
        .text
        .trim()
        .chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '٫' | ',' => '.',
            c => c,
        })
        .collect();
    s.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.)
}
/// The visible area for margins of the page as it is shown.
fn crop_rect(p: &Page, m: [f32; 4]) -> Option<Rect> {
    let mut full = p.clone();
    full.crop = None;
    let (w, h) = full.size();
    let r = rect(m[0], m[1], w - m[0] - m[2], h - m[1] - m[3]);
    if r.w < 20. || r.h < 20. {
        return None;
    }
    Some(map_rect(&invert(&full.matrix(pt(0., 0.), 1.)), r))
}
impl Qalam {
    pub fn password_ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        ui.p.fill(area, ui.t.paper2);
        let Some(l) = &mut self.locked else { return };
        let (w, h) = (400f32.min(area.w - 24.), 236f32.min(area.h - 12.));
        let r = rect(
            area.center().x - w / 2.,
            area.y + ((area.h - h) * 0.4).max(6.),
            w,
            h,
        );
        ui.p.round(r, 12., ui.t.paper);
        ui.p.round_stroke(r, 12., ui.t.line, 1.);
        let r = r.inset(24., 20.);
        let title = ui.tr("This PDF is protected", "ملف PDF محمي").to_owned();
        ui.label(r.top(28.).0, &title, 18., 600, ui.t.ink, Align::Start);
        let s = if l.wrong {
            ui.tr(
                "That password did not open the file. Try again.",
                "لم تفتح كلمة المرور هذه الملف. حاول مرة أخرى.",
            )
        } else {
            ui.tr(
                "Type its password to open it. The password stays on this device.",
                "اكتب كلمة المرور لفتحه. لا تغادر كلمة المرور هذا الجهاز.",
            )
        }
        .to_owned();
        let c = if l.wrong { ui.t.bad } else { ui.t.ink2 };
        ui.paragraph(rect(r.x, r.y + 38., r.w, 44.), &s, 13.5, c);
        let q = rect(r.x, r.y + 90., r.w, 36.);
        let name = ui.tr("Password", "كلمة المرور").to_owned();
        let enter = ui.box_focused("password") && ui.pressed(key::ENTER, Mods::default());
        secret_box(ui, q, &name, &mut l.password);
        let (a, b) = if l.busy {
            ("Opening…", "جارٍ الفتح…")
        } else {
            ("Open", "فتح")
        };
        let s = ui.tr(a, b).to_owned();
        let w = ui.button_width(&s, "").max(96.);
        let on = !l.busy && !l.password.text.is_empty();
        let b = r.bottom_strip(36.).0.end(w, ui.ar).0;
        if (ui.button(b, &s, "", true, on) || enter) && on {
            l.busy = true;
            let (bytes, word) = (l.bytes.clone(), l.password.text.clone());
            Self::work(cx, "unlock", move || {
                Source::open(bytes.to_vec(), Some(&word))
            });
            ui.again()
        }
    }
    pub fn link_dialog(&mut self, qr: bool) {
        let kind = if qr { Kind::Qr } else { Kind::Link };
        let now = self
            .selected()
            .into_iter()
            .find(|o| o.kind == kind)
            .map(|o| o.url.clone());
        let mut edit = TextEdit::new(now.unwrap_or_default());
        edit.select_all();
        self.dialog = Some(Dialog::Link { qr, edit })
    }
    pub fn numbers_dialog(&mut self, ar: bool) {
        self.dialog = Some(Dialog::Numbers(Numbers {
            place: 4,
            arabic: ar,
            total: false,
            size: 1,
            color: rgb(0x333333),
        }))
    }
    pub fn crop_dialog(&mut self) {
        let page = self.view.page;
        let p = &self.st.pages[page];
        let mut full = (**p).clone();
        full.crop = None;
        let (w, h) = full.size();
        let v = map_rect(&full.matrix(pt(0., 0.), 1.), p.view());
        let m = [v.x, v.y, w - v.right(), h - v.bottom()].map(|x| x.max(0.));
        self.dialog = Some(Dialog::Crop(Box::new(Crop {
            page,
            m,
            edit: m.map(|x| TextEdit::new(trim(x / MM))),
            all: 0,
            grab: None,
            empty: false,
        })))
    }
    pub fn export_dialog(&mut self) {
        self.dialog = Some(Dialog::Export(Export {
            format: 0,
            pages: 0,
            range: TextEdit::default(),
            level: 0,
            dpi: 1,
            flatten: false,
        }))
    }
    pub fn cutout_dialog(&mut self, cx: &mut Cx) {
        let Some(o) = self.selected().into_iter().find(|o| o.asset.is_some()) else {
            return;
        };
        let mut c = Cutout {
            id: o.id,
            strength: 0.35,
            inner: false,
            asked: None,
            busy: false,
            result: None,
            failed: false,
        };
        self.cut_work(&mut c, cx);
        self.dialog = Some(Dialog::Cutout(c))
    }
    fn cut_work(&self, c: &mut Cutout, cx: &mut Cx) {
        let want = ((c.strength * 100.).round() as u32, c.inner);
        if c.busy || c.asked == Some(want) {
            return;
        }
        let Some(a) = self.st.page_of(c.id).and_then(|x| x.1.asset.clone()) else {
            return;
        };
        c.asked = Some(want);
        c.busy = true;
        Self::work(cx, "cutout", move || -> CutResult {
            (want, picture::cut_out(&a, want.0 as f32 / 100., want.1))
        })
    }
    pub fn cutout_done(&mut self, r: Box<dyn Any + Send>, cx: &mut Cx) {
        let Ok(r) = r.downcast::<CutResult>() else {
            return;
        };
        let (_, r) = *r;
        let Some(Dialog::Cutout(mut c)) = self.dialog.take_if(|d| matches!(d, Dialog::Cutout(_)))
        else {
            return;
        };
        c.busy = false;
        c.failed = r.is_none();
        c.result = r.map(|(a, share)| {
            let i = Image::decode(&a.bytes, 900);
            (Arc::new(a), i, share)
        });
        // The slider may have moved on while this was running.
        self.cut_work(&mut c, cx);
        self.dialog = Some(Dialog::Cutout(c))
    }
    pub fn dialogs(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let close = match &mut d {
            Dialog::Date => self.date_ui(ui),
            Dialog::Note { new, edit } => self.note_ui(ui, new, edit),
            Dialog::Link { qr, edit } => self.link_ui(ui, *qr, edit, cx),
            Dialog::Numbers(n) => self.numbers_ui(ui, n, cx),
            Dialog::Crop(c) => self.crop_ui(ui, c, cx),
            Dialog::Export(e) => self.export_ui(ui, e, cx),
            Dialog::Cutout(c) => self.cutout_ui(ui, c, cx),
            Dialog::Sign(s) => self.sign_ui(ui, s, cx),
        };
        if close {
            ui.again()
        } else if self.dialog.is_none() {
            self.dialog = Some(d)
        }
    }
    fn date_ui(&mut self, ui: &mut Ui) -> bool {
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = t("Date", "التاريخ");
        let (cal, lang, num, form) = (
            t("Calendar", "التقويم"),
            t("Language", "اللغة"),
            t("Numerals", "الأرقام"),
            t("Format", "الصيغة"),
        );
        let (greg, hijri) = (t("Gregorian", "ميلادي"), t("Hijri", "هجري"));
        let place = t("Place date", "وضع التاريخ");
        let mut s = self.stamp;
        let (close, (yes, no)) = ui.modal("date", 420., 452., &title, |ui, r| {
            let ar = ui.ar;
            let (top, mut c) = r.top(58.);
            ui.p.round(top, 8., ui.t.paper2);
            // Date text keeps its own direction and fonts.
            let style = TextStyle {
                family: if s.ar { "Noto Naskh Arabic" } else { "Arimo" }.into(),
                size: 20.,
                ..Default::default()
            };
            let l = draw::layout(&s.text(), &style, s.ar, None);
            ui.p.text(
                &l,
                pt(
                    top.center().x - l.width / 2.,
                    top.center().y - l.height / 2.,
                ),
                ui.t.ink,
            );
            c = c.top(12.).1;
            let day = ui.tr("Day", "اليوم").to_owned();
            let month = ui.tr("Month", "الشهر").to_owned();
            for (name, by) in [(&day, false), (&month, true)] {
                let q = row(ui, &mut c, name, 110.);
                let (a, rest) = q.start(40., ar);
                let b = rest.start(8., ar).1.start(40., ar).0;
                let (back, on) = (
                    ui.tr("Earlier", "أسبق").to_owned(),
                    ui.tr("Later", "لاحق").to_owned(),
                );
                let step = ui
                    .icon_button(("on", by), b, "plus", &format!("{name}: {on}"), false, true)
                    .clicked as i64
                    - ui.icon_button(
                        ("back", by),
                        a,
                        "minus",
                        &format!("{name}: {back}"),
                        false,
                        true,
                    )
                    .clicked as i64;
                if step != 0 && by {
                    s.month(step)
                } else {
                    s.day += step
                }
                if !by {
                    let w = ui.tr("Today", "اليوم").to_owned();
                    let b = q.end(ui.button_width(&w, ""), ar).0;
                    if ui.button(b, &w, "", false, s.day != date::today()) {
                        s.day = date::today()
                    }
                }
            }
            let q = row(ui, &mut c, &cal, 110.);
            let mut v = s.hijri as usize;
            ui.segments("cal", q, &[&greg, &hijri], &mut v);
            s.hijri = v == 1;
            let q = row(ui, &mut c, &lang, 110.);
            let mut v = s.ar as usize;
            if ui.segments("lang", q, &["English", "العربية"], &mut v) {
                s.ar = v == 1;
                s.arabic_digits = s.ar
            }
            let q = row(ui, &mut c, &num, 110.);
            let mut v = s.arabic_digits as usize;
            ui.segments("num", q, &["123", "١٢٣"], &mut v);
            s.arabic_digits = v == 1;
            let q = row(ui, &mut c, &form, 110.);
            let all: Vec<String> = (0..date::FORMATS)
                .map(|format| Stamp { format, ..s }.text())
                .collect();
            let all: Vec<&str> = all.iter().map(|s| &s[..]).collect();
            if let Some(f) = ui.select("format", q, &form, &all, s.format.min(all.len() - 1)) {
                s.format = f
            }
            foot(ui, r, &place, true)
        });
        self.stamp = s;
        if yes {
            self.act = Act::Date;
            self.sel.clear()
        }
        yes || no || close
    }
    fn note_ui(
        &mut self,
        ui: &mut Ui,
        new: &mut Option<(usize, Box<Obj>)>,
        e: &mut TextEdit,
    ) -> bool {
        let title = ui.tr("Note", "ملاحظة").to_owned();
        let ok = ui.tr("Save", "حفظ").to_owned();
        let hint = ui.tr("Write a note", "اكتب ملاحظة").to_owned();
        let enter = ui.box_focused("note")
            && ui.pressed(
                key::ENTER,
                Mods {
                    ctrl: true,
                    ..Default::default()
                },
            );
        let (close, (yes, no)) = ui.modal("note", 420., 300., &title, |ui, r| {
            ui.text_box("note", r.top(r.h - 48.).0, &title, &hint, e);
            foot(ui, r, &ok, !e.text.trim().is_empty())
        });
        let text = e.text.trim();
        if (yes || enter) && !text.is_empty() {
            match new.take() {
                Some((page, mut o)) => {
                    o.text = text.into();
                    self.add(page, vec![*o])
                }
                None => {
                    let s = text.to_owned();
                    self.edit_sel(0, |o| {
                        if o.kind == Kind::Note {
                            o.text = s.clone()
                        }
                    })
                }
            }
            return true;
        }
        close || no
    }
    fn link_ui(&mut self, ui: &mut Ui, qr: bool, e: &mut TextEdit, cx: &mut Cx) -> bool {
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = if qr {
            t("QR code", "رمز QR")
        } else {
            t("Link", "رابط")
        };
        let label = t("Web address", "عنوان الموقع");
        let ok = if qr {
            t("Place QR code", "وضع رمز QR")
        } else {
            t("Apply", "تطبيق")
        };
        let bad = t("This is not a web address.", "هذا ليس عنوان موقع.");
        let enter = ui.box_focused("url") && ui.pressed(key::ENTER, Mods::default());
        let clean = clean_url(&e.text);
        let (close, (yes, no)) = ui.modal("link", 440., 216., &title, |ui, r| {
            let (a, rest) = r.top(22.);
            ui.label(a, &label, 12.5, 400, ui.t.ink2, Align::Start);
            let (q, rest) = rest.top(36.);
            ui.text_box("url", q, &label, "example.com", e);
            if !e.text.trim().is_empty() && clean.is_none() {
                ui.label(rest.top(26.).0, &bad, 12.5, 400, ui.t.bad, Align::Start)
            }
            foot(ui, r, &ok, clean.is_some())
        });
        let kind = if qr { Kind::Qr } else { Kind::Link };
        let mine: Vec<Arc<Obj>> = self
            .selected()
            .into_iter()
            .filter(|o| o.kind == kind)
            .collect();
        // A new link area and its address are one undo step.
        let fresh = !qr && !mine.is_empty() && mine.iter().all(|o| o.url.is_empty());
        if let Some(url) = clean.filter(|_| yes || enter) {
            if qr && draw::qr(&url).is_none() {
                cx.error(
                    cx.tr(
                        "A QR code could not be made for this address.",
                        "تعذّر إنشاء رمز QR لهذا العنوان.",
                    )
                    .to_owned(),
                );
                return false;
            }
            if fresh {
                for o in &mine {
                    self.st.edit(o.id, |o| o.url = url.clone())
                }
                self.st.rev = uid()
            } else if !mine.is_empty() {
                self.edit_sel(0, |o| {
                    if o.kind == kind {
                        o.url = url.clone()
                    }
                })
            } else if qr {
                let mut o = Obj::new(Kind::Qr, rect(0., 0., 96., 96.));
                o.color = Color::BLACK;
                o.url = url;
                self.place(o, cx)
            }
            return true;
        }
        if (close || no) && fresh {
            if let Some(s) = self.hist.cancel() {
                self.st = s;
                self.st.rev = uid()
            }
            self.sel.clear()
        }
        close || no
    }
    fn numbers_ui(&mut self, ui: &mut Ui, n: &mut Numbers, cx: &mut Cx) -> bool {
        const SIZES: [f32; 4] = [9., 11., 13., 16.];
        let has = self
            .st
            .pages
            .iter()
            .any(|p| p.objs.iter().any(|o| o.tag == NUMBERS));
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = t("Page numbers", "ترقيم الصفحات");
        let ok = if has {
            t("Update numbers", "تحديث الأرقام")
        } else {
            t("Add numbers", "إضافة الأرقام")
        };
        let remove = t("Remove numbers", "إزالة الأرقام");
        let names = [
            t("Position", "الموضع"),
            t("Numerals", "الأرقام"),
            t("Format", "الصيغة"),
            t("Size", "الحجم"),
            t("Color", "اللون"),
        ];
        let hint = t(
            "Numbers are normal text, so you can move or restyle any of them afterwards.",
            "الأرقام نصوص عادية، فيمكنك نقل أي رقم أو تغيير تنسيقه بعد ذلك.",
        );
        let places = [
            t("Top left", "أعلى اليسار"),
            t("Top center", "أعلى الوسط"),
            t("Top right", "أعلى اليمين"),
            t("Bottom left", "أسفل اليسار"),
            t("Bottom center", "أسفل الوسط"),
            t("Bottom right", "أسفل اليمين"),
        ];
        let count = self.st.pages.len();
        let (close, (yes, no, gone)) = ui.modal("numbers", 460., 390., &title, |ui, r| {
            let mut c = r;
            let q = row(ui, &mut c, &names[0], 110.);
            let list: Vec<&str> = places.iter().map(|s| &s[..]).collect();
            if let Some(i) = ui.select("place", q, &names[0], &list, n.place) {
                n.place = i
            }
            let q = row(ui, &mut c, &names[1], 110.);
            let mut v = n.arabic as usize;
            ui.segments("num", q, &["123", "١٢٣"], &mut v);
            n.arabic = v == 1;
            let q = row(ui, &mut c, &names[2], 110.);
            let mut v = n.total as usize;
            let of = digits(format!("\u{2066}1 / {count}\u{2069}"), n.arabic);
            ui.segments("form", q, &[&digits(1, n.arabic), &of], &mut v);
            n.total = v == 1;
            let q = row(ui, &mut c, &names[3], 110.);
            let list = SIZES.map(|s| digits(s, ui.ar));
            let list: Vec<&str> = list.iter().map(|s| &s[..]).collect();
            ui.segments("size", q, &list, &mut n.size);
            let q = row(ui, &mut c, &names[4], 110.);
            if let Some(x) = color_box(ui, q, &names[4], n.color) {
                n.color = x
            }
            ui.paragraph(c, &hint, 12.5, ui.t.ink2);
            let (yes, no) = foot(ui, r, &ok, true);
            let mut gone = false;
            if has {
                let w = ui.button_width(&remove, "");
                gone = ui.button(
                    r.bottom_strip(34.).0.start(w, ui.ar).0,
                    &remove,
                    "",
                    false,
                    true,
                )
            }
            (yes, no, gone)
        });
        if yes || gone {
            let mut made = vec![];
            for (i, p) in self.st.pages.iter().enumerate().filter(|_| yes) {
                let mut o = Obj::new(Kind::Text, rect(0., 0., 10., 10.));
                let s = if n.total {
                    format!("{} / {count}", i + 1)
                } else {
                    (i + 1).to_string()
                };
                o.text = digits(s, n.arabic);
                o.style = TextStyle {
                    family: if n.arabic {
                        "Noto Naskh Arabic"
                    } else {
                        "Arimo"
                    }
                    .into(),
                    size: SIZES[n.size.min(3)],
                    color: n.color,
                    rtl: Some(false),
                    ..Default::default()
                };
                o.auto = true;
                o.tag = NUMBERS.into();
                draw::fit(&mut o);
                let (w, h) = p.size();
                let edge = 28f32.min(w * 0.06);
                let x = match n.place % 3 {
                    0 => edge + o.w / 2.,
                    1 => w / 2.,
                    _ => w - edge - o.w / 2.,
                };
                let y = if n.place < 3 {
                    edge + o.h / 2.
                } else {
                    h - edge - o.h / 2.
                };
                let c = apply(&invert(&p.matrix(pt(0., 0.), 1.)), pt(x, y));
                (o.x, o.y) = (c.x - o.w / 2., c.y - o.h / 2.);
                o.rot = (-p.rot as f32).rem_euclid(360.);
                made.push(o)
            }
            self.sel.clear();
            self.change(0, |s| {
                let old: Vec<u64> = s
                    .pages
                    .iter()
                    .flat_map(|p| p.objs.iter().filter(|o| o.tag == NUMBERS).map(|o| o.id))
                    .collect();
                old.into_iter().for_each(|id| s.remove(id));
                for (i, o) in made.into_iter().enumerate() {
                    if let Some(p) = s.page_mut(i) {
                        p.objs.push(Arc::new(o))
                    }
                }
            });
            if gone {
                cx.toast(
                    cx.tr(
                        "Page numbers removed. Undo brings them back.",
                        "أُزيلت أرقام الصفحات. التراجع يعيدها.",
                    )
                    .to_owned(),
                )
            }
        }
        yes || gone || no || close
    }
    fn crop_ui(&mut self, ui: &mut Ui, c: &mut Crop, cx: &mut Cx) -> bool {
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = t("Crop page", "قص الصفحة");
        let sub = t(
            "Drag the frame or its edges. What is outside is hidden in the saved file, not deleted.",
            "اسحب الإطار أو حوافه. ما يقع خارجه يُخفى في الملف المحفوظ ولا يُحذف.",
        );
        let names = [
            t("Left", "اليسار"),
            t("Top", "الأعلى"),
            t("Right", "اليمين"),
            t("Bottom", "الأسفل"),
        ];
        let unit = t("Margins in millimetres", "الهوامش بالمليمتر");
        let (fit, reset) = (
            t("Fit to content", "ملاءمة المحتوى"),
            t("Reset", "إعادة ضبط"),
        );
        let scope = [t("This page", "هذه الصفحة"), t("All pages", "كل الصفحات")];
        let ok = t("Crop", "قص");
        let none = t(
            "This page has no content to fit to.",
            "لا يوجد محتوى في هذه الصفحة لملاءمته.",
        );
        let mut full = (*self.st.pages[c.page]).clone();
        full.crop = None;
        let (w, h) = full.size();
        let old = c.m;
        let (close, (yes, no)) = ui.modal("crop", 720., 520., &title, |ui, r| {
            let ar = ui.ar;
            let (body, _) = r.top(r.h - 46.);
            let (side, view) = body.end(220f32.min(r.w * 0.45), ar);
            let view = view.end(16., ar).1;
            ui.p.round(view, 8., ui.t.desk);
            let v = view.inset(12., 12.);
            let k = (v.w / w).min(v.h / h).max(0.01);
            let page = rect(
                v.center().x - w * k / 2.,
                v.center().y - h * k / 2.,
                w * k,
                h * k,
            );
            // Draw the page as if it had no crop.
            let keep = self.st.clone();
            if let Some(p) = self.st.page_mut(c.page) {
                p.crop = None
            }
            self.draw_page(ui, c.page, page, k, true);
            self.st = keep;
            let m = &mut c.m;
            let frame = |m: &[f32; 4]| {
                rect(
                    page.x + m[0] * k,
                    page.y + m[1] * k,
                    (w - m[0] - m[2]) * k,
                    (h - m[1] - m[3]) * k,
                )
            };
            let id = ui.id("crop-view");
            let name = ui.tr("Crop frame", "إطار القص").to_owned();
            let ev = ui.canvas(id, view, &name, None);
            let p = ui.pos();
            let f = frame(m);
            // Bits: 1 left, 2 top, 4 right, 8 bottom.
            let near = |p: Point| {
                let on = |a: f32, b: f32| (a - b).abs() < 9.;
                let (inx, iny) = (
                    p.x > f.x - 9. && p.x < f.right() + 9.,
                    p.y > f.y - 9. && p.y < f.bottom() + 9.,
                );
                let mut b = 0u8;
                if iny {
                    b |= if on(p.x, f.x) {
                        1
                    } else if on(p.x, f.right()) {
                        4
                    } else {
                        0
                    }
                }
                if inx {
                    b |= if on(p.y, f.y) {
                        2
                    } else if on(p.y, f.bottom()) {
                        8
                    } else {
                        0
                    }
                }
                if b == 0 && f.contains(p) {
                    15
                } else {
                    b
                }
            };
            match ev {
                Event::Down {
                    button: Button::Left,
                    ..
                } => c.grab = Some((near(p), p, *m)).filter(|g| g.0 != 0),
                Event::Move | Event::Up { .. } => {
                    if let Some((b, from, was)) = c.grab {
                        let (dx, dy) = ((p.x - from.x) / k, (p.y - from.y) / k);
                        *m = was;
                        if b == 15 {
                            let dx = dx.clamp(-was[0], was[2]);
                            let dy = dy.clamp(-was[1], was[3]);
                            *m = [was[0] + dx, was[1] + dy, was[2] - dx, was[3] - dy]
                        } else {
                            if b & 1 != 0 {
                                m[0] = (was[0] + dx).clamp(0., (w - was[2] - 24.).max(0.))
                            }
                            if b & 4 != 0 {
                                m[2] = (was[2] - dx).clamp(0., (w - was[0] - 24.).max(0.))
                            }
                            if b & 2 != 0 {
                                m[1] = (was[1] + dy).clamp(0., (h - was[3] - 24.).max(0.))
                            }
                            if b & 8 != 0 {
                                m[3] = (was[3] - dy).clamp(0., (h - was[1] - 24.).max(0.))
                            }
                        }
                        if matches!(ev, Event::Up { .. }) {
                            c.grab = None
                        }
                    }
                }
                Event::Cancel => {
                    if let Some(g) = c.grab.take() {
                        *m = g.2
                    }
                }
                Event::Key(key) if matches!(key, key::LEFT | key::RIGHT | key::UP | key::DOWN) => {
                    let (dx, dy) = match key {
                        key::LEFT => (-MM, 0.),
                        key::RIGHT => (MM, 0.),
                        key::UP => (0., -MM),
                        _ => (0., MM),
                    };
                    let dx = f32::clamp(dx, -m[0], m[2]);
                    let dy = f32::clamp(dy, -m[1], m[3]);
                    *m = [m[0] + dx, m[1] + dy, m[2] - dx, m[3] - dy]
                }
                Event::None => {}
                ev => ui.give_back(ev),
            }
            if ui.over(view) {
                ui.cursor(match c.grab.map_or_else(|| near(p), |g| g.0) {
                    0 => Cursor::Arrow,
                    1 | 4 => Cursor::SizeWE,
                    2 | 8 => Cursor::SizeNS,
                    3 | 12 => Cursor::SizeNWSE,
                    15 => Cursor::Move,
                    _ => Cursor::SizeNESW,
                })
            }
            let f = frame(m);
            let dim = Color::BLACK.alpha(0.45);
            ui.p.fill(rect(page.x, page.y, page.w, f.y - page.y), dim);
            ui.p.fill(
                rect(page.x, f.bottom(), page.w, page.bottom() - f.bottom()),
                dim,
            );
            ui.p.fill(rect(page.x, f.y, f.x - page.x, f.h), dim);
            ui.p.fill(rect(f.right(), f.y, page.right() - f.right(), f.h), dim);
            ui.p.stroke(f, ui.t.accent, 2.);
            for (x, y) in [
                (f.x, f.y),
                (f.right(), f.y),
                (f.x, f.bottom()),
                (f.right(), f.bottom()),
            ] {
                let q = rect(x - 5., y - 5., 10., 10.);
                ui.p.round(q, 2., Color::WHITE);
                ui.p.round_stroke(q, 2., ui.t.accent, 1.5)
            }
            let mut s = side;
            let used = ui.paragraph(s, &sub, 12.5, ui.t.ink2);
            s = s.top(used + 10.).1;
            ui.label(s.top(20.).0, &unit, 12.5, 600, ui.t.ink, Align::Start);
            s = s.top(26.).1;
            for (i, name) in names.iter().enumerate() {
                let q = row(ui, &mut s, name, 80.);
                if ui.text_box(("margin", i), q, name, "0", &mut c.edit[i]) {
                    if let Some(x) = mm(&c.edit[i]) {
                        let side = if i % 2 == 0 { w } else { h };
                        c.m[i] = (x * MM).min((side - c.m[(i + 2) % 4] - 24.).max(0.))
                    }
                }
            }
            let q = s.top(32.).0;
            let half = (q.w - 8.) / 2.;
            if ui.button(q.start(half, ar).0, &fit, "", false, true) {
                match self.content(c.page) {
                    Some(b) => {
                        let b = map_rect(&full.matrix(pt(0., 0.), 1.), b);
                        c.m = [b.x - 8., b.y - 8., w - b.right() - 8., h - b.bottom() - 8.]
                            .map(|v| v.max(0.));
                        c.empty = false
                    }
                    None => c.empty = true,
                }
            }
            if ui.button(q.end(half, ar).0, &reset, "", false, c.m != [0.; 4]) {
                c.m = [0.; 4]
            }
            s = s.top(42.).1;
            ui.segments("scope", s.top(32.).0, &[&scope[0], &scope[1]], &mut c.all);
            if c.empty {
                ui.paragraph(s.top(38.).1, &none, 12.5, ui.t.warn);
            }
            foot(ui, r, &ok, true)
        });
        if c.m != old {
            for i in 0..4 {
                if !ui.box_focused(("margin", i)) {
                    c.edit[i] = TextEdit::new(trim((c.m[i] / MM * 10.).round() / 10.))
                }
            }
            ui.again()
        }
        if yes {
            let m = c.m;
            let pages: Vec<usize> = if c.all == 1 {
                (0..self.st.pages.len()).collect()
            } else {
                vec![c.page]
            };
            let areas: Vec<(usize, Option<Rect>)> = pages
                .into_iter()
                .map(|i| (i, crop_rect(&self.st.pages[i], m)))
                .collect();
            let skipped = areas.iter().filter(|a| a.1.is_none()).count();
            self.change(0, |s| {
                for (i, r) in areas {
                    if let (Some(p), Some(r)) = (s.page_mut(i), r) {
                        p.crop = (m.iter().any(|v| *v > 0.3)).then_some(r)
                    }
                }
            });
            cx.toast(
                if skipped > 0 {
                    cx.tr(
                        "Some pages are too small for these margins and were left as they are.",
                        "بعض الصفحات أصغر من هذه الهوامش فتُركت كما هي.",
                    )
                } else if c.all == 1 {
                    cx.tr(
                        "All pages cropped. Undo brings them back.",
                        "قُصَّت كل الصفحات. التراجع يعيدها.",
                    )
                } else {
                    cx.tr(
                        "Page cropped. Undo brings it back.",
                        "قُصَّت الصفحة. التراجع يعيدها.",
                    )
                }
                .to_owned(),
            )
        }
        yes || no || close
    }
    /// Area of a page that is not blank, in base space.
    fn content(&mut self, page: usize) -> Option<Rect> {
        let p = self.st.pages[page].clone();
        let objs = p.objs.iter().map(|o| o.bounds());
        let mut all: Vec<Rect> = objs.collect();
        if let Some((s, n)) = &p.src {
            let edit = write::PageEdit::of(&self.st, &p);
            let whole = rect(0., 0., p.w, p.h);
            for q in self.raster.page(s, *n, edit, 1., whole, true) {
                let (w, h) = (q.img.size().0 as usize, q.img.size().1 as usize);
                let px = q.img.pixels();
                let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
                for (i, c) in px.as_chunks::<4>().0.iter().enumerate() {
                    if c[..3].iter().any(|v| *v < 244) {
                        let (x, y) = (i % w, i / w);
                        (x0, y0) = (x0.min(x), y0.min(y));
                        (x1, y1) = (x1.max(x + 1), y1.max(y + 1))
                    }
                }
                if x0 < x1 {
                    let (kx, ky) = (q.at.w / w as f32, q.at.h / h as f32);
                    all.push(rect(
                        q.at.x + x0 as f32 * kx,
                        q.at.y + y0 as f32 * ky,
                        (x1 - x0) as f32 * kx,
                        (y1 - y0) as f32 * ky,
                    ))
                }
            }
        }
        all.into_iter().reduce(|a, b| a.union(&b))
    }
    fn export_ui(&mut self, ui: &mut Ui, e: &mut Export, cx: &mut Cx) -> bool {
        const DPI: [f32; 4] = [96., 150., 200., 300.];
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = t("Export options", "خيارات التصدير");
        let names = [
            t("Format", "الصيغة"),
            t("Pages", "الصفحات"),
            t("File size", "حجم الملف"),
            t("Resolution", "الدقة"),
        ];
        let which = [
            t("All", "الكل"),
            t("This page", "هذه الصفحة"),
            t("Range", "نطاق"),
        ];
        let hint = t("For example 1-3, 5", "مثال: 1-3، 5");
        let levels = [
            t("Original quality", "الجودة الأصلية"),
            t("Smaller", "حجم أصغر"),
            t("Smallest", "أصغر حجم"),
        ];
        let about = [
            t(
                "Nothing is changed. The largest file.",
                "لا يتغير شيء. أكبر حجم للملف.",
            ),
            t(
                "Large photos are reduced a little. Looks the same on screen.",
                "تُصغَّر الصور الكبيرة قليلًا. تبدو كما هي على الشاشة.",
            ),
            t(
                "Photos are reduced more. Good for email. Text stays sharp.",
                "تُصغَّر الصور أكثر. مناسب للبريد. يبقى النص واضحًا.",
            ),
        ];
        let flat = t(
            "Flatten notes and form fields so they cannot be edited",
            "تثبيت الملاحظات وحقول النماذج فلا يمكن تعديلها",
        );
        let bad = t(
            "Type page numbers from this document.",
            "اكتب أرقام صفحات من هذا المستند.",
        );
        let zip = t(
            "Several pictures are saved in one ZIP file.",
            "تُحفظ الصور المتعددة في ملف ZIP واحد.",
        );
        let ok = t("Export", "تصدير");
        let count = self.st.pages.len();
        let pages = match e.pages {
            0 => Some((0..count).collect()),
            1 => Some(vec![self.view.page]),
            _ => page_range(&e.range.text, count),
        };
        let (close, (yes, no)) = ui.modal("export", 480., 400., &title, |ui, r| {
            let mut c = r;
            let q = row(ui, &mut c, &names[0], 100.);
            ui.segments("format", q, &["PDF", "PNG", "JPG"], &mut e.format);
            let q = row(ui, &mut c, &names[1], 100.);
            ui.segments("pages", q, &[&which[0], &which[1], &which[2]], &mut e.pages);
            if e.pages == 2 {
                let q = row(ui, &mut c, "", 100.);
                ui.text_box("range", q, &which[2], &hint, &mut e.range);
                if pages.is_none() && !e.range.text.trim().is_empty() {
                    let (a, rest) = c.top(24.);
                    ui.label(
                        a.start(100., ui.ar).1,
                        &bad,
                        12.5,
                        400,
                        ui.t.bad,
                        Align::Start,
                    );
                    c = rest
                }
            }
            if e.format == 0 {
                let q = row(ui, &mut c, &names[2], 100.);
                ui.segments(
                    "level",
                    q,
                    &[&levels[0], &levels[1], &levels[2]],
                    &mut e.level,
                );
                let (a, rest) = c.top(40.);
                ui.paragraph(
                    a.start(100., ui.ar).1,
                    &about[e.level.min(2)],
                    12.5,
                    ui.t.ink2,
                );
                ui.checkbox(rest.top(32.).0, &flat, &mut e.flatten);
            } else {
                let q = row(ui, &mut c, &names[3], 100.);
                let list = DPI.map(|d| format!("{} dpi", digits(d, ui.ar)));
                let list: Vec<&str> = list.iter().map(|s| &s[..]).collect();
                ui.segments("dpi", q, &list, &mut e.dpi);
                if pages.as_ref().is_some_and(|p| p.len() > 1) {
                    ui.paragraph(c.start(100., ui.ar).1, &zip, 12.5, ui.t.ink2);
                }
            }
            foot(ui, r, &ok, pages.is_some())
        });
        if let (true, Some(v)) = (yes, pages) {
            let single = v.len() == 1;
            let name = if single && count > 1 {
                format!("{} {}", cx.tr("Page", "صفحة"), v[0] + 1)
            } else {
                cx.tr("Export", "تصدير").to_owned()
            };
            let (ext, job) = self.export_job(e, v, DPI[e.dpi.min(3)]);
            cx.requests.push(Request::SaveFile { name, ext, job })
        }
        yes || no || close
    }
    fn export_job(&self, e: &Export, pages: Vec<usize>, dpi: f32) -> (&'static str, SaveJob) {
        let (st, main) = (self.st.clone(), self.main.clone());
        let sizes: Vec<(f32, f32)> = pages.iter().map(|i| st.pages[*i].size()).collect();
        let numbers = pages.clone();
        let opt = write::Options {
            pages: Some(pages),
            flatten: e.flatten && e.format == 0,
            compress: match (e.format, e.level) {
                (0, 1) => Some((2000, 0.78)),
                (0, 2) => Some((1200, 0.55)),
                _ => None,
            },
        };
        if e.format == 0 {
            return (
                "pdf",
                Box::new(move || write::save(&st, main.as_ref(), &opt).map(|r| r.0)),
            );
        }
        let jpg = e.format == 2;
        let ext = if jpg { "jpg" } else { "png" };
        let one = sizes.len() == 1;
        let job = move || {
            let file = write::save(&st, main.as_ref(), &opt)?.0;
            let sheets = raster::Sheets::new(file);
            // One page at a time keeps long documents out of memory.
            let picture = |i: usize| -> Result<Vec<u8>, String> {
                let b = sheets
                    .page(i, sizes[i], dpi / 72.)
                    .ok_or("A page could not be drawn.")?;
                if jpg {
                    picture::jpeg(b.w, b.h, &b.px, 0.9)
                } else {
                    gfx().encode(b.w, b.h, &b.px, false)
                }
                .map_err(|e| e.message())
            };
            if one {
                return picture(0);
            }
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
            let stored = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (i, n) in numbers.iter().enumerate() {
                let b = picture(i)?;
                z.start_file(format!("page-{:03}.{ext}", n + 1), stored)
                    .map_err(|e| e.to_string())?;
                z.write_all(&b).map_err(|e| e.to_string())?
            }
            z.finish()
                .map(|c| c.into_inner())
                .map_err(|e| e.to_string())
        };
        (if one { ext } else { "zip" }, Box::new(job))
    }
    fn cutout_ui(&mut self, ui: &mut Ui, c: &mut Cutout, cx: &mut Cx) -> bool {
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = t("Remove background", "إزالة الخلفية");
        let strength = t("Strength", "الشدة");
        let inner = t("Also clear enclosed areas", "إزالة المساحات المغلقة أيضًا");
        let ok = t("Apply", "تطبيق");
        let busy = t("Working…", "جارٍ العمل…");
        let failed = t(
            "No plain background was found around this picture.",
            "لم نجد خلفية سادة حول هذه الصورة.",
        );
        let ready = c.result.is_some() && !c.busy;
        let (close, (yes, no)) = ui.modal("cutout", 480., 460., &title, |ui, r| {
            let (view, rest) = r.top(r.h - 142.);
            checker(ui, view);
            match &c.result {
                Some((_, Some(i), _)) => {
                    let (w, h) = i.size();
                    let v = view.inset(12., 12.);
                    let k = (v.w / w).min(v.h / h);
                    ui.p.image(
                        i,
                        rect(
                            v.center().x - w * k / 2.,
                            v.center().y - h * k / 2.,
                            w * k,
                            h * k,
                        ),
                    );
                }
                _ => {
                    let s = if c.failed { &failed } else { &busy };
                    ui.label(view, s, 13., 400, rgb(0x33302a), Align::Center)
                }
            }
            let mut s = rest.top(10.).1;
            let q = row(ui, &mut s, &strength, 90.);
            ui.slider("strength", q, &strength, &mut c.strength, (0., 1.), 0.01);
            ui.checkbox(s.top(30.).0, &inner, &mut c.inner);
            foot(ui, r, &ok, ready)
        });
        self.cut_work(c, cx);
        if yes {
            if let Some((a, ..)) = c.result.take() {
                let id = c.id;
                self.change(0, |s| s.edit(id, |o| o.asset = Some(a)))
            }
        }
        yes || no || close
    }
}
/// Text box that never shows, reads out or copies what is typed.
fn secret_box(ui: &mut Ui, r: Rect, label: &str, e: &mut TextEdit) {
    let id = ui.id("password");
    let ev = ui.canvas(id, r, label, None);
    let focused = ui.focused(id);
    let t = ui.t;
    ui.p.round(r, 6., t.raised);
    let c = if focused { t.accent } else { t.line_strong };
    ui.p.round_stroke(r, 6., c, if focused { 2. } else { 1. });
    let style = TextStyle {
        family: "Arimo".into(),
        size: 16.,
        ..Default::default()
    };
    let dots = |s: &str| "\u{2022}".repeat(s.chars().count());
    let l = draw::layout(&dots(&e.text), &style, false, None);
    let m = ui.mods();
    match ev {
        Event::None | Event::Move | Event::Up { .. } => {}
        Event::Down { .. } => e.move_to(e.text.len(), false),
        Event::Key(k) if m.ctrl && (k == b'C' as u16 || k == b'X' as u16) => {}
        ev => {
            if edit_event(e, &ev, m, &l) {
                ui.again()
            } else {
                ui.give_back(ev)
            }
        }
    }
    if ui.over(r) {
        ui.cursor(Cursor::Text)
    }
    let l = draw::layout(&dots(&e.text), &style, false, None);
    let bullet = "\u{2022}".len();
    let at = |i: usize| e.text[..i].chars().count() * bullet;
    let caret = l.caret(at(e.caret));
    let q = r.inset(10., 4.);
    let o = pt(
        q.x - (caret.x - q.w + 4.).max(0.),
        q.center().y - l.height / 2.,
    );
    let s = e.selection();
    ui.clip(q.inset(-2., 0.), |ui| {
        if focused {
            for b in l.range_rects(at(s.start)..at(s.end)) {
                ui.p.fill(b.offset(o.x, o.y), t.accent.alpha(0.28))
            }
            ui.p.fill(rect(o.x + caret.x, q.y + 5., 1.5, q.h - 10.), t.ink)
        }
        ui.p.text(&l, o, t.ink)
    })
}
/// Light squares behind transparent pictures.
pub fn checker(ui: &mut Ui, r: Rect) {
    ui.p.fill(r, Color::WHITE);
    ui.clip(r, |ui| {
        for y in 0..(r.h / 12.) as usize + 1 {
            for x in (y % 2..(r.w / 12.) as usize + 1).step_by(2) {
                ui.p.fill(
                    rect(r.x + x as f32 * 12., r.y + y as f32 * 12., 12., 12.),
                    rgb(0xe9e6df),
                )
            }
        }
    });
    ui.p.stroke(r, ui.t.line_strong, 1.)
}
#[test]
fn addresses_and_ranges() {
    assert_eq!(
        clean_url("example.com/a").as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(
        clean_url("me@example.com").as_deref(),
        Some("mailto:me@example.com")
    );
    for s in ["javascript:alert(1)", "file:///c:/x", "a b.com", "word", ""] {
        assert_eq!(clean_url(s), None)
    }
    assert_eq!(page_range("1-3، ٥", 6), Some(vec![0, 1, 2, 4]));
    assert_eq!(page_range("3-1,2", 6), Some(vec![0, 1, 2]));
    for s in ["7", "0", "x", "", "1-", "99999999999999999999"] {
        assert_eq!(page_range(s, 6), None)
    }
}
