//! Start page: open area, the four tools and recent files.
use crate::{editors, settings, shell::Do};
use std::path::PathBuf;
use warraq_ui::{edit::TextEdit, gfx::*, text::*, theme::*, ui::*};
#[derive(Default)]
pub struct Home {
    pub search: TextEdit,
    art: Option<Image>,
    menu: usize,
}
/// The caret mark, drawn in a 20 by 13 box.
pub fn mark(p: &Painter, r: Rect, c: Color, width: f32) {
    let g = pt(r.x + r.w / 2., r.y);
    let d = format!(
        "M{} {} L{} {} L{} {}",
        r.x,
        r.bottom(),
        g.x,
        g.y,
        r.right(),
        r.bottom()
    );
    p.path(&d, None, Some((c, width, Dash::Solid)));
}
pub fn date(when: u64, ar: bool) -> String {
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{FILETIME, SYSTEMTIME},
            Globalization::*,
            System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
        },
    };
    if when == 0 {
        return String::new();
    }
    let local = |s: u64| {
        let t = (s + 11_644_473_600) * 10_000_000;
        let f = FILETIME {
            dwLowDateTime: t as u32,
            dwHighDateTime: (t >> 32) as u32,
        };
        let (mut a, mut b) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            let _ = FileTimeToSystemTime(&f, &mut a);
            let _ = SystemTimeToTzSpecificLocalTime(None, &a, &mut b);
        }
        b
    };
    let (d, now) = (local(when), settings::now());
    let same = |x: SYSTEMTIME| (x.wYear, x.wMonth, x.wDay) == (d.wYear, d.wMonth, d.wDay);
    let time = digits(format!("{:02}:{:02}", d.wHour, d.wMinute), false);
    if same(local(now)) {
        return if ar {
            format!("اليوم {time}")
        } else {
            format!("Today {time}")
        };
    }
    if same(local(now.saturating_sub(86400))) {
        return if ar { "أمس" } else { "Yesterday" }.into();
    }
    let mut b = [0u16; 64];
    let n = unsafe {
        GetDateFormatEx(
            if ar { w!("ar-EG") } else { w!("en-GB") },
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&d),
            w!("d MMM yyyy"),
            Some(&mut b),
            PCWSTR::null(),
        )
    };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}
fn art(ui: &mut Ui, tool: Tool, c: Point, k: f32, img: &mut Option<Image>) {
    let color = Theme::get(tool, false).accent;
    let ink = rgb(0x17262e);
    let deg = match tool {
        Tool::Qalam => 5.,
        Tool::Daftar => -5.,
        Tool::Midad => 3.,
        _ => -3.,
    };
    let img = img.get_or_insert_with(|| {
        Image::decode(include_bytes!("../assets/alula-card.jpg"), 640)
            .unwrap_or_else(|| Image::from_bgra(1, 1, vec![200, 220, 230, 255]))
    });
    let m = then(
        scale(k, k),
        then(rotate(deg, pt(0., 0.)), translate(c.x, c.y)),
    );
    ui.p.with(m, |p| {
        let r = rect(-78., -74., 156., 148.);
        p.shadow(
            r.offset(0., 4.),
            2.,
            12.,
            Color::BLACK.alpha(if ui.t.dark { 0.35 } else { 0.1 }),
        );
        p.fill(r, rgb(0xfffdf7));
        p.stroke(r, rgb(0xe7e1d2), 1.);
        let b = r.inset(15., 14.);
        let text = |s: &str, r: Rect, f: &str, z: f32, w: u16, c: Color, a: Align| {
            let l = TextLayout::plain(
                s,
                &Style {
                    weight: w,
                    ..Style::new(f, z)
                },
                &Para {
                    width: r.w,
                    align: a,
                    ..Default::default()
                },
            );
            p.text(&l, pt(r.x, r.y + (r.h - l.height) / 2.), c)
        };
        match tool {
            Tool::Qalam => {
                text("AlUla", b.top(28.).0, SERIF, 23., 400, ink, Align::Left);
                p.image(img, rect(b.x, b.y + 32., b.w, b.w * 149. / 320.));
                text(
                    "بين جبال الحجر الرملي",
                    b.bottom_strip(24.).0,
                    UI_FONT,
                    11.,
                    400,
                    ink,
                    Align::Center,
                );
            }
            Tool::Daftar => {
                text("∑", b.top(28.).0, SERIF, 24., 400, color, Align::Left);
                let g = rect(b.x, b.y + 34., b.w, 60.);
                for i in 0..4 {
                    let y = g.y + i as f32 * 15.;
                    p.line(pt(g.x, y), pt(g.right(), y), color.alpha(0.18), 1.)
                }
                for (i, h) in [20., 42., 30., 44., 54.].into_iter().enumerate() {
                    p.fill(
                        rect(g.x + 2. + i as f32 * 25.5, g.bottom() - h, 18., h),
                        if i % 2 == 0 { color } else { color.alpha(0.5) },
                    )
                }
                p.line(
                    pt(g.x, g.bottom()),
                    pt(g.right(), g.bottom()),
                    color.alpha(0.7),
                    1.,
                );
                text(
                    "=SUM(B2:B6)",
                    b.bottom_strip(22.).0,
                    UI_FONT,
                    11.5,
                    400,
                    color,
                    Align::Center,
                );
            }
            Tool::Midad => {
                text("مداد", b.top(36.).0, NASKH, 26., 700, color, Align::Center);
                let y = b.y + 42.;
                let x = b.center().x;
                p.line(pt(b.x + 18., y), pt(x - 8., y), color.alpha(0.5), 1.);
                p.line(pt(x + 8., y), pt(b.right() - 18., y), color.alpha(0.5), 1.);
                p.path(
                    &format!("M{} {y} l4 -4 l4 4 l-4 4z", x - 4.),
                    Some(color),
                    None,
                );
                for (i, w) in [1., 0.78, 0.9, 0.72].into_iter().enumerate() {
                    let q = rect(b.right() - b.w * w, b.y + 55. + i as f32 * 12., b.w * w, 2.);
                    if i == 1 {
                        p.fill(q.inset(0., -3.), rgb(0xffe27a))
                    } else {
                        p.fill(q, color.alpha(0.3))
                    }
                }
                text(
                    "حبرٌ على ورق",
                    b.bottom_strip(20.).0,
                    NASKH,
                    12.,
                    400,
                    color,
                    Align::Center,
                );
            }
            _ => {
                text("منبر", b.top(36.).0, NASKH, 26., 700, color, Align::Center);
                p.round(rect(b.center().x - 21., b.y + 41., 42., 3.), 1.5, color);
                for (i, w) in [0.82, 0.7, 0.55].into_iter().enumerate() {
                    let y = b.y + 60. + i as f32 * 15.;
                    p.ellipse(rect(b.right() - 6., y - 3., 6., 6.), color.alpha(0.45));
                    p.fill(
                        rect(b.right() - 14. - b.w * w, y - 1., b.w * w, 2.),
                        color.alpha(0.35),
                    )
                }
                for i in 0..3 {
                    p.ellipse(
                        rect(b.center().x - 14. + i as f32 * 11., b.bottom() - 6., 6., 6.),
                        color.alpha(if i == 2 { 1. } else { 0.3 }),
                    )
                }
            }
        }
    })
}
impl Home {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        s: &settings::Settings,
        drafts: usize,
    ) -> Vec<Do> {
        let mut out = vec![];
        let t = ui.t;
        let pad = if area.w > 900. { 48. } else { 20. };
        let w = (area.w - pad * 2.).min(1080.);
        let wide = w >= 720.;
        let q = self.search.text.trim().to_lowercase();
        let list: Vec<(usize, &settings::Recent)> = s
            .recent
            .iter()
            .enumerate()
            .filter(|(_, r)| q.is_empty() || r.path.to_string_lossy().to_lowercase().contains(&q))
            .collect();
        let (pinned, rest): (Vec<_>, Vec<_>) = list.into_iter().partition(|x| x.1.pinned);
        let rows: Vec<_> = pinned.into_iter().chain(rest).collect();
        let note = if drafts > 0 { 64. } else { 0. };
        let hero = if wide { 204. } else { 320. };
        let cards = if wide { 2. * 160. + 14. } else { 4. * 172. };
        let body = if s.recent.is_empty() || rows.is_empty() {
            90.
        } else {
            rows.len() as f32 * 48. + 8.
        };
        let total = 28. + note + hero + 50. + cards + 58. + body + 40.;
        ui.p.fill(area, t.paper);
        ui.scroll("home", area, total, |ui, a| {
            let x = a.x + (a.w - w) / 2.;
            let mut y = a.y + 28.;
            if drafts > 0 {
                let r = rect(x, y, w, 48.);
                ui.p.round(r, 8., t.warn.alpha(0.12));
                ui.p.round_stroke(r, 8., t.warn.alpha(0.5), 1.);
                let (i, tr) = r.start(48., ui.ar);
                ui.p.icon("history", i, 20., t.warn);
                let label = ui.tr("Review", "مراجعة").to_owned();
                let bw = ui.button_width(&label, "");
                let (b, tr) = tr.end(bw + 10., ui.ar);
                let msg = if ui.ar {
                    match drafts {
                        1 => "بقي عمل غير محفوظ من الجلسة السابقة.".into(),
                        n => format!("بقيت أعمال غير محفوظة من الجلسة السابقة ({n})."),
                    }
                } else if drafts == 1 {
                    "Unsaved work is left from an earlier session.".into()
                } else {
                    format!("Unsaved work from {drafts} documents is left from an earlier session.")
                };
                ui.label(tr, &msg, 13.5, 500, t.ink, Align::Start);
                if ui.button(b.start(bw, ui.ar).0.inset(0., 8.), &label, "", false, true) {
                    out.push(Do::Recovery)
                }
                y += note;
            }
            // Headline and open area
            let top = rect(x, y, w, hero);
            let (txt, drop) = if wide {
                let (a, b) = top.start(w * 0.56, ui.ar);
                (a, b)
            } else {
                top.top(182.)
            };
            let z = if w > 960. { 52. } else { 40. };
            let (a1, a2) = if ui.ar {
                ("أدوات مكتبية", "للعربية والإنجليزية.")
            } else {
                ("Office tools for", "Arabic & English.")
            };
            let fam = if ui.ar { NASKH } else { SERIF };
            let line = if ui.ar { z * 1.3 } else { z * 1.12 };
            let z = if ui.ar { z * 0.9 } else { z };
            ui.styled(
                rect(txt.x, txt.y, txt.w, line),
                a1,
                &Style::new(fam, z),
                t.ink,
                Align::Start,
            );
            ui.styled(
                rect(txt.x, txt.y + line, txt.w, line),
                a2,
                &Style {
                    italic: !ui.ar,
                    ..Style::new(fam, z)
                },
                t.ink,
                Align::Start,
            );
            let lede = ui
                .tr(
                    "Edit PDFs, documents, spreadsheets and slides on your device. No account required.",
                    "حرّر ملفات PDF والمستندات وجداول البيانات والعروض على جهازك دون إنشاء حساب.",
                )
                .to_owned();
            let lw = txt.w.min(430.);
            ui.paragraph(
                rect(
                    if ui.ar { txt.right() - lw } else { txt.x },
                    txt.y + line * 2. + 12.,
                    lw,
                    60.,
                ),
                &lede,
                15.,
                t.ink2,
            );
            let d = if wide {
                drop.end(drop.w - 24., ui.ar).0.top(160.).0
            } else {
                rect(drop.x, drop.y + 6., drop.w, 130.)
            };
            ui.p.round(d, 12., t.raised.alpha(0.5));
            ui.clip(d.inset(6., 6.), |ui| {
                let mut gy = d.y + 12.;
                while gy < d.bottom() {
                    let mut gx = d.x + 12.;
                    while gx < d.right() {
                        ui.p.fill(rect(gx, gy, 1.5, 1.5), t.line);
                        gx += 16.
                    }
                    gy += 16.
                }
            });
            ui.p.round_dash(d, 12., t.line_strong, 1., Dash::Dash);
            let open = ui.tr("Open a file", "فتح ملف").to_owned();
            let bw = ui.button_width(&open, "upload") + 26.;
            let top = d.y + (d.h - 106.) / 2.;
            if ui.button(
                rect(d.center().x - bw / 2., top, bw, 46.),
                &open,
                "upload",
                true,
                true,
            ) {
                out.push(Do::Open)
            }
            let hint = ui.tr("or drop it here", "أو أفلت الملف هنا").to_owned();
            ui.label(
                rect(d.x, top + 52., d.w, 24.),
                &hint,
                13.,
                400,
                t.ink2,
                Align::Center,
            );
            ui.label(
                rect(d.x, top + 80., d.w, 22.),
                "PDF · DOCX · PPTX · XLSX · CSV · TSV",
                11.5,
                400,
                t.ink2,
                Align::Center,
            );
            y += hero;
            let h = ui.tr("Create something new", "ابدأ مستندًا جديدًا").to_owned();
            ui.label(rect(x, y + 10., w, 30.), &h, 16., 600, t.ink, Align::Start);
            y += 50.;
            let (cw, ch) = if wide { ((w - 14.) / 2., 160.) } else { (w, 160.) };
            for (i, tool) in Tool::EDITORS.into_iter().enumerate() {
                let (col, row) = if wide { (i % 2, i / 2) } else { (0, i) };
                let col = if ui.ar && wide { 1 - col } else { col };
                let r = rect(
                    x + col as f32 * (cw + 14.),
                    y + row as f32 * if wide { ch + 14. } else { ch + 12. },
                    cw,
                    ch,
                );
                if self.card(ui, r, tool) {
                    out.push(Do::New(tool))
                }
            }
            y += cards;
            let (hd, end) = (rect(x, y + 18., w, 36.), w.min(260.) * 0.95);
            let h = ui.tr("Recent files", "الملفات الأخيرة").to_owned();
            ui.label(hd, &h, 16., 600, t.ink, Align::Start);
            y += 58.;
            if !s.recent.is_empty() {
                let (l, hint) = if ui.ar {
                    ("بحث في الملفات الأخيرة", "ابحث باسم الملف أو المجلد")
                } else {
                    ("Search recent files", "Search by file or folder name")
                };
                ui.text_box("search", hd.end(end, ui.ar).0, l, hint, &mut self.search);
            }
            if rows.is_empty() {
                let m = if s.recent.is_empty() {
                    ui.tr(
                        "Files you open will be listed here. The list stays on this device.",
                        "ستظهر هنا الملفات التي تفتحها. تبقى القائمة على هذا الجهاز.",
                    )
                } else {
                    ui.tr("No matching files.", "لا توجد ملفات مطابقة.")
                }
                .to_owned();
                ui.label(rect(x, y, w, 60.), &m, 13.5, 400, t.ink2, Align::Start);
            }
            for (n, (i, r)) in rows.iter().enumerate() {
                let q = rect(x, y + n as f32 * 48., w, 46.);
                if q.bottom() < area.y || q.y > area.bottom() {
                    continue;
                }
                self.row(ui, q, *i, r, wide, &mut out);
            }
        });
        out
    }
    fn card(&mut self, ui: &mut Ui, r: Rect, tool: Tool) -> bool {
        let t = Theme {
            accent: if ui.t.accent == ui.t.accent_line {
                ui.t.accent
            } else {
                Theme::get(tool, ui.t.dark).accent
            },
            ..ui.t
        };
        let id = ui.id(("card", tool));
        let (role, desc) = editors::role(tool, ui.ar);
        let name = tool.name(ui.ar);
        let label = if ui.ar {
            format!("{name}، {role}، جديد")
        } else {
            format!("New {role} file in {name}")
        };
        let o = ui.interact(id, r, Role::Button, &label, true);
        let a = ui.anim(id, o.hovered);
        if a > 0. {
            ui.p.shadow(r.offset(0., 3. * a), 12., 14., Color::BLACK.alpha(0.1 * a))
        }
        ui.p.round(r, 12., t.raised);
        ui.p.round_stroke(r, 12., t.line.mix(t.accent, a * 0.7), 1.);
        if o.focused && ui.mem.key_nav {
            ui.p.round_stroke(r.inset(-3., -3.), 14., t.accent, 2.)
        }
        if o.hovered {
            ui.cursor(Cursor::Hand)
        }
        let (tx, pic) = r.inset(22., 16.).start((r.w - 44.) * 0.6, ui.ar);
        let (bar, nm) = tx.top(34.).0.start(14., ui.ar);
        let (bar, _) = bar.start(4., ui.ar);
        ui.p.round(rect(bar.x, bar.center().y - 7., 4., 15.), 1.5, t.accent);
        ui.label(nm, name, 23., 600, t.ink, Align::Start);
        let nw = ui.measure(name, 23., 600) + 10.;
        ui.label(
            nm.start(nw, ui.ar).1.offset(0., 3.),
            tool.name(!ui.ar),
            13.5,
            400,
            t.ink2,
            Align::Start,
        );
        ui.label(
            rect(tx.x, tx.y + 34., tx.w, 22.),
            role,
            13.,
            500,
            t.ink,
            Align::Start,
        );
        ui.paragraph(rect(tx.x, tx.y + 57., tx.w, 44.), desc, 13., t.ink2);
        let go = rect(tx.x, tx.bottom() - 21., tx.w, 22.);
        let new = ui.tr("New", "جديد").to_owned();
        ui.label(go, &new, 13., 600, t.accent, Align::Start);
        let gx = ui.measure(&new, 13., 600) + 7. + 4. * a;
        let q = go.start(gx, ui.ar).1.start(15., ui.ar).0;
        let (x0, x1, d, y) = if ui.ar {
            (q.right(), q.x, 5., q.center().y)
        } else {
            (q.x, q.right(), -5., q.center().y)
        };
        ui.p.path(
            &format!(
                "M{x0} {y} L{x1} {y} M{} {} L{x1} {y} L{} {}",
                x1 + d,
                y - 5.,
                x1 + d,
                y + 5.
            ),
            None,
            Some((t.accent, 1.6, Dash::Solid)),
        );
        if pic.w > 90. {
            let k = (pic.h / 158.).min(pic.w / 170.).min(1.);
            let c = pt(pic.center().x + if ui.ar { -8. } else { 8. }, r.center().y);
            art(ui, tool, c, k, &mut self.art);
        }
        o.clicked
    }
    fn row(
        &mut self,
        ui: &mut Ui,
        q: Rect,
        i: usize,
        r: &settings::Recent,
        wide: bool,
        out: &mut Vec<Do>,
    ) {
        let t = ui.t;
        let name = r
            .path
            .file_name()
            .unwrap_or(r.path.as_os_str())
            .to_string_lossy()
            .into_owned();
        // The pin sits above the row, so ask it first.
        let (pin, body) = q.end(44., ui.ar);
        let tip = if r.pinned {
            ui.tr("Unpin", "إلغاء التثبيت")
        } else {
            ui.tr("Pin to the top", "تثبيت في الأعلى")
        }
        .to_owned();
        let id = ui.id(("recent", &r.path));
        let hot = ui.over(q);
        if hot {
            ui.p.round(q, 8., t.paper2)
        }
        let o = ui.interact(id, body, Role::Button, &name, true);
        let folder = r
            .path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.describe(None, Some(folder.clone()));
        if o.focused && ui.mem.key_nav {
            ui.p.round_stroke(q, 8., t.accent, 2.)
        }
        let tool = editors::for_name(&name).map_or(Tool::Warraq, |k| k.0.tool);
        let (ic, rest) = body.start(48., ui.ar);
        file_icon(
            ui,
            rect(ic.center().x - 12., ic.center().y - 15., 24., 30.),
            tool,
        );
        let when = date(r.when, ui.ar);
        let (dw, rest) = rest.end(if wide { 130. } else { 0. }, ui.ar);
        ui.label(dw, &when, 12.5, 400, t.ink2, Align::End);
        let nr = rect(rest.x, rest.y + 3., rest.w, 22.);
        side(ui, nr, &shown(&name), 14., 500, t.ink);
        side(
            ui,
            rect(rest.x, rest.y + 23., rest.w, 19.),
            &folder,
            12.,
            400,
            t.ink2,
        );
        let menu = ui.id("recent menu");
        if o.clicked {
            out.push(Do::Path(r.path.clone()))
        }
        if o.right {
            self.menu = i;
            ui.open_menu_at_pointer(menu)
        }
        if (hot || r.pinned || ui.mem.key_nav)
            && ui
                .icon_button(
                    ("pin", &r.path),
                    pin.inset(6., 7.),
                    "pin",
                    &tip,
                    r.pinned,
                    true,
                )
                .clicked
        {
            out.push(Do::Pin(r.path.clone()))
        }
        if self.menu == i {
            let l = |a: &'static str, b: &'static str| if ui.ar { b } else { a };
            let items = [
                item("open", l("Open", "فتح")).icon("folder"),
                item("pin", &*tip).icon("pin"),
                item("show", l("Show in folder", "إظهار في المجلد")).icon("search"),
                separator(),
                item("forget", l("Remove from this list", "إزالة من القائمة")).icon("trash"),
            ];
            let p: PathBuf = r.path.clone();
            if let Some(c) = ui.menu(menu, &items, 200.) {
                out.push(match c.cmd.as_str() {
                    "open" => Do::Path(p),
                    "pin" => Do::Pin(p),
                    "show" => Do::Show(p),
                    _ => Do::Forget(p),
                })
            }
        }
    }
}
/// A file name for display: the extension stays in one piece after an Arabic name.
pub fn shown(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i < 14 && first_strong(name) == Some(true) => {
            format!("{}\u{2066}{}\u{2069}", &name[..i], &name[i..])
        }
        _ => name.into(),
    }
}
/// User text with its own direction, aligned to the interface side.
pub fn side(ui: &mut Ui, r: Rect, s: &str, size: f32, weight: u16, c: Color) {
    let l = ui.layout(
        s,
        &Style::ui(size, weight),
        &Para {
            width: r.w,
            align: if ui.ar { Align::Right } else { Align::Left },
            rtl: first_strong(s).unwrap_or(false),
            ellipsis: true,
            ..Default::default()
        },
    );
    ui.p.text(&l, pt(r.x, r.y + (r.h - l.height) / 2.), c)
}
pub fn file_icon(ui: &Ui, r: Rect, tool: Tool) {
    let c = Theme::get(tool, ui.t.dark).accent;
    let k = r.w / 24.;
    let d = format!(
        "M{x} {y} h{a} l{f} {f} v{b} h-{w} z",
        x = r.x,
        y = r.y,
        a = 16. * k,
        f = 8. * k,
        b = r.h - 8. * k,
        w = r.w
    );
    ui.p.path(&d, Some(ui.t.raised), Some((c, 1.4, Dash::Solid)));
    let name = match tool {
        Tool::Qalam => "pen",
        Tool::Daftar => "table",
        Tool::Midad => "alignAuto",
        Tool::Minbar => "present",
        _ => "file",
    };
    ui.p.icon(name, r.offset(0., 3. * k), 14. * k, c)
}
