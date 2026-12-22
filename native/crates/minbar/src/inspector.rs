//! The format panel (Object, Slide, Design) and the shape, table and colour pickers.
use crate::dialogs::Dialog;
use crate::editor::*;
use crate::layouts;
use crate::model::*;
use crate::shapes::{self, SHAPES};
use std::sync::Arc;
use warraq_ui::edit::TextEdit;
use warraq_ui::editor::*;
use warraq_ui::gfx::{scale, then, translate, Dash, Gradient};
use warraq_ui::text::{Align, Style};
use warraq_ui::theme::{pt, rect, rgb, Color, Rect};
use warraq_ui::ui::*;

/// A number being typed in the panel. It keeps the objects it was meant for, so a click elsewhere
/// never applies it to something else.
pub struct Field {
    key: &'static str,
    slide: u64,
    ids: Vec<u32>,
    edit: TextEdit,
}
#[derive(Default)]
pub struct Side {
    height: [f32; 3],
    field: Option<Field>,
    alt: (u32, TextEdit),
    footer: TextEdit,
}
struct Col {
    r: Rect,
    y: f32,
    ar: bool,
}
impl Col {
    fn row(&mut self, h: f32) -> Rect {
        let q = rect(self.r.x, self.y, self.r.w, h);
        self.y += h + 8.;
        q
    }
    fn halves(&mut self, h: f32) -> (Rect, Rect) {
        let q = self.row(h);
        let w = (q.w - 10.) / 2.;
        (q.start(w, self.ar).0, q.end(w, self.ar).0)
    }
    fn section(&mut self, ui: &mut Ui, title: &str) {
        if self.y > self.r.y + 1. {
            let q = self.row(9.);
            ui.p.fill(rect(q.x, q.y + 4., q.w, ui.p.px()), ui.t.line)
        }
        let q = self.row(24.);
        ui.label(q, title, 13.5, 600, ui.t.ink, Align::Start)
    }
    /// Caption above a control.
    fn captioned(ui: &mut Ui, q: Rect, text: &str) -> Rect {
        let (a, b) = q.top(18.);
        ui.label(a, text, 12., 400, ui.t.ink2, Align::Start);
        b
    }
}
fn slot_name(i: u8, ar: bool) -> &'static str {
    let n = [
        ("Background", "الخلفية"),
        ("Text", "النص"),
        ("Surface", "سطح"),
        ("Muted text", "نص خافت"),
        ("Accent", "لون التمييز"),
        ("Accent 2", "تمييز ٢"),
        ("Accent 3", "تمييز ٣"),
        ("Accent 4", "تمييز ٤"),
        ("Accent 5", "تمييز ٥"),
        ("Accent 6", "تمييز ٦"),
        ("Link", "رابط"),
        ("Visited link", "رابط مزار"),
    ][i.min(11) as usize];
    if ar {
        n.1
    } else {
        n.0
    }
}
/// Colour popup with the theme colours first. `Some(None)` means no colour.
fn colors(
    ui: &mut Ui,
    id: Id,
    value: Option<Color>,
    none: Option<&str>,
    pal: &Palette,
    recent: &mut Vec<Color>,
) -> Option<Option<Color>> {
    if !ui.popup_open(id) {
        ui.mem.state.remove(&id);
        return None;
    }
    // Base, light, soft, deep and darkest version of each theme colour.
    const TINT: [(f32, f32); 5] = [(1., 0.), (0.2, 0.8), (0.4, 0.6), (0.75, 0.), (0.5, 0.)];
    const S: f32 = 23.;
    let rows = 5 + 4;
    let h = rows as f32 * S
        + 72.
        + if recent.is_empty() { 0. } else { S + 6. }
        + if none.is_some() { 34. } else { 0. };
    let out = ui
        .popup(id, 10. * S + 20., h, |ui, r| {
            let mut out = None;
            let mut y = r.y + 10.;
            let mut cell = |ui: &mut Ui, i: usize, y: f32, c: Color, name: &str| {
                let x = i as f32 * S;
                let x = if ui.ar {
                    r.right() - 10. - x - S
                } else {
                    r.x + 10. + x
                };
                let q = rect(x, y, S, S);
                let k = ui.id(("swatch", id, i, y.to_bits()));
                let o = ui.interact(k, q, Role::Button, name, true);
                let s = q.inset(2.5, 2.5);
                ui.p.round(s, 4., pal.color(c));
                ui.p.round_stroke(s, 4., ui.t.line_strong.alpha(0.5), 1.);
                if o.hovered || o.focused || value == Some(c) {
                    ui.p.round_stroke(q.inset(0.5, 0.5), 5., ui.t.accent, 2.)
                }
                ui.tooltip(&o, q, name);
                if o.clicked {
                    out = Some(Some(c))
                }
            };
            for (j, (m, o)) in TINT.iter().enumerate() {
                for i in 0..10u8 {
                    let mut name = slot_name(i, ui.ar).to_owned();
                    if j > 0 {
                        let tint = [
                            ("lighter 80%", "أفتح ٨٠٪"),
                            ("lighter 60%", "أفتح ٦٠٪"),
                            ("darker 25%", "أغمق ٢٥٪"),
                            ("darker 50%", "أغمق ٥٠٪"),
                        ][j - 1];
                        name += if ui.ar { "، " } else { ", " };
                        name += if ui.ar { tint.1 } else { tint.0 }
                    }
                    cell(ui, i as usize, y, slot_mod(i, *m, *o, 1.), &name)
                }
                y += S
            }
            y += 6.;
            for line in &PALETTE[..4] {
                for (i, c) in line.iter().enumerate() {
                    let c = rgb(*c);
                    cell(ui, i, y, c, &format!("#{}", c.hex()))
                }
                y += S
            }
            if !recent.is_empty() {
                y += 6.;
                for (i, c) in recent.iter().take(10).enumerate() {
                    cell(ui, i, y, *c, &format!("#{}", pal.color(*c).hex()))
                }
                y += S
            }
            y += 8.;
            let mut e = ui
                .mem
                .state
                .remove(&id)
                .and_then(|b| b.downcast::<TextEdit>().ok())
                .map_or_else(
                    || TextEdit::new(value.map_or(String::new(), |c| pal.color(c).hex())),
                    |b| *b,
                );
            let label = ui.tr("Hex color", "اللون بالترميز السداسي").to_owned();
            let row = rect(r.x + 10., y, r.w - 20., 32.);
            let (b, a) = row.end(76., ui.ar);
            let a = a.end(a.w - 8., !ui.ar).0;
            let fid = ui.id(("hex", id));
            let enter = ui.mem.focus == fid && ui.ev == Event::Key(key::ENTER);
            ui.field(fid, a, &label, "RRGGBB", &mut e, true);
            let parsed = Color::parse(&e.text);
            let ok = ui.tr("Apply", "تطبيق").to_owned();
            if ui.button(b, &ok, "", false, parsed.is_some()) || (enter && parsed.is_some()) {
                out = parsed.map(Some);
                if let Some(c) = parsed {
                    recent.retain(|x| *x != c);
                    recent.insert(0, c);
                    recent.truncate(10)
                }
            }
            ui.mem.state.insert(id, Box::new(e));
            if let Some(n) = none {
                if ui.link(rect(r.x + 10., y + 38., r.w - 20., 28.), n) {
                    out = Some(None)
                }
            }
            out
        })
        .flatten();
    if out.is_some() {
        ui.close_popup(id)
    }
    out
}
pub fn line_of(o: &Obj) -> Option<Stroke> {
    match &o.kind {
        Kind::Shape(s) => s.line,
        Kind::Picture(p) => p.line,
        Kind::Wire(w) => Some(w.line),
        _ => None,
    }
}
fn set_line(o: &mut Obj, f: impl Fn(Option<Stroke>) -> Option<Stroke>) {
    match &mut o.kind {
        Kind::Shape(s) => s.line = f(s.line),
        Kind::Picture(p) => p.line = f(p.line),
        // A line without a stroke would be invisible.
        Kind::Wire(w) => w.line = f(Some(w.line)).unwrap_or(w.line),
        _ => {}
    }
}
fn ends(f: &Fill) -> (Color, Color, f32) {
    match f {
        Fill::Solid(c) => (*c, slot(CARD), 90.),
        Fill::Gradient(g) => (
            g.stops.first().map_or(slot(BG), |s| s.1),
            g.stops.last().map_or(slot(CARD), |s| s.1),
            g.angle,
        ),
        _ => (slot(ACCENT), slot(ACCENT + 1), 90.),
    }
}
/// Changes one end or the angle but keeps middle stops of imported gradients.
fn with_end(f: &Fill, first: Option<Color>, last: Option<Color>, angle: Option<f32>) -> Fill {
    let (a, b, deg) = ends(f);
    let mut g = match f {
        Fill::Gradient(g) if g.stops.len() > 1 => g.clone(),
        _ => Gradient {
            stops: vec![(0., a), (1., b)],
            angle: deg,
        },
    };
    let n = g.stops.len();
    if let Some(c) = first {
        g.stops[0].1 = c
    }
    if let Some(c) = last {
        g.stops[n - 1].1 = c
    }
    if let Some(a) = angle {
        g.angle = a
    }
    Fill::Gradient(g)
}
fn fmt_num(v: f32) -> String {
    let v = (v * 100.).round() / 100.;
    format!("{}", if v == 0. { 0. } else { v })
}

impl Minbar {
    /// Applies a number that was typed but not confirmed.
    pub fn flush_field(&mut self) {
        let Some(f) = self.side.field.take() else {
            return;
        };
        if f.slide == self.slide().id {
            if let Some(v) = parse_num(&f.edit.text) {
                self.set_number(f.key, &f.ids, v, 0)
            }
        }
    }
    fn set_number(&mut self, key: &str, ids: &[u32], v: f32, join: u64) {
        let v = v.clamp(-20_000., 20_000.);
        let all = ids
            .iter()
            .filter_map(|i| self.slide().find(*i))
            .map(|o| o.bounds())
            .reduce(|a, b| a.union(&b));
        let Some(all) = all else { return };
        let one = ids.len() == 1;
        self.edit(join, ids, |o| {
            let min = if o.is_wire() { 0. } else { 4. };
            let r = o.r;
            if o.lock && matches!(key, "x" | "y" | "w" | "h" | "rot") {
                return;
            }
            match key {
                "x" => o.shift(v - if one { r.x } else { all.x }, 0.),
                "y" => o.shift(0., v - if one { r.y } else { all.y }),
                "w" => o.set_frame(rect(r.x, r.y, v.max(min), r.h)),
                "h" => o.set_frame(rect(r.x, r.y, r.w, v.max(min))),
                "rot" => o.rot = v.rem_euclid(360.),
                "weight" => set_line(o, |s| {
                    s.map(|s| Stroke {
                        width: v.clamp(0.25, 100.),
                        ..s
                    })
                }),
                _ => {}
            }
            if matches!(key, "x" | "y" | "w" | "h") {
                unglue(o)
            }
        })
    }
    fn number(&mut self, ui: &mut Ui, q: Rect, label: &str, key: &'static str, value: Option<f32>) {
        let q = Col::captioned(ui, q, label);
        let id = ui.id(("num", key));
        let had = self.side.field.as_ref().is_some_and(|f| f.key == key);
        let shown = value.map(fmt_num).unwrap_or_default();
        let mut e = match self.side.field.take_if(|f| f.key == key) {
            Some(f) => f.edit,
            None => TextEdit::new(shown.clone()),
        };
        let was = ui.focused(id);
        let k = match ui.ev {
            Event::Key(k) if was => k,
            _ => 0,
        };
        let ids = self.sel.clone();
        if matches!(k, key::UP | key::DOWN) {
            ui.ev = Event::None;
            let d = if ui.mods().shift { 10. } else { 1. } * if k == key::UP { 1. } else { -1. };
            if let Some(v) = parse_num(&e.text) {
                self.set_number(key, &ids, v + d, key_of(key));
                e = TextEdit::all(fmt_num(v + d));
                ui.again()
            }
        }
        if matches!(k, key::ENTER | key::ESC) {
            ui.ev = Event::None;
            if k == key::ENTER {
                if let Some(v) = parse_num(&e.text).filter(|_| e.text != shown) {
                    self.set_number(key, &ids, v, 0)
                }
            }
            self.focus_stage = true;
            ui.again();
            e = TextEdit::new(shown);
            ui.field(id, q, label, "", &mut e, true);
            return;
        }
        ui.field(id, q, label, "", &mut e, true);
        let now = ui.focused(id);
        if now && !had {
            e.select_all();
            ui.again()
        }
        let slide = self.slide().id;
        if now {
            let f = Field {
                key,
                slide,
                ids,
                edit: e,
            };
            self.side.field = Some(f)
        } else if had && e.text != shown {
            // Focus moved on with Tab or a click.
            if let Some(v) = parse_num(&e.text) {
                self.set_number(key, &ids, v, 0);
                ui.again()
            }
        }
    }
    /// Colour with a caption and a swatch. `Some(None)` clears it.
    fn color_row(
        &mut self,
        ui: &mut Ui,
        c: &mut Col,
        label: &str,
        value: Option<Color>,
        none: Option<&str>,
    ) -> Option<Option<Color>> {
        let q = c.row(30.);
        let (b, text) = q.end(58., ui.ar);
        ui.label(text, label, 13., 400, ui.t.ink, Align::Start);
        let id = ui.id(("color", label));
        let pal = self.deck.pal(self.slide()).clone();
        let o = ui.interact(id, b, Role::Button, label, true);
        let t = ui.t;
        ui.p.round(b, 6., t.raised);
        ui.p.round_stroke(
            b,
            6.,
            if o.hovered || o.focused {
                t.accent
            } else {
                t.line_strong.alpha(0.8)
            },
            if o.focused { 2. } else { 1. },
        );
        let s = b.inset(5., 5.);
        match value {
            Some(v) => {
                ui.p.round(s, 3., pal.color(v));
                ui.p.round_stroke(s, 3., t.line_strong.alpha(0.5), 1.)
            }
            None => ui.p.line(
                pt(s.x + 8., s.bottom()),
                pt(s.right() - 8., s.y),
                t.bad,
                1.6,
            ),
        }
        if o.clicked {
            ui.open_popup(id, b)
        }
        colors(ui, id, value, none, &pal, &mut self.recent)
    }
    /// Slider with its value. Every drag becomes one undo step.
    fn slide_row(
        ui: &mut Ui,
        c: &mut Col,
        label: &str,
        v: &mut f32,
        range: (f32, f32),
        step: f32,
        unit: &str,
    ) -> bool {
        let q = c.row(28.);
        let (a, rest) = q.start(86., ui.ar);
        ui.label(a, label, 13., 400, ui.t.ink, Align::Start);
        let (n, s) = rest.end(48., ui.ar);
        let ch = ui.slider(("slide", label), s, label, v, range, step);
        let text = digits(format!("{v}{unit}"), ui.ar);
        ui.label(n, &text, 12.5, 500, ui.t.ink2, Align::End);
        ch
    }
    fn gradient_rows(&mut self, ui: &mut Ui, c: &mut Col, f: &Fill) -> Option<(Fill, u64)> {
        let (a, b, mut deg) = ends(f);
        let (from, to, angle) = (
            ui.tr("From", "من").to_owned(),
            ui.tr("To", "إلى").to_owned(),
            ui.tr("Angle", "الزاوية").to_owned(),
        );
        if let Some(Some(x)) = self.color_row(ui, c, &from, Some(a), None) {
            return Some((with_end(f, Some(x), None, None), 0));
        }
        if let Some(Some(x)) = self.color_row(ui, c, &to, Some(b), None) {
            return Some((with_end(f, None, Some(x), None), 0));
        }
        Self::slide_row(ui, c, &angle, &mut deg, (0., 360.), 15., "°")
            .then(|| (with_end(f, None, None, Some(deg)), key_of("angle")))
    }
    fn run(&mut self, ui: &mut Ui, c: &str, a: &str, cx: &mut Cx) {
        self.command(c, a, cx);
        ui.again()
    }
    fn icons(
        &mut self,
        ui: &mut Ui,
        c: &mut Col,
        v: &[(&str, &str, &'static str, &str)],
        cx: &mut Cx,
    ) {
        let mut q = c.row(32.);
        for (cmd, arg, icon, tip) in v {
            let (b, rest) = q.start(32., ui.ar);
            q = rest;
            if ui
                .icon_button(("ins", *cmd, *arg), b, icon, tip, false, true)
                .clicked
            {
                self.run(ui, cmd, arg, cx)
            }
        }
    }
    pub fn side_ui(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let t = ui.t;
        ui.p.fill(r, t.paper);
        let line = r.start(1., ui.ar).0;
        ui.p.fill(line, t.line);
        let r = r.end(r.w - 1., ui.ar).0;
        if self.sel != self.auto_tab {
            if !self.sel.is_empty() && self.auto_tab.is_empty() {
                self.tab = 0
            } else if self.sel.is_empty() && self.tab == 0 {
                self.tab = 1
            }
            self.auto_tab = self.sel.clone()
        }
        let released = matches!(ui.ev, Event::Up { .. });
        let (head, body) = r.top(38.);
        let names = [
            ui.tr("Object", "العنصر"),
            ui.tr("Slide", "الشريحة"),
            ui.tr("Design", "التصميم"),
        ];
        let mut tab = self.tab;
        if ui.tabs("ins-tabs", head, &names, &mut tab) {
            self.flush_field();
            self.tab = tab;
            ui.again()
        }
        let tab = self.tab.min(2);
        let h = self.side.height[tab];
        let used = ui.scroll(("ins", tab), body, h, |ui, area| {
            let mut c = Col {
                r: area.inset(14., 12.),
                y: area.y + 12.,
                ar: ui.ar,
            };
            match tab {
                0 => self.object_panel(ui, &mut c, cx),
                1 => self.slide_panel(ui, &mut c, cx),
                _ => self.design_panel(ui, &mut c),
            }
            c.y - area.y + 12.
        });
        if (used - h).abs() > 0.5 {
            self.side.height[tab] = used;
            ui.again()
        }
        if released {
            self.hist.seal()
        }
    }
    fn object_panel(&mut self, ui: &mut Ui, c: &mut Col, cx: &mut Cx) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let sel = self.selected();
        let Some(first) = sel.first().cloned() else {
            let q = c.row(60.);
            ui.paragraph(
                q,
                l(
                    "Select an object on the slide to change its position and look.",
                    "حدد عنصراً على الشريحة لتغيير موضعه ومظهره.",
                ),
                13.,
                ui.t.ink2,
            );
            return;
        };
        let one = self.only();
        let ids = self.sel.clone();
        c.section(ui, l("Arrange", "ترتيب"));
        let b = sel
            .iter()
            .map(|o| o.bounds())
            .reduce(|a, b| a.union(&b))
            .unwrap_or(first.r);
        let (p, q) = c.halves(50.);
        let r1 = one.as_ref().map(|o| o.r);
        let turn = one.as_ref().map(|o| o.rot);
        self.number(ui, p, l("X", "س"), "x", Some(r1.map_or(b.x, |r| r.x)));
        self.number(ui, q, l("Y", "ص"), "y", Some(r1.map_or(b.y, |r| r.y)));
        let (p, q) = c.halves(50.);
        self.number(ui, p, l("Width", "العرض"), "w", r1.map(|r| r.w));
        self.number(ui, q, l("Height", "الارتفاع"), "h", r1.map(|r| r.h));
        let (p, _) = c.halves(50.);
        self.number(ui, p, l("Rotate", "تدوير"), "rot", turn);
        let mut v = vec![
            (
                "align",
                "left",
                "alignL",
                l("Align left edges", "محاذاة الحافة اليسرى"),
            ),
            (
                "align",
                "centre",
                "alignC",
                l("Align centres", "توسيط أفقي"),
            ),
            (
                "align",
                "right",
                "alignR",
                l("Align right edges", "محاذاة الحافة اليمنى"),
            ),
            ("align", "top", "alignT", l("Align tops", "محاذاة الأعلى")),
            (
                "align",
                "middle",
                "alignM",
                l("Align middles", "توسيط رأسي"),
            ),
            (
                "align",
                "bottom",
                "alignB",
                l("Align bottoms", "محاذاة الأسفل"),
            ),
        ];
        if sel.len() > 2 {
            v.push((
                "disth",
                "",
                "distH",
                l("Distribute horizontally", "توزيع أفقي"),
            ));
            v.push((
                "distv",
                "",
                "distV",
                l("Distribute vertically", "توزيع رأسي"),
            ))
        }
        self.icons(ui, c, &v, cx);
        self.icons(
            ui,
            c,
            &[
                ("front", "", "front", l("Bring to front", "إحضار إلى الأمام")),
                ("forward", "", "forward", l("Bring forward", "تقديم")),
                ("backward", "", "backward", l("Send backward", "تأخير")),
                ("back", "", "back", l("Send to back", "إرسال إلى الخلف")),
                ("fliph", "", "flipH", l("Flip horizontally", "قلب أفقي")),
                ("flipv", "", "flipV", l("Flip vertically", "قلب رأسي")),
            ],
            cx,
        );
        let mut lock = sel.iter().all(|o| o.lock);
        if ui.checkbox(
            c.row(26.),
            l("Lock position and size", "قفل الموضع والحجم"),
            &mut lock,
        ) {
            self.run(ui, "lock", "", cx)
        }
        if matches!(one.as_ref().map(|o| &o.kind), Some(Kind::Chart(_))) {
            c.section(ui, l("Chart", "المخطط"));
            if ui.button(
                c.row(32.),
                l("Edit chart data…", "تحرير بيانات المخطط…"),
                "chart",
                false,
                true,
            ) {
                self.open_chart()
            }
        }
        self.look_panel(ui, c, &sel);
        if let Some(o) = &one {
            match &o.kind {
                Kind::Shape(s) => self.text_panel(ui, c, o, s),
                Kind::Picture(p) => {
                    c.section(ui, l("Picture", "الصورة"));
                    let on = p.media.is_some();
                    let (a, b) = c.halves(32.);
                    if ui.button(a, l("Fill frame", "ملء الإطار"), "", false, on) {
                        self.run(ui, "picfit", "fill", cx)
                    }
                    if ui.button(b, l("Fit inside", "احتواء"), "", false, on) {
                        self.run(ui, "picfit", "fit", cx)
                    }
                    let (a, b) = c.halves(32.);
                    if ui.button(a, l("Original size", "الحجم الأصلي"), "", false, on) {
                        self.run(ui, "picfit", "original", cx)
                    }
                    let crop = if self.crop.is_some() {
                        l("Finish cropping", "إنهاء القص")
                    } else {
                        l("Crop", "قص")
                    };
                    if ui.button(b, crop, "crop", self.crop.is_some(), on) {
                        self.run(ui, "crop", "", cx);
                        self.focus_stage = true
                    }
                    let mut m = p.mask as usize;
                    let v = [
                        l("Square", "مربع"),
                        l("Rounded", "مدوّر"),
                        l("Oval", "بيضاوي"),
                    ];
                    if ui.segments("mask", c.row(32.), &v, &mut m) {
                        let m = [Mask::Rect, Mask::Round, Mask::Ellipse][m.min(2)];
                        self.edit_sel(0, |o| {
                            if let Kind::Picture(p) = &mut o.kind {
                                p.mask = m
                            }
                        })
                    }
                    let s = l("Replace picture…", "استبدال الصورة…");
                    if ui.button(c.row(32.), s, "image", false, true) {
                        self.run(ui, "replacepic", "", cx)
                    }
                }
                Kind::Wire(w) => {
                    c.section(ui, l("Line ends", "نهايتا الخط"));
                    let v = [l("None", "بلا"), l("Arrow", "سهم"), l("Dot", "نقطة")];
                    let (a, b) = c.halves(50.);
                    for (q, name, tip, start) in [
                        (a, l("Start", "البداية"), w.start, true),
                        (b, l("End", "النهاية"), w.end, false),
                    ] {
                        let q = Col::captioned(ui, q, name);
                        if let Some(i) = ui.select(("tip", start), q, name, &v, tip as usize) {
                            let n = [Tip::None, Tip::Arrow, Tip::Dot][i.min(2)];
                            self.edit_sel(0, |o| {
                                if let Kind::Wire(w) = &mut o.kind {
                                    *(if start { &mut w.start } else { &mut w.end }) = n
                                }
                            })
                        }
                    }
                }
                Kind::Table(tb) => self.table_panel(ui, c, tb, cx),
                _ => {}
            }
        }
        c.section(ui, l("Alternative text", "نص بديل"));
        let alt = &mut self.side.alt;
        if alt.0 != first.id || alt.1.text.trim() != first.alt {
            *alt = (first.id, TextEdit::multi(&*first.alt))
        }
        let mut e = std::mem::take(&mut alt.1);
        if ui.text_box(
            "alt",
            c.row(64.),
            l("Description for screen readers", "وصف لقارئات الشاشة"),
            l(
                "Describe this for people who cannot see it",
                "صف هذا لمن لا يستطيعون رؤيته",
            ),
            &mut e,
        ) {
            let s: String = e.text.trim().chars().take(2000).collect();
            self.edit(key_of("alt"), &ids, |o| o.alt = s.clone())
        }
        self.side.alt.1 = e;
        c.y += 4.;
        let (a, b) = c.halves(32.);
        if ui.button(a, l("Duplicate", "تكرار"), "dup", false, true) {
            self.film.focused = false;
            self.run(ui, "duplicate", "", cx)
        }
        if ui.button(b, l("Delete", "حذف"), "trash", false, true) {
            self.leave_text();
            self.film.focused = false;
            self.run(ui, "delete", "", cx)
        }
    }
    fn look_panel(&mut self, ui: &mut Ui, c: &mut Col, sel: &[Arc<Obj>]) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let shape = sel.iter().find_map(|o| match &o.kind {
            Kind::Shape(s) => Some(s.clone()),
            _ => None,
        });
        let lined = sel
            .iter()
            .find(|o| matches!(o.kind, Kind::Shape(_) | Kind::Picture(_) | Kind::Wire(_)));
        let clear = sel
            .iter()
            .find(|o| matches!(o.kind, Kind::Shape(_) | Kind::Picture(_) | Kind::Wire(_)));
        if lined.is_none() {
            return;
        }
        c.section(ui, l("Appearance", "المظهر"));
        if let Some(s) = shape {
            let mode = match s.fill {
                Fill::None => 0,
                Fill::Solid(_) => 1,
                Fill::Gradient(_) => 2,
                Fill::Picture(_) => 3,
            };
            let q = c.row(30.);
            let (b, a) = q.end(150., ar);
            let name = l("Fill", "التعبئة");
            ui.label(a, name, 13., 400, ui.t.ink, Align::Start);
            let mut v = vec![
                l("No fill", "بلا تعبئة"),
                l("Color", "لون"),
                l("Gradient", "تدرج"),
            ];
            if mode == 3 {
                v.push(l("Picture", "صورة"))
            }
            let mut set = None;
            if let Some(i) = ui.select("fill-kind", b, name, &v, mode) {
                let (a, _, _) = ends(&s.fill);
                set = match i {
                    0 => Some((Fill::None, 0)),
                    1 => Some((Fill::Solid(a), 0)),
                    2 => Some((with_end(&Fill::Solid(a), None, None, None), 0)),
                    _ => None,
                }
            } else if let Fill::Solid(v) = s.fill {
                let k = l("Fill color", "لون التعبئة");
                if let Some(Some(x)) = self.color_row(ui, c, k, Some(v), None) {
                    set = Some((Fill::Solid(x), 0))
                }
            } else if mode == 2 {
                set = self.gradient_rows(ui, c, &s.fill)
            }
            if let Some((f, k)) = set {
                self.edit_sel(k, |o| {
                    if let Kind::Shape(s) = &mut o.kind {
                        s.fill = f.clone()
                    }
                });
                ui.again()
            }
        }
        if let Some(o) = lined {
            let now = line_of(o);
            let wire = sel.iter().all(|o| o.is_wire());
            let none = (!wire).then_some(l("No outline", "بلا حد"));
            if let Some(v) = self.color_row(ui, c, l("Outline", "الحد"), now.map(|s| s.color), none)
            {
                self.edit_sel(0, |o| {
                    let wire = o.is_wire();
                    set_line(o, |s| {
                        v.map(|color| Stroke {
                            color,
                            ..s.unwrap_or(Stroke {
                                color,
                                width: if wire { 3. } else { 2. },
                                dash: Dash::Solid,
                            })
                        })
                    })
                });
                ui.again()
            }
            if let Some(s) = now {
                let (a, b) = c.halves(50.);
                self.number(ui, a, l("Weight", "السماكة"), "weight", Some(s.width));
                let name = l("Style", "النمط");
                let q = Col::captioned(ui, b, name);
                const D: [Dash; 5] = [
                    Dash::Solid,
                    Dash::Dash,
                    Dash::Dot,
                    Dash::DashDot,
                    Dash::LongDash,
                ];
                let v = [
                    l("Solid", "متصل"),
                    l("Dashed", "متقطع"),
                    l("Dotted", "منقط"),
                    l("Dash and dot", "شرطة ونقطة"),
                    l("Long dashes", "شرطات طويلة"),
                ];
                let at = D.iter().position(|d| *d == s.dash).unwrap_or(0);
                if let Some(i) = ui.select("dash", q, name, &v, at) {
                    let d = D[i.min(4)];
                    self.edit_sel(0, |o| set_line(o, |s| s.map(|s| Stroke { dash: d, ..s })))
                }
            }
        }
        if let Some(o) = clear {
            let mut v = (o.opacity * 100.).round();
            if Self::slide_row(ui, c, l("Opacity", "الشفافية"), &mut v, (5., 100.), 5., "%")
            {
                self.edit_sel(key_of("opacity"), |o| {
                    if matches!(o.kind, Kind::Shape(_) | Kind::Picture(_) | Kind::Wire(_)) {
                        o.opacity = v / 100.
                    }
                })
            }
            let mut on = sel.iter().all(|o| o.shadow);
            if ui.checkbox(c.row(26.), l("Shadow", "ظل"), &mut on) {
                self.edit_sel(0, |o| o.shadow = on)
            }
        }
    }
    fn text_panel(&mut self, ui: &mut Ui, c: &mut Col, o: &Obj, s: &Shape) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        c.section(ui, l("Text", "النص"));
        if !s.text_box && o.ph.is_none() && s.path.is_none() {
            let name = l("Shape", "الشكل");
            let q = Col::captioned(ui, c.row(50.), name);
            let mut v: Vec<&str> = SHAPES
                .iter()
                .map(|s| if ar { s.ar } else { s.en })
                .collect();
            let at = SHAPES.iter().position(|x| x.geom == &*s.geom);
            if at.is_none() {
                v.push(&s.geom)
            }
            if let Some(i) = ui.select("geom", q, name, &v, at.unwrap_or(SHAPES.len())) {
                if let Some(g) = SHAPES.get(i) {
                    self.edit_sel(0, |o| {
                        if let Kind::Shape(s) = &mut o.kind {
                            s.geom = g.geom.into();
                            s.adj = None
                        }
                    })
                }
            }
        }
        let mut v = s.body.anchor as usize;
        let names = [l("Top", "أعلى"), l("Middle", "وسط"), l("Bottom", "أسفل")];
        if ui.segments("anchor", c.row(32.), &names, &mut v) {
            let a = [Anchor::Top, Anchor::Middle, Anchor::Bottom][v.min(2)];
            self.edit_sel(0, |o| {
                if let Some(b) = o.body_mut() {
                    b.anchor = a
                }
            })
        }
        let mut on = s.body.fit == Fit::Shrink;
        if ui.checkbox(
            c.row(26.),
            l("Shrink text to fit", "تصغير النص ليناسب"),
            &mut on,
        ) {
            self.edit_sel(0, |o| {
                let free = matches!(&o.kind, Kind::Shape(s) if s.text_box);
                if let Some(b) = o.body_mut() {
                    b.fit = match on {
                        true => Fit::Shrink,
                        false if free => Fit::Grow,
                        false => Fit::None,
                    }
                }
            })
        }
    }
    fn table_panel(&mut self, ui: &mut Ui, c: &mut Col, tb: &Table, cx: &mut Cx) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        c.section(ui, l("Table", "الجدول"));
        let (mut head, mut band) = (tb.header, tb.band);
        let a = ui.checkbox(c.row(26.), l("Header row", "صف العناوين"), &mut head);
        let b = ui.checkbox(c.row(26.), l("Banded rows", "صفوف متناوبة"), &mut band);
        if a || b {
            self.edit_sel(0, |o| {
                if let Kind::Table(t) = &mut o.kind {
                    (t.header, t.band) = (head, band)
                }
            })
        }
        if let Some((i, j)) = self.typing.as_ref().and_then(|t| t.cell) {
            let now = match tb.cell_fill(i, j) {
                Fill::Solid(c) => Some(c),
                _ => None,
            };
            let (name, none) = (
                l("Cell shading", "تظليل الخلية"),
                l("No shading", "بلا تظليل"),
            );
            if let Some(v) = self.color_row(ui, c, name, now, Some(none)) {
                self.cell_fill(v);
                ui.again()
            }
        }
        for (x, y) in [
            (
                ("addrow", l("Add row", "إضافة صف")),
                ("addcol", l("Add column", "إضافة عمود")),
            ),
            (
                ("lastrow", l("Remove last row", "حذف آخر صف")),
                ("lastcol", l("Remove last column", "حذف آخر عمود")),
            ),
        ] {
            let (a, b) = c.halves(32.);
            for (q, (k, name)) in [(a, x), (b, y)] {
                let on = match k {
                    "lastrow" => tb.rows.len() > 1,
                    "lastcol" => tb.cols.len() > 1,
                    _ => true,
                };
                if ui.button(q, name, "", false, on) {
                    self.table_end(k);
                    ui.again()
                }
            }
        }
        let _ = cx;
    }
    /// Shades the cell being edited, or every cell of the selected table.
    fn cell_fill(&mut self, v: Option<Color>) {
        let at = self.typing.as_ref().and_then(|t| t.cell);
        self.edit_sel(0, |o| {
            if let Kind::Table(t) = &mut o.kind {
                for (i, r) in t.rows.iter_mut().enumerate() {
                    for (j, c) in r.cells.iter_mut().enumerate() {
                        if at.is_none_or(|a| a == (i, j)) {
                            c.fill = Some(v.map_or(Fill::None, Fill::Solid))
                        }
                    }
                }
            }
        })
    }
    fn table_end(&mut self, how: &str) {
        self.leave_text();
        self.edit_sel(0, |o| {
            let r = o.r;
            let Kind::Table(t) = &mut o.kind else { return };
            match how {
                "addrow" if t.rows.len() < MAX_ROWS => {
                    let last = &t.rows[t.rows.len() - 1];
                    let row = Row {
                        h: last.h,
                        cells: last.cells.iter().map(Cell::like).collect(),
                    };
                    t.rows.push(row)
                }
                "addcol" if t.cols.len() < MAX_COLS => {
                    t.cols.push(t.cols[t.cols.len() - 1]);
                    for r in &mut t.rows {
                        let c = r.cells[r.cells.len() - 1].like();
                        r.cells.push(c)
                    }
                }
                "lastrow" if t.rows.len() > 1 => {
                    t.rows.pop();
                }
                "lastcol" if t.cols.len() > 1 => {
                    t.cols.pop();
                }
                _ => {}
            }
            t.repair();
            let w: f32 = t.cols.iter().sum();
            // New columns grow away from the first one.
            let x = if t.rtl { r.right() - w } else { r.x };
            o.r = rect(x, r.y, w, t.height())
        })
    }
    fn slide_panel(&mut self, ui: &mut Ui, c: &mut Col, cx: &mut Cx) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        c.section(ui, l("Layout", "التخطيط"));
        let s = self.slide().clone();
        let w = (c.r.w - 16.) / 3.;
        let ph = w - 10.;
        let ph = ph * self.deck.h / self.deck.w;
        let n = self.deck.layouts.len();
        let mut chosen = None;
        for row in 0..n.div_ceil(3) {
            let q = c.row(ph + 46.);
            for i in row * 3..(row * 3 + 3).min(n) {
                let x = (i % 3) as f32 * (w + 8.);
                let x = if ar { q.right() - x - w } else { q.x + x };
                if self.layout_card(ui, i, rect(x, q.y, w, q.h), ph, i == s.layout) {
                    chosen = Some(i)
                }
            }
        }
        if let Some(i) = chosen {
            self.run(ui, "layout", &i.to_string(), cx)
        }
        c.section(ui, l("Background", "الخلفية"));
        let mode = match &s.bg {
            None => 0,
            Some(Fill::Gradient(_)) => 2,
            Some(_) => 1,
        };
        let names = [
            l("Theme", "القالب"),
            l("Color", "لون"),
            l("Gradient", "تدرج"),
        ];
        let mut m = mode;
        let mut set = None;
        if ui.segments("bg", c.row(32.), &names, &mut m) {
            set = Some((
                match m {
                    0 => None,
                    1 => Some(Fill::Solid(slot(CARD))),
                    _ => Some(with_end(&Fill::Solid(slot(BG)), None, None, None)),
                },
                0,
            ))
        } else if let Some(f) = &s.bg {
            if mode == 2 {
                set = self.gradient_rows(ui, c, f).map(|(f, k)| (Some(f), k))
            } else {
                let now = match f {
                    Fill::Solid(c) => Some(*c),
                    _ => None,
                };
                if let Some(Some(v)) = self.color_row(ui, c, l("Color", "اللون"), now, None) {
                    set = Some((Some(Fill::Solid(v)), 0))
                }
            }
            if self.deck.slides.len() > 1 {
                let k = l("Use on all slides", "استخدام في كل الشرائح");
                if ui.button(c.row(32.), k, "", false, true) {
                    let f = s.bg.clone();
                    self.edit_slides(true, 0, |x| x.bg = f.clone());
                    ui.again()
                }
            }
        }
        if let Some((f, k)) = set {
            self.edit_slides(false, k, |x| x.bg = f.clone());
            ui.again()
        }
        c.section(ui, l("Transition", "الانتقال"));
        let names = TRANS.map(|t| if ar { t.3 } else { t.2 });
        let at = TRANS.iter().position(|t| t.0 == s.trans).unwrap_or(0);
        let k = l("Transition to this slide", "الانتقال إلى هذه الشريحة");
        if let Some(i) = ui.select("trans", c.row(32.), k, &names, at) {
            self.run(ui, "trans", TRANS[i.min(5)].1, cx)
        }
        let k = l("Apply to all slides", "تطبيق على كل الشرائح");
        if ui.button(c.row(32.), k, "", false, self.deck.slides.len() > 1) {
            self.run(ui, "transall", "", cx)
        }
        let mut hide = s.hide;
        let k = l("Hide this slide in the show", "إخفاء هذه الشريحة في العرض");
        if ui.checkbox(c.row(26.), k, &mut hide) {
            self.edit_slides(false, 0, |s| s.hide = hide)
        }
    }
    fn layout_card(&mut self, ui: &mut Ui, i: usize, r: Rect, ph: f32, on: bool) -> bool {
        let lay = self.deck.layouts[i].clone();
        let name = layouts::label(&lay, ui.ar);
        let id = ui.id(("layout", i));
        let o = ui.interact(id, r, Role::RadioButton, &name, true);
        ui.describe(Some(on), None);
        let t = ui.t;
        ui.p.round(r, 7., if on { t.accent_soft } else { t.raised });
        let edge = if on || o.hovered || o.focused {
            t.accent
        } else {
            t.line
        };
        ui.p.round_stroke(r, 7., edge, if o.focused { 2. } else { 1. });
        let q = rect(r.x + 5., r.y + 5., r.w - 10., ph);
        ui.p.round(q, 3., t.paper);
        ui.p.round_stroke(q, 3., if on { t.accent } else { t.line }, 1.);
        let k = q.w / self.deck.w;
        ui.clip(q, |ui| {
            for o in lay.objs.iter().filter(|o| o.ph.is_some()) {
                let head = o.is_role(PhRole::Title);
                if o.is_role(PhRole::Footer) || o.is_role(PhRole::Number) || o.is_role(PhRole::Date)
                {
                    continue;
                }
                let c = t.ink2.alpha(if head { 0.7 } else { 0.25 });
                let b = rect(q.x + o.r.x * k, q.y + o.r.y * k, o.r.w * k, o.r.h * k);
                ui.p.fill(b.inset(0.5, 0.5), c)
            }
        });
        let text = rect(
            r.x + 3.,
            q.bottom() + 2.,
            r.w - 6.,
            r.bottom() - q.bottom() - 4.,
        );
        let c = if on { t.accent } else { t.ink };
        let p = warraq_ui::text::Para {
            width: text.w,
            wrap: true,
            rtl: ui.ar,
            align: Align::Center,
            ..Default::default()
        };
        let lt = ui.layout(&name, &Style::ui(11.5, 400), &p);
        let y = text.y + ((text.h - lt.height) / 2.).max(0.);
        ui.clip(text, |ui| ui.p.text(&lt, pt(text.x, y), c));
        o.clicked
    }
    fn design_panel(&mut self, ui: &mut Ui, c: &mut Col) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let master = self.deck.master(self.slide()).clone();
        c.section(ui, l("Theme", "القالب"));
        for row in PRESETS.chunks(2) {
            let (a, b) = c.halves(74.);
            for (q, p) in [a, b].into_iter().zip(row) {
                let pal = p.palette();
                let on = pal == master.pal;
                let name = if ar { p.ar } else { p.en };
                let id = ui.id(("theme", p.id));
                let o = ui.interact(id, q, Role::RadioButton, name, true);
                ui.describe(Some(on), None);
                let t = ui.t;
                let edge = if on || o.hovered || o.focused {
                    t.accent
                } else {
                    t.line
                };
                ui.p.round(q, 7., if on { t.accent_soft } else { t.raised });
                ui.p.round_stroke(q, 7., edge, if on || o.focused { 2. } else { 1. });
                let (pic, text) = q.inset(6., 6.).top(40.);
                let k = pal.colors;
                ui.p.round(pic, 4., k[0]);
                ui.p.round_stroke(pic, 4., k[3].alpha(0.4), 1.);
                let bar = pic.start(6., ar).0;
                ui.p.round(bar, 2., k[4]);
                let (_, inner) = pic.start(16., ar);
                let line = |w: f32, y: f32, h: f32| {
                    rect(inner.x, inner.y + y, inner.w, h)
                        .start(inner.w * w, ar)
                        .0
                };
                ui.p.round(line(0.6, 10., 6.), 2., k[1]);
                ui.p.round(line(0.4, 22., 4.), 2., k[3]);
                let mut dots = rect(inner.x + 6., inner.bottom() - 11., inner.w - 12., 7.);
                for x in [6, 5, 4] {
                    let (d, rest) = dots.end(10., ar);
                    ui.p.ellipse(rect(d.x, d.y, 7., 7.), k[x]);
                    dots = rest
                }
                ui.label(
                    text,
                    name,
                    12.5,
                    500,
                    if on { t.accent } else { t.ink },
                    Align::Center,
                );
                if o.clicked {
                    self.set_theme(p.id);
                    ui.again()
                }
            }
        }
        c.section(ui, l("Colors", "الألوان"));
        for i in [ACCENT, ACCENT + 1, ACCENT + 2, INK, BG, CARD] {
            let v = Some(master.pal.colors[i as usize]);
            if let Some(Some(x)) = self.color_row(ui, c, slot_name(i, ar), v, None) {
                self.edit_masters(0, |m| m.pal.colors[i as usize] = m.pal.color(x));
                ui.again()
            }
        }
        c.section(ui, l("Fonts", "الخطوط"));
        let fonts = self.fonts.clone();
        for (head, name) in [
            (true, l("Headings", "العناوين")),
            (false, l("Body text", "النص")),
        ] {
            let q = Col::captioned(ui, c.row(50.), name);
            let id = ui.id(("theme-font", head));
            let now = if head {
                &master.pal.head
            } else {
                &master.pal.body
            };
            if let Some(f) = ui.combo(id, q, name, now, &fonts, true) {
                let f: Arc<str> = f.trim().into();
                if !f.is_empty() {
                    self.edit_masters(0, |m| {
                        *(if head {
                            &mut m.pal.head
                        } else {
                            &mut m.pal.body
                        }) = f.clone()
                    })
                }
                ui.again()
            }
        }
        let name = l("Decoration", "الزخرفة");
        let q = Col::captioned(ui, c.row(50.), name);
        const D: [Deco; 4] = [Deco::None, Deco::Side, Deco::Top, Deco::Band];
        let v = [
            l("None", "بلا"),
            l("Side bar", "شريط جانبي"),
            l("Top bar", "شريط علوي"),
            l("Bottom band", "شريط سفلي"),
        ];
        let at = D.iter().position(|d| *d == master.deco).unwrap_or(0);
        if let Some(i) = ui.select("deco", q, name, &v, at) {
            self.edit_masters(0, |m| m.deco = D[i.min(3)])
        }
        c.section(ui, l("Slide", "الشريحة"));
        let q = Col::captioned(ui, c.row(50.), l("Slide size", "حجم الشريحة"));
        let mut at = SIZES
            .iter()
            .position(|s| (s.1 - self.deck.w).abs() < 1. && (s.2 - self.deck.h).abs() < 1.)
            .unwrap_or(3);
        if ui.segments("size", q, &SIZES.map(|s| s.0), &mut at) && at < 3 {
            self.leave_text();
            self.change(0, |m| {
                layouts::resize(&mut m.deck, SIZES[at].1, SIZES[at].2)
            });
            self.fit = true;
            ui.again()
        }
        let q = Col::captioned(ui, c.row(50.), l("Direction of the deck", "اتجاه العرض"));
        let mut d = self.deck.rtl as usize;
        let v = [
            l("Left to right", "يسار إلى يمين"),
            l("Right to left", "يمين إلى يسار"),
        ];
        if ui.segments("dir", q, &v, &mut d) {
            self.leave_text();
            self.dialog = Some(Dialog::Direction(d == 1));
            ui.again()
        }
        c.section(ui, l("Footer", "التذييل"));
        let mut f = self.deck.footer.clone();
        let mut key = 0;
        ui.checkbox(
            c.row(26.),
            l("Slide numbers", "أرقام الشرائح"),
            &mut f.numbers,
        );
        if self.side.footer.text != f.text {
            self.side.footer = TextEdit::new(&*f.text)
        }
        let k = l("Footer text", "نص التذييل");
        let q = c.row(32.);
        if ui.text_box("footer", q, k, k, &mut self.side.footer) {
            f.text = self.side.footer.text.chars().take(300).collect();
            key = key_of("footer")
        }
        ui.checkbox(
            c.row(26.),
            l("Show on the first slide", "إظهار في الشريحة الأولى"),
            &mut f.first,
        );
        if f != self.deck.footer {
            self.change(key, |m| m.deck.footer = f);
            ui.again()
        }
    }
    /// Popups opened by toolbar and menu commands. Returns the command that was chosen.
    pub fn pickers(&mut self, ui: &mut Ui, bar: Rect) -> Option<(String, String)> {
        let id = |ui: &Ui, k: &str| ui.id(("picker", k.to_owned()));
        if let Some(k) = self.popup.take() {
            let p = ui.pos();
            let a = if bar.contains(p) {
                rect(p.x - 16., bar.y + 4., 32., 32.)
            } else {
                rect(p.x.max(8.), p.y.max(8.), 0., 0.)
            };
            let i = id(ui, k);
            ui.open_popup(i, a)
        }
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let sid = id(ui, "shapes");
        let got = ui.popup(sid, 6. * 42. + 20., 4. * 42. + 20., |ui, r| {
            let mut out = None;
            for (i, s) in SHAPES.iter().enumerate() {
                let (x, y) = ((i % 6) as f32 * 42., (i / 6) as f32 * 42.);
                let x = if ar {
                    r.right() - 10. - x - 42.
                } else {
                    r.x + 10. + x
                };
                let q = rect(x, r.y + 10. + y, 42., 42.);
                let name = if ar { s.ar } else { s.en };
                let k = ui.id(("shape", s.geom));
                let o = ui.interact(k, q, Role::Button, name, true);
                if o.hovered || o.focused {
                    ui.p.round(q.inset(1., 1.), 6., ui.t.accent_soft)
                }
                let d = shapes::path(s.geom, 24., 24., None).0;
                let m = then(scale(1., 1.), translate(q.x + 9., q.y + 9.));
                let (fill, ink) = (ui.t.accent.alpha(0.14), ui.t.ink);
                ui.p.with(m, |p| p.path(&d, Some(fill), Some((ink, 1.4, Dash::Solid))));
                ui.tooltip(&o, q, name);
                if o.clicked {
                    out = Some(s.geom)
                }
            }
            out
        });
        if let Some(Some(g)) = got {
            ui.close_popup(sid);
            return Some(("shape".into(), g.into()));
        }
        let tid = id(ui, "tables");
        const N: (usize, usize) = (8, 10);
        let got = ui.popup(
            tid,
            N.1 as f32 * 22. + 20.,
            N.0 as f32 * 22. + 46.,
            |ui, r| {
                let mut out = None;
                let mut at = None;
                let mut cells = vec![];
                for i in 0..N.0 {
                    for j in 0..N.1 {
                        let x = j as f32 * 22.;
                        let x = if ar {
                            r.right() - 10. - x - 22.
                        } else {
                            r.x + 10. + x
                        };
                        let q = rect(x, r.y + 10. + i as f32 * 22., 22., 22.);
                        let name = digits(format!("{} × {}", i + 1, j + 1), ar);
                        let k = ui.id(("cell", i, j));
                        let o = ui.interact(k, q, Role::Button, &name, true);
                        if o.hovered || (o.focused && at.is_none()) {
                            at = Some((i, j))
                        }
                        if o.clicked {
                            out = Some((i + 1, j + 1))
                        }
                        cells.push((i, j, q))
                    }
                }
                for (i, j, q) in cells {
                    let on = at.is_some_and(|a| i <= a.0 && j <= a.1);
                    let q = q.inset(1.5, 1.5);
                    ui.p.round(q, 3., if on { ui.t.accent_soft } else { ui.t.raised });
                    let edge = if on {
                        ui.t.accent
                    } else {
                        ui.t.line_strong.alpha(0.7)
                    };
                    ui.p.round_stroke(q, 3., edge, 1.)
                }
                let s = match at {
                    Some((i, j)) => digits(format!("{} × {}", i + 1, j + 1), ar),
                    None => l("Choose a size", "اختر الحجم").into(),
                };
                let q = rect(r.x, r.bottom() - 32., r.w, 24.);
                ui.label(q, &s, 12.5, 500, ui.t.ink2, Align::Center);
                out
            },
        );
        if let Some(Some((r, c))) = got {
            ui.close_popup(tid);
            return Some(("table".into(), format!("{r},{c}")));
        }
        let look = self.look().map(|l| l.0);
        let pal = self.deck.pal(self.slide()).clone();
        let i = id(ui, "textcolor");
        let v = look.as_ref().and_then(|s| s.color);
        if let Some(Some(c)) = colors(ui, i, v, None, &pal, &mut self.recent) {
            return Some(("color".into(), color_arg(Some(c))));
        }
        let i = id(ui, "highlight");
        let v = look.as_ref().and_then(|s| s.highlight);
        let none = l("No highlight", "بلا تمييز");
        if let Some(c) = colors(ui, i, v, Some(none), &pal, &mut self.recent) {
            return Some(("marker".into(), color_arg(c)));
        }
        let i = id(ui, "cellfill");
        let none = l("No shading", "بلا تظليل");
        if let Some(c) = colors(ui, i, None, Some(none), &pal, &mut self.recent) {
            self.cell_fill(c);
            self.focus_stage = true;
            ui.again()
        }
        None
    }
}
