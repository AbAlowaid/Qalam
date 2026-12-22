//! Signatures: drawn, typed or from a picture, and the ones kept on this device.
use crate::{
    dialogs::{checker, color_box, foot, row, Dialog},
    draw,
    editor::Qalam,
    model::*,
    picture,
};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};
use warraq_ui::{
    edit::TextEdit,
    editor::{Cx, Request},
    gfx::{gfx, scale, then, translate, Dash, Image},
    text::Align,
    theme::*,
    ui::*,
};

const LATIN: [&str; 6] = [
    "Dancing Script",
    "Great Vibes",
    "Allura",
    "Sacramento",
    "Mr Dafoe",
    "Caveat",
];
const ARABIC: [&str; 6] = [
    "Aref Ruqaa",
    "Gulzar",
    "Katibeh",
    "Mirza",
    "Rakkas",
    "Reem Kufi Ink",
];
const INKS: [u32; 3] = [0x111111, 0x1f3fbf, 0x0b2a6b];
const MOST: usize = 8;

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    obj: Obj,
    asset: Option<(Vec<u8>, bool, u32, u32)>,
}
impl Saved {
    fn new(o: &Obj) -> Saved {
        Saved {
            obj: o.clone(),
            asset: o
                .asset
                .as_ref()
                .map(|a| (a.bytes.clone(), a.jpeg, a.w, a.h)),
        }
    }
    fn obj(&self) -> Obj {
        let mut o = self.obj.clone();
        o.id = uid();
        o.kind = Kind::Sign;
        o.asset = self
            .asset
            .clone()
            .map(|(bytes, jpeg, w, h)| Arc::new(Asset { bytes, jpeg, w, h }));
        o
    }
}
fn store() -> Option<PathBuf> {
    #[cfg(test)]
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qalam-test");
    #[cfg(not(test))]
    let d = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WarraqNative");
    Some(d.join("signatures.json"))
}
fn load() -> Vec<Saved> {
    let sane = |s: &Saved| {
        let o = &s.obj;
        [o.w, o.h, o.width]
            .iter()
            .all(|v| v.is_finite() && (0. ..5000.).contains(v))
            && o.w > 0.
            && o.h > 0.
    };
    store()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Vec<Saved>>(&b).ok())
        .map(|v| v.into_iter().filter(sane).take(MOST).collect())
        .unwrap_or_default()
}
fn keep(v: &[Saved]) -> std::io::Result<()> {
    let p = store().ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?
    }
    // Written beside the old file first, so a crash cannot lose it.
    let fresh = p.with_extension("new");
    std::fs::write(&fresh, serde_json::to_vec(v)?)?;
    std::fs::rename(fresh, p)
}
pub struct Sign {
    tab: usize,
    strokes: Vec<Vec<Point>>,
    drawing: bool,
    ink: Color,
    width: f32,
    name: TextEdit,
    arabic: usize,
    font: usize,
    picture: Option<(Arc<Asset>, Option<Image>)>,
    cut: Option<(Arc<Asset>, Option<Image>)>,
    clean: bool,
    remember: bool,
    saved: Vec<(Saved, Arc<Obj>)>,
}
impl Sign {
    /// The signature as it is now, about 200 points wide.
    fn obj(&self) -> Option<Obj> {
        let mut o = Obj::new(Kind::Sign, rect(0., 0., 1., 1.));
        o.color = self.ink;
        match self.tab {
            0 => {
                if self.strokes.is_empty() {
                    return None;
                }
                o.width = self.width;
                let s: Vec<Vec<Point>> = self.strokes.iter().map(|s| simplify(s, 0.4)).collect();
                o.set_paths(&s)
            }
            1 => {
                let list = if self.arabic == 1 { ARABIC } else { LATIN };
                let (d, aspect) = draw::outline(self.name.text.trim(), list[self.font.min(5)])?;
                o.d = d;
                o.width = 0.;
                let h = 56f32.min(260. / aspect);
                (o.w, o.h) = (h * aspect, h)
            }
            _ => {
                let (a, _) = match (&self.cut, self.clean) {
                    (Some(c), true) => c,
                    _ => self.picture.as_ref()?,
                };
                let k = (220. / a.w.max(1) as f32).min(120. / a.h.max(1) as f32);
                (o.w, o.h) = (a.w as f32 * k, a.h as f32 * k);
                o.asset = Some(a.clone())
            }
        }
        Some(o)
    }
}
/// Draws a signature fitted into a box.
fn preview(ui: &Ui, o: &Arc<Obj>, r: Rect) {
    let b = o.bounds();
    let k = (r.w / b.w.max(1.)).min(r.h / b.h.max(1.)).min(2.);
    let at = pt(
        r.center().x - b.center().x * k,
        r.center().y - b.center().y * k,
    );
    let m = then(scale(k, k), translate(at.x, at.y));
    ui.p.with(m, |p| {
        draw::Ready::new(o, &mut |a| Image::decode(&a.bytes, 600)).paint(p, false)
    })
}
impl Qalam {
    pub fn sign_dialog(&mut self) {
        let saved: Vec<(Saved, Arc<Obj>)> = load()
            .into_iter()
            .map(|s| {
                let o = Arc::new(s.obj());
                (s, o)
            })
            .collect();
        self.dialog = Some(Dialog::Sign(Box::new(Sign {
            tab: 0,
            strokes: vec![],
            drawing: false,
            ink: rgb(INKS[0]),
            width: 2.5,
            name: TextEdit::default(),
            arabic: 0,
            font: 0,
            picture: None,
            cut: None,
            clean: true,
            remember: false,
            saved,
        })))
    }
    pub fn sign_picked(&mut self, bytes: &[u8], cx: &mut Cx) {
        let Some(Dialog::Sign(s)) = &mut self.dialog else {
            return;
        };
        let Some(a) = picture::load(bytes) else {
            cx.error(
                cx.tr("That image could not be read.", "تعذّرت قراءة هذه الصورة.")
                    .to_owned(),
            );
            return;
        };
        // Paper around ink is plain, so the default strength removes it and keeps the strokes.
        s.cut = picture::cut_out(&a, 0.45, true).map(|(a, _)| {
            let i = Image::decode(&a.bytes, 900);
            (Arc::new(a), i)
        });
        let i = Image::decode(&a.bytes, 900);
        s.picture = Some((Arc::new(a), i));
        s.clean = s.cut.is_some()
    }
    pub fn sign_ui(&mut self, ui: &mut Ui, s: &mut Sign, cx: &mut Cx) -> bool {
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let title = t("Add a signature", "إضافة توقيع");
        let tabs = [t("Draw", "رسم"), t("Type", "كتابة"), t("Upload", "رفع")];
        let ok = t("Place signature", "وضع التوقيع");
        let kept = t("Saved on this device", "محفوظة على هذا الجهاز");
        let remember = t("Keep on this device", "الاحتفاظ به على هذا الجهاز");
        let about = t(
            "A picture of your signature, not a digital certificate. It never leaves this device unless you share the file.",
            "صورة لتوقيعك وليست شهادة رقمية. لا تغادر هذا الجهاز إلا إذا شاركت الملف.",
        );
        let height = if s.saved.is_empty() { 480. } else { 580. };
        let mut place: Option<Obj> = None;
        let mut drop = None;
        let (close, (yes, no)) = ui.modal("sign", 560., height, &title, |ui, r| {
            let ar = ui.ar;
            let (top, rest) = r.top(34.);
            ui.segments(
                "sign-tabs",
                top,
                &[&tabs[0], &tabs[1], &tabs[2]],
                &mut s.tab,
            );
            let low = 118. + if s.saved.is_empty() { 0. } else { 100. };
            let (body, below) = rest.top(10.).1.top((rest.h - 10. - low).max(60.));
            match s.tab {
                0 => draw_tab(ui, body, s),
                1 => type_tab(ui, body, s),
                _ => {
                    let (pad, foot) = body.top(body.h - 40.);
                    checker(ui, pad);
                    let shown = match (&s.cut, s.clean) {
                        (Some(c), true) => Some(c),
                        _ => s.picture.as_ref(),
                    };
                    if let Some((_, Some(i))) = shown {
                        let (w, h) = i.size();
                        let v = pad.inset(10., 10.);
                        let k = (v.w / w).min(v.h / h);
                        ui.p.image(
                            i,
                            rect(
                                v.center().x - w * k / 2.,
                                v.center().y - h * k / 2.,
                                w * k,
                                h * k,
                            ),
                        )
                    } else {
                        let hint = ui
                            .tr("Choose an image of your signature.", "اختر صورة لتوقيعك.")
                            .to_owned();
                        ui.label(pad, &hint, 13., 400, rgb(0x33302a), Align::Center)
                    }
                    let q = foot.bottom_strip(32.).0;
                    let pick = ui.tr("Choose image", "اختيار صورة").to_owned();
                    let w = ui.button_width(&pick, "image");
                    let (b, rest) = q.start(w, ar);
                    if ui.button(b, &pick, "image", false, true) {
                        cx.requests.push(Request::PickFile {
                            tag: "signature",
                            title: pick.clone(),
                            exts: crate::editor::IMAGES.to_vec(),
                        })
                    }
                    if s.cut.is_some() {
                        let label = ui.tr("Remove background", "إزالة الخلفية").to_owned();
                        ui.checkbox(rest.start(14., ar).1, &label, &mut s.clean);
                    }
                }
            }
            let mut c = below.top(8.).1;
            if !s.saved.is_empty() {
                let (a, rest) = c.top(22.);
                ui.label(a, &kept, 12.5, 600, ui.t.ink2, Align::Start);
                let (line, rest) = rest.top(70.);
                c = rest.top(8.).1;
                let w = ((line.w + 8.) / s.saved.len().max(4) as f32 - 8.).min(130.);
                let mut x = line;
                for (i, (_, o)) in s.saved.iter().enumerate() {
                    let (q, rest) = x.start(w, ar);
                    x = rest.start(8., ar).1;
                    ui.p.round(q, 6., Color::WHITE);
                    let name = format!("{ok} {}", digits(i + 1, ar));
                    let id = ui.id(("saved", i));
                    // The remove button lies over the card, so it goes first.
                    let bin = q.end(24., ar).0.top(24.).0;
                    let over = ui.over(bin);
                    let r = ui.interact(id, q, Role::Button, &name, !over);
                    ui.p.round_stroke(
                        q,
                        6.,
                        if r.hovered || r.focused {
                            ui.t.accent
                        } else {
                            ui.t.line_strong
                        },
                        1.,
                    );
                    ui.clip(q, |ui| preview(ui, o, q.inset(8., 8.)));
                    let tip = ui
                        .tr("Remove saved signature", "حذف التوقيع المحفوظ")
                        .to_owned();
                    ui.p.round(bin.inset(2., 2.), 4., ui.t.paper);
                    if ui
                        .icon_button(("unsave", i), bin, "close", &tip, false, true)
                        .clicked
                    {
                        drop = Some(i)
                    } else if r.clicked {
                        place = Some(o.as_ref().clone())
                    }
                }
            }
            ui.checkbox(c.top(28.).0, &remember, &mut s.remember);
            ui.paragraph(c.top(28.).1.top(36.).0, &about, 12., ui.t.ink3);
            let on = match s.tab {
                0 => !s.strokes.is_empty(),
                1 => !s.name.text.trim().is_empty(),
                _ => s.picture.is_some(),
            };
            foot(ui, r, &ok, on)
        });
        if let Some(i) = drop {
            s.saved.remove(i);
            self.keep_signs(s, cx);
            ui.again()
        }
        if yes {
            match s.obj() {
                Some(o) => {
                    if s.remember {
                        s.saved.insert(0, (Saved::new(&o), Arc::new(o.clone())));
                        s.saved.truncate(MOST);
                        self.keep_signs(s, cx)
                    }
                    place = Some(o)
                }
                None => {
                    cx.error(
                        cx.tr(
                            "Could not create this signature.",
                            "تعذّر إنشاء هذا التوقيع.",
                        )
                        .to_owned(),
                    );
                    return false;
                }
            }
        }
        if let Some(mut o) = place {
            o.id = uid();
            self.place(o, cx);
            return true;
        }
        close || no
    }
    fn keep_signs(&self, s: &Sign, cx: &mut Cx) {
        let v: Vec<Saved> = s.saved.iter().map(|x| x.0.clone()).collect();
        if keep(&v).is_err() {
            cx.toast(
                cx.tr(
                    "The list of saved signatures could not be written on this device.",
                    "تعذّر حفظ قائمة التواقيع على هذا الجهاز.",
                )
                .to_owned(),
            )
        }
    }
}
fn draw_tab(ui: &mut Ui, body: Rect, s: &mut Sign) {
    let ar = ui.ar;
    let (pad, foot) = body.top(body.h - 40.);
    ui.p.round(pad, 8., Color::WHITE);
    ui.p.round_stroke(pad, 8., ui.t.line_strong, 1.);
    let y = pad.bottom() - pad.h * 0.24;
    ui.p.line(
        pt(pad.x + 24., y),
        pt(pad.right() - 24., y),
        rgb(0xcfcabf),
        1.,
    );
    let id = ui.id("sign-pad");
    let name = ui
        .tr("Signature drawing area", "مساحة رسم التوقيع")
        .to_owned();
    let ev = ui.canvas(id, pad, &name, None);
    let p = pt(
        ui.pos().x.clamp(pad.x, pad.right()) - pad.x,
        ui.pos().y.clamp(pad.y, pad.bottom()) - pad.y,
    );
    match ev {
        Event::Down {
            button: Button::Left,
            ..
        } => {
            s.strokes.push(vec![p]);
            s.drawing = true
        }
        Event::Move if s.drawing => {
            if let Some(l) = s.strokes.last_mut() {
                l.push(p)
            }
        }
        Event::Up { .. } => s.drawing = false,
        Event::Cancel if s.drawing => {
            s.strokes.pop();
            s.drawing = false
        }
        Event::None | Event::Move => {}
        ev => ui.give_back(ev),
    }
    if ui.over(pad) {
        ui.cursor(Cursor::Cross)
    }
    ui.clip(pad, |ui| {
        ui.p.with(translate(pad.x, pad.y), |c| {
            for l in &s.strokes {
                if let Ok(g) = gfx().build_path(&draw::smooth(l)) {
                    c.geometry(&g, None, Some((s.ink, s.width, Dash::Solid)))
                }
            }
        })
    });
    if s.strokes.is_empty() {
        let hint = ui.tr("Sign here", "وقّع هنا").to_owned();
        ui.label(pad, &hint, 14., 400, rgb(0x8d897f), Align::Center)
    }
    let q = foot.bottom_strip(32.).0;
    let clear = ui.tr("Clear", "مسح").to_owned();
    let w = ui.button_width(&clear, "");
    let (b, rest) = q.end(w, ar);
    if ui.button(b, &clear, "", false, !s.strokes.is_empty()) {
        s.strokes.clear()
    }
    let rest = inks(ui, rest, s);
    let label = ui.tr("Thickness", "السماكة").to_owned();
    let (a, rest) = rest.start(ui.measure(&label, 13., 400) + 12., ar);
    ui.label(a, &label, 13., 400, ui.t.ink2, Align::Start);
    ui.slider(
        "sign-width",
        rest.end(16., ar).1,
        &label,
        &mut s.width,
        (1., 7.),
        0.5,
    );
}
/// Ink choices; returns the space after them.
fn inks(ui: &mut Ui, r: Rect, s: &mut Sign) -> Rect {
    let label = ui.tr("Color", "اللون").to_owned();
    let mut x = r;
    for (i, c) in INKS.iter().enumerate() {
        let (q, rest) = x.start(32., ui.ar);
        x = rest;
        let id = ui.id(("ink", i));
        let o = ui.interact(
            id,
            q,
            Role::RadioButton,
            &format!("{label} {}", digits(i + 1, ui.ar)),
            true,
        );
        let b = rect(q.x + 5., q.center().y - 10., 20., 20.);
        ui.p.ellipse(b, rgb(*c));
        if s.ink == rgb(*c) || o.focused {
            ui.p.round_stroke(b.inset(-3., -3.), 13., ui.t.accent, 2.)
        }
        if o.clicked {
            s.ink = rgb(*c)
        }
    }
    let (q, rest) = x.start(66., ui.ar);
    if let Some(c) = color_box(ui, q, &label, s.ink) {
        s.ink = c
    }
    rest
}
fn type_tab(ui: &mut Ui, body: Rect, s: &mut Sign) {
    let ar = ui.ar;
    let mut c = body;
    let label = ui.tr("Your name", "اسمك").to_owned();
    let hint = ui.tr("Type your name", "اكتب اسمك").to_owned();
    let q = row(ui, &mut c, &label, 90.);
    if ui.text_box("sign-name", q, &label, &hint, &mut s.name) {
        // Follow the letters the user types.
        if let Some(a) = warraq_ui::text::first_strong(&s.name.text) {
            s.arabic = a as usize
        }
    }
    let letters = ui.tr("Letters", "الحروف").to_owned();
    let q = row(ui, &mut c, &letters, 90.);
    let (q, more) = q.start((q.w - 210.).max(120.), ar);
    let names = [
        ui.tr("Latin", "لاتينية").to_owned(),
        ui.tr("Arabic", "عربية").to_owned(),
    ];
    ui.segments("sign-letters", q, &[&names[0], &names[1]], &mut s.arabic);
    inks(ui, more.start(12., ar).1, s);
    let list = if s.arabic == 1 { ARABIC } else { LATIN };
    let name = if s.name.text.trim().is_empty() {
        if s.arabic == 1 {
            "الاسم"
        } else {
            "Your name"
        }
        .to_owned()
    } else {
        s.name.text.trim().to_owned()
    };
    let (w, h) = ((c.w - 16.) / 3., (c.h - 8.) / 2.);
    for (i, f) in list.iter().enumerate() {
        let (col, line) = (i % 3, i / 3);
        let col = if ar { 2 - col } else { col };
        let q = rect(
            c.x + col as f32 * (w + 8.),
            c.y + line as f32 * (h + 8.),
            w,
            h,
        );
        let id = ui.id(("sign-font", i));
        let o = ui.interact(id, q, Role::RadioButton, f, true);
        let on = s.font == i;
        ui.p.round(q, 8., Color::WHITE);
        ui.p.round_stroke(
            q,
            8.,
            if on || o.hovered || o.focused {
                ui.t.accent
            } else {
                ui.t.line_strong
            },
            if on || o.focused { 2. } else { 1. },
        );
        let style = TextStyle {
            family: (*f).into(),
            size: 30.,
            ..Default::default()
        };
        let l = draw::layout(&name, &style, s.arabic == 1, None);
        let k = ((q.w - 16.) / l.width.max(1.))
            .min((q.h - 6.) / l.height.max(1.))
            .min(1.);
        let m = then(
            scale(k, k),
            translate(
                q.center().x - l.width * k / 2.,
                q.center().y - l.height * k / 2.,
            ),
        );
        ui.clip(q, |ui| ui.p.with(m, |p| p.text(&l, pt(0., 0.), s.ink)));
        if o.clicked {
            s.font = i
        }
    }
}
