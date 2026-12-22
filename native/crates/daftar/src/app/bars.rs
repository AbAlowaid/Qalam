//! The toolbar, the sheet tabs, the status line and the menus that open from the grid.
use super::format::FORMATS;
use super::view::{family, pt_size, to_color};
use super::*;
use crate::engine::style::*;
use std::rc::Rc;
use warraq_chart::numfmt::{category, Category};
use warraq_chart::Kind;
use warraq_ui::edit::TextEdit;
use warraq_ui::gfx::{gfx, UI_FONT};
use warraq_ui::text::Align;

pub const TAB_COLORS: [(u32, &str, &str); 8] = [
    (0xBF3B24, "Red", "أحمر"),
    (0xB8620A, "Orange", "برتقالي"),
    (0xD9A400, "Yellow", "أصفر"),
    (0x1B7A53, "Green", "أخضر"),
    (0x0B7F78, "Teal", "فيروزي"),
    (0x2D5FA8, "Blue", "أزرق"),
    (0x7A3E9D, "Purple", "بنفسجي"),
    (0x5B6970, "Grey", "رمادي"),
];

impl Daftar {
    pub fn toolbar(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let ar = ui.ar;
        let st = self.style();
        let b = self.book();
        let tr = |en: &'static str, a: &'static str| if ar { a } else { en };
        let it = |cmd: &str, en: &'static str, a: &'static str, icon: &'static str| {
            item(cmd, tr(en, a)).icon(icon)
        };
        let font = if st.font.is_none() && b.font.as_deref().is_none_or(|f| f == UI_FONT) {
            tr("Default", "افتراضي").to_string()
        } else {
            family(b, &st).to_string()
        };
        let mut fonts = vec![tr("Default", "افتراضي").to_string()];
        fonts.extend(gfx().families());
        let size = pt_size(b, &st);
        let zoom = format!("{}%", (self.zoom() * 100.).round());
        let align = match st.halign {
            HAlign::Center => "alignC",
            HAlign::Right => "alignR",
            HAlign::Justify => "alignJustify",
            HAlign::Left => "alignL",
            HAlign::Auto => "alignAuto",
        };
        let valign = match st.valign {
            VAlign::Top => "vTop",
            VAlign::Middle => "vMid",
            VAlign::Bottom => "vBottom",
        };
        let g = self.sel().last();
        let merged = self.sheet().merges.iter().any(|m| m.meets(&g));
        let chart_menu = Kind::ALL
            .iter()
            .map(|k| {
                item("chart", k.name(ar))
                    .icon(k.icon())
                    .arg(format!("{k:?}"))
            })
            .collect::<Vec<_>>();
        let sub = |i: Item, sub: Vec<Item>| Item { sub, ..i };
        let items = vec![
            ToolItem::Button(
                it("undo", "Undo", "تراجع", "undo").on(self.doc.can_undo() || self.edit.is_some()),
            ),
            ToolItem::Button(it("redo", "Redo", "إعادة", "redo").on(self.doc.can_redo())),
            ToolItem::Sep,
            ToolItem::Button(it("print", "Print…", "طباعة…", "print")),
            ToolItem::Button(
                it("paintFormat", "Paint format", "نسخ التنسيق", "painter")
                    .check(self.brush.is_some()),
            ),
            ToolItem::Sep,
            ToolItem::Combo {
                cmd: "zoom".into(),
                tip: tr("Zoom", "التكبير").into(),
                value: zoom,
                width: 74.,
                options: Rc::new(
                    ["50%", "75%", "90%", "100%", "125%", "150%", "200%"]
                        .map(String::from)
                        .to_vec(),
                ),
                fonts: false,
            },
            ToolItem::Sep,
            ToolItem::Button(it("numCurrency", "Currency", "عملة", "currency")),
            ToolItem::Button(it("numPercent", "Percent", "نسبة مئوية", "percent")),
            ToolItem::Button(it(
                "decDown",
                "Decrease decimal places",
                "تقليل الخانات العشرية",
                "decDown",
            )),
            ToolItem::Button(it(
                "decUp",
                "Increase decimal places",
                "زيادة الخانات العشرية",
                "decUp",
            )),
            ToolItem::Menu(sub(item("format", "123"), self.format_items(ar))),
            ToolItem::Sep,
            ToolItem::Combo {
                cmd: "font".into(),
                tip: tr("Font", "الخط").into(),
                value: font,
                width: 128.,
                options: Rc::new(fonts),
                fonts: true,
            },
            ToolItem::Button(it(
                "fontSizeDown",
                "Decrease font size",
                "تصغير الخط",
                "minus",
            )),
            ToolItem::Combo {
                cmd: "fontSize".into(),
                tip: tr("Font size", "حجم الخط").into(),
                value: if size.fract() == 0. {
                    format!("{size:.0}")
                } else {
                    size.to_string()
                },
                width: 52.,
                options: Rc::new(
                    [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72]
                        .map(|n| n.to_string())
                        .to_vec(),
                ),
                fonts: false,
            },
            ToolItem::Button(it("fontSizeUp", "Increase font size", "تكبير الخط", "plus")),
            ToolItem::Sep,
            ToolItem::Button(it("bold", "Bold", "غامق", "bold").check(st.bold)),
            ToolItem::Button(it("italic", "Italic", "مائل", "italic").check(st.italic)),
            ToolItem::Button(
                it("underline", "Underline", "تسطير", "underline").check(st.underline > 0),
            ),
            ToolItem::Button(it("strike", "Strikethrough", "يتوسطه خط", "strike").check(st.strike)),
            ToolItem::Color {
                cmd: "textColor".into(),
                tip: tr("Text colour", "لون النص").into(),
                icon: "textColor",
                value: st.color.map(to_color),
                clearable: true,
            },
            ToolItem::Color {
                cmd: "fillColor".into(),
                tip: tr("Fill colour", "لون التعبئة").into(),
                icon: "fillBucket",
                value: st.fill.map(to_color),
                clearable: true,
            },
            ToolItem::Sep,
            ToolItem::Menu(sub(
                it("borders", "Borders", "الحدود", "borders"),
                self.border_items(ar),
            )),
            ToolItem::Menu(sub(
                it("merge", "Merge cells", "دمج الخلايا", "merge").check(merged),
                merge_items(ar),
            )),
            ToolItem::Menu(sub(
                it("align", "Horizontal alignment", "المحاذاة الأفقية", align),
                align_items(ar, st.halign),
            )),
            ToolItem::Menu(sub(
                it("valign", "Vertical alignment", "المحاذاة الرأسية", valign),
                valign_items(ar, st.valign),
            )),
            ToolItem::Button(it("wrap", "Wrap text", "التفاف النص", "wrap").check(st.wrap)),
            ToolItem::Sep,
            ToolItem::Button(it("link", "Insert link…", "إدراج رابط…", "link")),
            ToolItem::Button(it("note", "Add note…", "إضافة ملاحظة…", "note2")),
            ToolItem::Menu(sub(it("charts", "Chart", "رسم بياني", "chart"), chart_menu)),
            ToolItem::Button(
                it("filter", "Create a filter", "إنشاء تصفية", "filter")
                    .check(self.sheet().filter.is_some()),
            ),
            ToolItem::Menu(sub(
                it("functions", "Functions", "الدوال", "sigma"),
                function_items(ar),
            )),
        ];
        if let Some((cmd, arg)) = ui.toolbar("daftar-tools", r, &items) {
            self.run(&cmd, &arg, cx);
            if self.dialog.is_none() && self.edit.is_none() {
                self.refocus = true;
            }
        }
        ui.p.fill(rect(r.x, r.bottom() - ui.p.px(), r.w, ui.p.px()), ui.t.line);
    }
    pub fn format_items(&self, ar: bool) -> Vec<Item> {
        let code = self.style().code().to_string();
        let kind = category(&code);
        let mut out: Vec<Item> = FORMATS
            .iter()
            .map(|(c, en, a, _)| {
                let on = match *c {
                    "currency" => kind == Category::Currency,
                    "accounting" => kind == Category::Accounting,
                    c => c == code,
                };
                item("numFormat", if ar { *a } else { en })
                    .arg(*c)
                    .check(on)
            })
            .collect();
        out.push(separator());
        out.push(item(
            "formatCells",
            if ar {
                "تنسيق الخلايا…"
            } else {
                "Format cells…"
            },
        ));
        out
    }
    pub fn border_items(&self, ar: bool) -> Vec<Item> {
        let v = [
            ("all", "All borders", "كل الحدود"),
            ("outer", "Outside borders", "الحدود الخارجية"),
            ("inner", "Inside borders", "الحدود الداخلية"),
            ("top", "Top border", "حد علوي"),
            ("bottom", "Bottom border", "حد سفلي"),
            ("left", "Left border", "حد أيسر"),
            ("right", "Right border", "حد أيمن"),
            ("thickBottom", "Thick bottom border", "حد سفلي سميك"),
            ("double", "Double bottom border", "حد سفلي مزدوج"),
            ("none", "No borders", "بلا حدود"),
        ];
        let mut out: Vec<Item> = v
            .iter()
            .map(|(k, en, a)| {
                item("borders", if ar { *a } else { en })
                    .arg(*k)
                    .icon(if *k == "none" { "clearFmt" } else { "border" })
            })
            .collect();
        out.push(separator());
        out.push(
            item(
                "formatCells",
                if ar {
                    "المزيد من الحدود…"
                } else {
                    "More borders…"
                },
            )
            .arg("borders"),
        );
        out
    }

    pub fn footer(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let t = ui.t;
        ui.p.fill(r, t.paper);
        ui.p.fill(rect(r.x, r.y, r.w, ui.p.px()), t.line);
        let (zoom, rest) = r.end(210., ui.ar);
        let mut z = self.zoom();
        if ui.zoom_control(zoom, &mut z, (0.25, 4.)) {
            self.set_zoom(z, None);
        }
        // What is selected, in a few words. A press opens the rest.
        let s = self.stats();
        let n = |v: f64| {
            let v = (v * 100.).round() / 100.;
            warraq_chart::numfmt::number_text(
                v,
                if v.fract() == 0. { "#,##0" } else { "#,##0.##" },
                &warraq_chart::numfmt::Options {
                    arabic_digits: ui.ar,
                    ..Default::default()
                },
            )
            .text
        };
        let text = match s {
            _ if s.nums > 1 => format!(
                "{}: {}   {}: {}   {}: {}",
                ui.tr("Sum", "المجموع"),
                n(s.sum),
                ui.tr("Average", "المتوسط"),
                n(s.sum / s.nums as f64),
                ui.tr("Count", "العدد"),
                n(s.count as f64)
            ),
            _ if s.count > 1 => format!("{}: {}", ui.tr("Count", "العدد"), n(s.count as f64)),
            _ => String::new(),
        };
        let mut rest = rest;
        if !text.is_empty() && rest.w > 420. {
            let w = (ui.measure(&text, 12.5, 400) + 20.).min(rest.w - 260.);
            let (a, b) = rest.end(w, ui.ar);
            rest = b;
            let id = ui.id("stats");
            let q = ui.interact(id, a.inset(0., 3.), Role::Button, &text, true);
            if q.hovered {
                ui.p.round(a.inset(0., 3.), 6., t.paper3);
                ui.cursor(Cursor::Hand);
            }
            ui.label(a.inset(8., 0.), &text, 12.5, 400, t.ink2, Align::End);
            if q.clicked {
                self.menu = Some(Menu::Stats);
                let id = ui.id("grid-menu");
                ui.open_popup(id, a);
            }
        }
        let (add, rest) = rest.start(40., ui.ar);
        let tip = ui.tr("Add sheet", "إضافة ورقة").to_string();
        if ui
            .icon_button("add-sheet", add.inset(4., 1.), "plus", &tip, false, true)
            .clicked
        {
            self.run("addSheet", "", cx);
        }
        let (list, rest) = rest.start(38., ui.ar);
        let tip = ui.tr("All sheets", "كل الأوراق").to_string();
        if ui
            .icon_button("all-sheets", list.inset(3., 1.), "menu", &tip, false, true)
            .clicked
        {
            self.menu = Some(Menu::Sheets);
            let id = ui.id("grid-menu");
            ui.open_popup(id, list);
        }
        self.tabs(ui, rest, cx);
    }
    fn tabs(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let t = ui.t;
        let sheets: Vec<(usize, u32, Arc<str>, Option<u32>)> = self
            .book()
            .sheets
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.hidden)
            .map(|(i, s)| (i, s.id, s.name.clone(), s.tab))
            .collect();
        let width = |ui: &Ui, n: &str| (ui.measure(n, 13., 600) + 46.).clamp(64., 220.);
        let total: f32 = sheets.iter().map(|s| width(ui, &s.2)).sum();
        self.sheet_scroll = self.sheet_scroll.clamp(0., (total - r.w).max(0.));
        if let (true, Event::Wheel { dx, dy }) = (ui.over(r), &ui.ev) {
            self.sheet_scroll = (self.sheet_scroll - dx - dy).clamp(0., (total - r.w).max(0.));
            ui.ev = Event::None;
        }
        let active = self.i();
        let mut a = -self.sheet_scroll;
        let mut spans = vec![];
        ui.clip(r, |ui| {
            for (i, sid, name, color) in &sheets {
                let w = width(ui, name);
                let lift = self.tab_drag.filter(|d| d.0 == *sid).map_or(0., |d| d.1);
                let x = if ui.ar { r.right() - a - w } else { r.x + a } + lift;
                let q = rect(x, r.y + 1., w, r.h - 1.);
                spans.push((*i, *sid, a, w));
                a += w;
                if self.rename.as_ref().is_some_and(|n| n.0 == *sid) {
                    self.rename_field(ui, q, *i, cx);
                    continue;
                }
                let on = *i == active;
                let id = ui.id(("tab", sid));
                let o = ui.interact(id, q, Role::Tab, name, true);
                ui.describe(Some(on), None);
                if on || o.hovered {
                    ui.p.fill(q, if on { t.accent_soft } else { t.paper3 });
                }
                if let Some(c) = color {
                    ui.p.fill(rect(q.x, q.bottom() - 6., q.w, 3.), to_color(*c));
                }
                if on {
                    ui.p.fill(rect(q.x, q.bottom() - 3., q.w, 3.), t.accent);
                }
                let (drop, label) = q.end(26., ui.ar);
                ui.label(
                    label.inset(8., 0.),
                    name,
                    13.,
                    if on { 600 } else { 400 },
                    if on { t.accent } else { t.ink2 },
                    Align::Center,
                );
                if on || o.hovered {
                    ui.p.icon("chevD", drop, 12., if on { t.accent } else { t.ink3 });
                }
                if o.held {
                    let d = ui.pos().x - ui.press_pos().x;
                    if d.abs() > 6. || self.tab_drag.is_some() {
                        self.tab_drag = Some((*sid, d));
                        ui.cursor(Cursor::Move);
                    }
                }
                if o.right || (o.clicked && self.tab_drag.is_none() && drop.contains(ui.pos())) {
                    if self.edit.is_none() || self.commit(cx) {
                        self.go_sheet(*i);
                    }
                    self.menu = Some(Menu::Sheet(*sid));
                    let id = ui.id("grid-menu");
                    ui.open_popup(id, q);
                } else if o.double && self.edit.is_none() {
                    self.rename = Some((*sid, TextEdit::all(name.to_string())));
                } else if o.clicked && self.tab_drag.is_none() && !on {
                    // An open formula stays open, so cells of other sheets can be chosen for it.
                    let formula = self
                        .edit
                        .as_ref()
                        .is_some_and(|e| e.is_formula() || e.text.text == "=");
                    if formula || self.commit(cx) {
                        self.go_sheet(*i);
                        ui.again();
                    }
                }
            }
        });
        if let Some((sid, d)) = self.tab_drag {
            if ui.mem.active_press().is_none() {
                self.tab_drag = None;
                self.drop_tab(sid, if ui.ar { -d } else { d }, &spans);
            }
        }
    }
    fn drop_tab(&mut self, sid: u32, d: f32, spans: &[(usize, u32, f32, f32)]) {
        let Some(k) = spans.iter().position(|s| s.1 == sid) else {
            return;
        };
        let mid = spans[k].2 + spans[k].3 / 2. + d;
        let to = spans
            .iter()
            .filter(|s| s.1 != sid && s.2 + s.3 / 2. < mid)
            .count();
        if to != k {
            // The place is counted among visible sheets.
            let target = spans[to].0;
            self.move_sheet(spans[k].0, target);
        }
    }
    pub fn move_sheet(&mut self, from: usize, to: usize) {
        self.doc.edit(|b| {
            let s = b.sheets.remove(from);
            b.sheets.insert(to, s);
            b.active = to;
        });
    }
    fn rename_field(&mut self, ui: &mut Ui, r: Rect, i: usize, cx: &mut Cx) {
        let Some((sid, mut e)) = self.rename.take() else {
            return;
        };
        let id = ui.id(("rename", sid));
        let fresh = ui.mem.state.insert(id, Box::new(())).is_none();
        if fresh {
            ui.focus(id);
        }
        let label = ui.tr("Sheet name", "اسم الورقة").to_string();
        ui.field(id, r.inset(2., 2.), &label, "", &mut e, true);
        let done = !fresh && (!ui.focused(id) || ui.pressed(key::ENTER, Mods::default()));
        if ui.pressed(key::ESC, Mods::default()) {
            ui.mem.state.remove(&id);
            self.refocus = true;
            return;
        }
        if !done {
            self.rename = Some((sid, e));
            return;
        }
        ui.mem.state.remove(&id);
        self.refocus = true;
        let name = e.text.trim().to_string();
        if name.is_empty() || *self.book().sheets[i].name == *name {
            return;
        }
        match self.book().check_name(Some(i), &name) {
            Ok(()) => self.doc.edit(|b| b.rename_sheet(i, &name)),
            Err(m) => cx.toast(m[ui.ar as usize]),
        }
    }

    /// Menus opened from the grid, the tabs and the status line.
    pub fn popups(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let id = ui.id("grid-menu");
        self.filter_popup(ui);
        let Some(m) = self.menu else { return };
        if !ui.popup_open(id) {
            self.menu = None;
            return;
        }
        let items = self.menu_items(m, ui.ar);
        if let Some(i) = ui.menu(
            id,
            &items,
            if matches!(m, Menu::List) { 140. } else { 220. },
        ) {
            self.menu = None;
            match m {
                Menu::List => self.choose(&i.arg, cx),
                Menu::Stats => {
                    warraq_ui::clipboard::set_text(&i.arg);
                    cx.toast(ui.tr("Copied", "نُسخ"));
                }
                Menu::Names if i.cmd == "goto" => _ = self.go_to(&i.arg, cx),
                _ => _ = self.run(&i.cmd, &i.arg, cx),
            }
            if self.dialog.is_none() && self.rename.is_none() && self.edit.is_none() {
                self.refocus = true;
            }
            ui.again();
        }
    }
    fn choose(&mut self, v: &str, cx: &mut Cx) {
        self.begin(Some(v), true);
        self.commit(cx);
    }
    fn menu_items(&mut self, m: Menu, ar: bool) -> Vec<Item> {
        let tr = |en: &'static str, a: &'static str| if ar { a } else { en };
        let it = |c: &str, en: &'static str, a: &'static str| item(c, tr(en, a));
        match m {
            Menu::List => self
                .list_values()
                .into_iter()
                .take(200)
                .map(|v| item("choose", v.clone()).arg(v))
                .collect(),
            Menu::Names => {
                let mut v: Vec<Item> = self
                    .book()
                    .names
                    .values()
                    .map(|n| item("goto", n.name.to_string()).arg(n.name.to_string()))
                    .collect();
                if !v.is_empty() {
                    v.push(separator());
                }
                v.push(it("names", "Named ranges…", "النطاقات المسماة…").icon("tag"));
                v
            }
            Menu::Stats => {
                let s = self.stats();
                let num = |v: f64| warraq_chart::numfmt::num_to_str(v);
                let avg = if s.nums > 0 {
                    s.sum / s.nums as f64
                } else {
                    0.
                };
                let mut v = vec![
                    ("Sum", "المجموع", num(s.sum)),
                    ("Average", "المتوسط", num(avg)),
                    ("Count", "العدد", num(s.count as f64)),
                    ("Numbers", "الأعداد", num(s.nums as f64)),
                ];
                if s.nums > 0 {
                    v.push(("Smallest", "الأصغر", num(s.min)));
                    v.push(("Largest", "الأكبر", num(s.max)));
                }
                v.into_iter()
                    .map(|(en, a, n)| {
                        item("stat", format!("{}: {}", tr(en, a), digits(&n, ar)))
                            .arg(n)
                            .icon("copy")
                    })
                    .collect()
            }
            Menu::Sheets => self
                .book()
                .sheets
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    item(
                        "sheet",
                        if s.hidden {
                            format!("{} ({})", s.name, tr("hidden", "مخفية"))
                        } else {
                            s.name.to_string()
                        },
                    )
                    .arg(i.to_string())
                    .check(i == self.i())
                })
                .collect(),
            Menu::Sheet(_) => {
                let n = self.book().sheets.iter().filter(|s| !s.hidden).count();
                let i = self.i();
                let mut colors: Vec<Item> = TAB_COLORS
                    .iter()
                    .map(|(c, en, a)| {
                        item("tabColor", tr(en, a))
                            .arg(format!("{c:06X}"))
                            .check(self.sheet().tab == Some(*c))
                    })
                    .collect();
                colors.push(separator());
                colors.push(it("tabColor", "No colour", "بلا لون"));
                vec![
                    it("renameSheet", "Rename", "إعادة تسمية").icon("type"),
                    it("copySheet", "Duplicate", "تكرار").icon("dup"),
                    Item {
                        icon: "palette",
                        ..submenu(tr("Tab colour", "لون التبويب"), colors)
                    },
                    it("hideSheet", "Hide sheet", "إخفاء الورقة")
                        .icon("eyeOff")
                        .on(n > 1),
                    separator(),
                    it("sheetBack", "Move back", "نقل للخلف").on(i > 0),
                    it("sheetForward", "Move forward", "نقل للأمام")
                        .on(i + 1 < self.book().sheets.len()),
                    separator(),
                    it("deleteSheet", "Delete", "حذف").icon("trash").on(n > 1),
                ]
            }
            Menu::Object => {
                let chart = self.chart().is_some();
                let mut v = vec![
                    it("cut", "Cut", "قص").icon("cut"),
                    it("copy", "Copy as picture", "نسخ كصورة").icon("copy"),
                    it("dupObject", "Duplicate", "تكرار").icon("dup"),
                    separator(),
                ];
                v.push(
                    it(
                        "objectPanel",
                        if chart {
                            "Chart settings"
                        } else {
                            "Picture settings"
                        },
                        if chart {
                            "إعدادات الرسم"
                        } else {
                            "إعدادات الصورة"
                        },
                    )
                    .icon("settings"),
                );
                v.extend([
                    it("objectFront", "Bring to front", "إحضار للأمام").icon("front"),
                    it("objectBack", "Send to back", "إرسال للخلف"),
                    separator(),
                    it("deleteObject", "Delete", "حذف").icon("trash"),
                ]);
                v
            }
            Menu::Rows => {
                let mut v = self.clip_items(ar);
                v.extend([
                    separator(),
                    it("insertRowAbove", "Insert row above", "إدراج صف أعلى").icon("insertRow"),
                    it("insertRowBelow", "Insert row below", "إدراج صف أسفل"),
                    it("deleteRows", "Delete rows", "حذف الصفوف").icon("trash"),
                    it("delete", "Clear contents", "مسح المحتوى").icon("eraser"),
                    separator(),
                    it("resizeRows", "Resize rows…", "تغيير ارتفاع الصفوف…"),
                    it(
                        "fitRows",
                        "Fit row height to data",
                        "ملاءمة الارتفاع مع المحتوى",
                    ),
                    it("hideRows", "Hide rows", "إخفاء الصفوف").icon("eyeOff"),
                    it("showRows", "Show hidden rows", "إظهار الصفوف المخفية").icon("eye"),
                    separator(),
                    it("groupRows", "Group rows", "تجميع الصفوف"),
                    it("ungroupRows", "Ungroup rows", "إلغاء تجميع الصفوف"),
                ]);
                v
            }
            Menu::Cols => {
                let mut v = self.clip_items(ar);
                v.extend([
                    separator(),
                    it("insertColLeft", "Insert column before", "إدراج عمود قبل").icon("insertCol"),
                    it("insertColRight", "Insert column after", "إدراج عمود بعد"),
                    it("deleteCols", "Delete columns", "حذف الأعمدة").icon("trash"),
                    it("delete", "Clear contents", "مسح المحتوى").icon("eraser"),
                    separator(),
                    it("resizeCols", "Resize columns…", "تغيير عرض الأعمدة…"),
                    it(
                        "fitCols",
                        "Fit column width to data",
                        "ملاءمة العرض مع المحتوى",
                    ),
                    it("hideCols", "Hide columns", "إخفاء الأعمدة").icon("eyeOff"),
                    it("showCols", "Show hidden columns", "إظهار الأعمدة المخفية").icon("eye"),
                    separator(),
                    it("sortAsc", "Sort A → Z", "ترتيب أ → ي").icon("sortAsc"),
                    it("sortDesc", "Sort Z → A", "ترتيب ي → أ").icon("sortDesc"),
                ]);
                v
            }
            Menu::Cells => {
                let at = self.at();
                let linked = self.sheet().links.contains_key(&at);
                let noted = self.sheet().notes.contains_key(&at);
                let mut v = self.clip_items(ar);
                v.push(separator());
                v.extend([
                    submenu(
                        tr("Insert", "إدراج"),
                        vec![
                            it("insertRowAbove", "Row above", "صف أعلى"),
                            it("insertRowBelow", "Row below", "صف أسفل"),
                            it("insertColLeft", "Column before", "عمود قبل"),
                            it("insertColRight", "Column after", "عمود بعد"),
                        ],
                    ),
                    submenu(
                        tr("Delete", "حذف"),
                        vec![
                            it("deleteRows", "Rows", "الصفوف"),
                            it("deleteCols", "Columns", "الأعمدة"),
                        ],
                    ),
                    it("delete", "Clear contents", "مسح المحتوى").icon("eraser"),
                    separator(),
                    it("sortRange", "Sort range…", "ترتيب النطاق…").icon("sort"),
                    it("filter", "Create a filter", "إنشاء تصفية")
                        .icon("filter")
                        .check(self.sheet().filter.is_some()),
                    separator(),
                ]);
                if linked {
                    v.push(it("openLink", "Open link", "فتح الرابط").icon("open"));
                }
                v.push(
                    if linked {
                        it("link", "Edit link…", "تعديل الرابط…")
                    } else {
                        it("link", "Insert link…", "إدراج رابط…")
                    }
                    .icon("link"),
                );
                v.push(
                    if noted {
                        it("note", "Edit note…", "تعديل الملاحظة…")
                    } else {
                        it("note", "Add note…", "إضافة ملاحظة…")
                    }
                    .icon("note2"),
                );
                if noted {
                    v.push(it("deleteNote", "Delete note", "حذف الملاحظة"));
                }
                v.extend([
                    it("validation", "Data validation…", "التحقق من صحة البيانات…").icon("check"),
                    it("conditional", "Conditional formatting…", "التنسيق الشرطي…").icon("palette"),
                    it("formatCells", "Format cells…", "تنسيق الخلايا…").icon("cells"),
                ]);
                v
            }
        }
    }
    fn clip_items(&self, ar: bool) -> Vec<Item> {
        let tr = |en: &'static str, a: &'static str| if ar { a } else { en };
        vec![
            item("cut", tr("Cut", "قص")).icon("cut").key("Ctrl+X"),
            item("copy", tr("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
            item("paste", tr("Paste", "لصق"))
                .icon("paste")
                .key("Ctrl+V"),
            submenu(tr("Paste special", "لصق خاص"), paste_items(ar)),
        ]
    }
}
pub fn paste_items(ar: bool) -> Vec<Item> {
    let it = |c: &str, en: &'static str, a: &'static str| item(c, if ar { a } else { en });
    vec![
        it("pasteValues", "Paste values only", "لصق القيم فقط").key("Ctrl+Shift+V"),
        it("pasteFormulas", "Paste formulas only", "لصق الصيغ فقط"),
        it("pasteFormats", "Paste formatting only", "لصق التنسيق فقط"),
        it(
            "pasteTranspose",
            "Paste transposed",
            "لصق مع تبديل الصفوف والأعمدة",
        ),
        it("pasteWidths", "Paste column widths", "لصق عرض الأعمدة"),
        separator(),
        it("pasteSpecial", "Paste special…", "لصق خاص…"),
    ]
}
pub fn merge_items(ar: bool) -> Vec<Item> {
    let it = |c: &str, en: &'static str, a: &'static str| item(c, if ar { a } else { en });
    vec![
        it("mergeAll", "Merge all", "دمج الكل").icon("merge"),
        it("mergeRows", "Merge horizontally", "دمج أفقياً"),
        it("mergeCols", "Merge vertically", "دمج عمودياً"),
        it("unmerge", "Unmerge", "إلغاء الدمج").icon("unmerge"),
    ]
}
pub fn align_items(ar: bool, now: HAlign) -> Vec<Item> {
    let it = |c: &str, en: &'static str, a: &'static str, i: &'static str, v: HAlign| {
        item(c, if ar { a } else { en }).icon(i).check(now == v)
    };
    vec![
        it(
            "alignAuto",
            "Automatic alignment",
            "محاذاة تلقائية",
            "alignAuto",
            HAlign::Auto,
        ),
        it(
            "alignLeft",
            "Align left",
            "محاذاة لليسار",
            "alignL",
            HAlign::Left,
        )
        .key("Ctrl+Shift+L"),
        it(
            "alignCenter",
            "Align center",
            "توسيط",
            "alignC",
            HAlign::Center,
        )
        .key("Ctrl+Shift+E"),
        it(
            "alignRight",
            "Align right",
            "محاذاة لليمين",
            "alignR",
            HAlign::Right,
        )
        .key("Ctrl+Shift+R"),
        it(
            "alignJustify",
            "Justify",
            "ضبط",
            "alignJustify",
            HAlign::Justify,
        ),
    ]
}
pub fn valign_items(ar: bool, now: VAlign) -> Vec<Item> {
    let it = |c: &str, en: &'static str, a: &'static str, i: &'static str, v: VAlign| {
        item(c, if ar { a } else { en }).icon(i).check(now == v)
    };
    vec![
        it("vTop", "Align top", "محاذاة للأعلى", "vTop", VAlign::Top),
        it(
            "vMid",
            "Align middle",
            "محاذاة للوسط",
            "vMid",
            VAlign::Middle,
        ),
        it(
            "vBottom",
            "Align bottom",
            "محاذاة للأسفل",
            "vBottom",
            VAlign::Bottom,
        ),
    ]
}
pub fn function_items(ar: bool) -> Vec<Item> {
    let mut v: Vec<Item> = ["SUM", "AVERAGE", "COUNT", "MIN", "MAX"]
        .iter()
        .map(|f| item("auto", *f).arg(*f).icon("sigma"))
        .collect();
    v.push(separator());
    v.push(
        item(
            "insertFunction",
            if ar {
                "كل الدوال…"
            } else {
                "All functions…"
            },
        )
        .icon("fx"),
    );
    v
}
