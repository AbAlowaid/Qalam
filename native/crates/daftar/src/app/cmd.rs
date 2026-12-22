//! The menus and every command.
use super::bars::*;
use super::dialogs::{Dialog, Find};
use super::*;
use crate::engine::edit::*;
use crate::engine::style::*;
use warraq_chart::Kind;

impl Daftar {
    pub fn menu_list(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        let tr = |en: &'static str, a: &'static str| if ar { a } else { en };
        let it = |c: &str, en: &'static str, a: &'static str| item(c, tr(en, a));
        let s = self.sheet();
        let st = self.style();
        let freeze = s.freeze;
        let charts = Kind::ALL
            .iter()
            .map(|k| {
                item("chart", k.name(ar))
                    .icon(k.icon())
                    .arg(format!("{k:?}"))
            })
            .collect::<Vec<_>>();
        let filtered = s.filter.is_some();
        let edit = vec![
            it("undo", "Undo", "تراجع")
                .key("Ctrl+Z")
                .icon("undo")
                .on(self.doc.can_undo() || self.edit.is_some()),
            it("redo", "Redo", "إعادة")
                .key("Ctrl+Y")
                .icon("redo")
                .on(self.doc.can_redo() || self.edit.is_some()),
            separator(),
            it("cut", "Cut", "قص").key("Ctrl+X").icon("cut"),
            it("copy", "Copy", "نسخ").key("Ctrl+C").icon("copy"),
            it("paste", "Paste", "لصق").key("Ctrl+V").icon("paste"),
            submenu(tr("Paste special", "لصق خاص"), paste_items(ar)),
            separator(),
            it("selectall", "Select all", "تحديد الكل").key("Ctrl+A"),
            it("delete", "Clear contents", "مسح المحتوى")
                .key("Delete")
                .icon("eraser"),
            it("clearFormats", "Clear formatting", "مسح التنسيق")
                .key("Ctrl+\\")
                .icon("clearFmt"),
            it("clearAll", "Clear all", "مسح الكل"),
            separator(),
            it("fillDown", "Fill down", "تعبئة لأسفل")
                .key("Ctrl+D")
                .icon("fillDown"),
            it("fillRight", "Fill right", "تعبئة لليمين")
                .key("Ctrl+R")
                .icon("fillRight"),
            separator(),
            it("find", "Find…", "بحث…").key("Ctrl+F").icon("search"),
            it("replace", "Find and replace…", "بحث واستبدال…")
                .key("Ctrl+H")
                .icon("replace"),
            it("goto", "Go to…", "انتقال إلى…")
                .key("Ctrl+G")
                .icon("goto"),
        ];
        let view = vec![
            submenu(
                tr("Freeze", "تجميد"),
                vec![
                    it("freeze", "No frozen rows or columns", "بلا تجميد")
                        .arg("0,0")
                        .check(freeze == cell(0, 0)),
                    it("freeze", "Freeze 1 row", "تجميد صف واحد")
                        .arg("1,0")
                        .check(freeze == cell(1, 0)),
                    it("freeze", "Freeze 2 rows", "تجميد صفين")
                        .arg("2,0")
                        .check(freeze == cell(2, 0)),
                    it("freeze", "Freeze 1 column", "تجميد عمود واحد")
                        .arg("0,1")
                        .check(freeze == cell(0, 1)),
                    it("freeze", "Freeze 2 columns", "تجميد عمودين")
                        .arg("0,2")
                        .check(freeze == cell(0, 2)),
                    it(
                        "freeze",
                        "Freeze up to current cell",
                        "تجميد حتى الخلية الحالية",
                    )
                    .arg("here"),
                ],
            ),
            separator(),
            it("gridlines", "Gridlines", "خطوط الشبكة").check(s.grid),
            it(
                "headers",
                "Row and column headers",
                "ترويسات الصفوف والأعمدة",
            )
            .check(s.headings),
            it("formulaBar", "Formula bar", "شريط الصيغة").check(self.bar),
            it("showFormulas", "Show formulas", "إظهار الصيغ")
                .check(self.formulas)
                .key("Ctrl+`"),
            it("rtl", "Right-to-left sheet", "ورقة من اليمين إلى اليسار").check(s.rtl),
            separator(),
            it("zoomin", "Zoom in", "تكبير")
                .key("Ctrl+=")
                .icon("zoomIn"),
            it("zoomout", "Zoom out", "تصغير")
                .key("Ctrl+-")
                .icon("zoomOut"),
            it("zoomreset", "Zoom 100%", "تكبير 100%").key("Ctrl+0"),
            it("zoomSelection", "Zoom to selection", "تكبير التحديد"),
        ];
        let insert = vec![
            it("insertRowAbove", "Insert row above", "إدراج صف أعلى").icon("insertRow"),
            it("insertRowBelow", "Insert row below", "إدراج صف أسفل"),
            it("insertColLeft", "Insert column before", "إدراج عمود قبل").icon("insertCol"),
            it("insertColRight", "Insert column after", "إدراج عمود بعد"),
            it("addSheet", "Add sheet", "إضافة ورقة")
                .key("Shift+F11")
                .icon("plus"),
            separator(),
            Item {
                icon: "chart",
                ..submenu(tr("Chart", "رسم بياني"), charts)
            },
            it("sparkline", "Sparkline…", "مخطط مصغّر…").icon("sparkline"),
            it("picture", "Insert picture…", "إدراج صورة…").icon("image"),
            it("pivot", "Pivot table…", "جدول محوري…").icon("pivot"),
            it("table", "Table", "جدول").icon("table").check(
                self.book()
                    .table_at(s.id, self.at().r, self.at().c)
                    .is_some(),
            ),
            separator(),
            it("insertFunction", "Insert function…", "إدراج دالة…")
                .key("Shift+F3")
                .icon("fx"),
            it("link", "Insert link…", "إدراج رابط…")
                .key("Ctrl+K")
                .icon("link"),
            it("note", "Add note…", "إضافة ملاحظة…")
                .key("Shift+F2")
                .icon("note2"),
            it("dropdown", "Dropdown list…", "قائمة منسدلة…"),
            it("checkbox", "Checkbox", "خانة اختيار").icon("check"),
            separator(),
            it("today", "Insert today's date", "إدراج تاريخ اليوم")
                .key("Ctrl+;")
                .icon("calendar"),
            it("now", "Insert current time", "إدراج الوقت الحالي").key("Ctrl+Shift+;"),
        ];
        let rotate = [
            (0, "None", "بلا"),
            (45, "Tilt up", "مائل لأعلى"),
            (-45, "Tilt down", "مائل لأسفل"),
            (90, "Rotate up", "عمودي لأعلى"),
            (-90, "Rotate down", "عمودي لأسفل"),
        ]
        .iter()
        .map(|(a, en, b)| {
            item("rotate", tr(en, b))
                .arg(a.to_string())
                .check(st.rotation == *a)
        })
        .collect();
        let format = vec![
            submenu(tr("Number", "الرقم"), self.format_items(ar)),
            separator(),
            it("bold", "Bold", "غامق")
                .key("Ctrl+B")
                .icon("bold")
                .check(st.bold),
            it("italic", "Italic", "مائل")
                .key("Ctrl+I")
                .icon("italic")
                .check(st.italic),
            it("underline", "Underline", "تسطير")
                .key("Ctrl+U")
                .icon("underline")
                .check(st.underline > 0),
            it("strike", "Strikethrough", "يتوسطه خط")
                .key("Ctrl+5")
                .icon("strike")
                .check(st.strike),
            it("fontSizeUp", "Increase font size", "تكبير الخط").key("Ctrl+Shift+."),
            it("fontSizeDown", "Decrease font size", "تصغير الخط").key("Ctrl+Shift+,"),
            separator(),
            submenu(
                tr("Align", "المحاذاة"),
                align_items(ar, st.halign)
                    .into_iter()
                    .chain([separator()])
                    .chain(valign_items(ar, st.valign))
                    .collect(),
            ),
            it("wrap", "Wrap text", "التفاف النص")
                .icon("wrap")
                .check(st.wrap),
            it("indentMore", "Increase indent", "زيادة المسافة البادئة").icon("indentMore"),
            it("indentLess", "Decrease indent", "تقليل المسافة البادئة").icon("indentLess"),
            submenu(tr("Text rotation", "تدوير النص"), rotate),
            Item {
                icon: "merge",
                ..submenu(tr("Merge cells", "دمج الخلايا"), merge_items(ar))
            },
            Item {
                icon: "borders",
                ..submenu(tr("Borders", "الحدود"), self.border_items(ar))
            },
            separator(),
            it("resizeCols", "Resize columns…", "تغيير عرض الأعمدة…"),
            it(
                "fitCols",
                "Fit column width to data",
                "ملاءمة العرض مع المحتوى",
            ),
            it("resizeRows", "Resize rows…", "تغيير ارتفاع الصفوف…"),
            it(
                "fitRows",
                "Fit row height to data",
                "ملاءمة الارتفاع مع المحتوى",
            ),
            submenu(
                tr("Hide and show", "إخفاء وإظهار"),
                vec![
                    it("hideRows", "Hide rows", "إخفاء الصفوف").key("Ctrl+9"),
                    it("showRows", "Show hidden rows", "إظهار الصفوف المخفية"),
                    it("hideCols", "Hide columns", "إخفاء الأعمدة"),
                    it("showCols", "Show hidden columns", "إظهار الأعمدة المخفية"),
                ],
            ),
            separator(),
            it("conditional", "Conditional formatting…", "التنسيق الشرطي…").icon("palette"),
            it("formatCells", "Format cells…", "تنسيق الخلايا…")
                .key("Ctrl+1")
                .icon("cells"),
        ];
        let data = vec![
            it("sortAsc", "Sort A → Z", "ترتيب أ → ي").icon("sortAsc"),
            it("sortDesc", "Sort Z → A", "ترتيب ي → أ").icon("sortDesc"),
            it("sortRange", "Sort range…", "ترتيب النطاق…").icon("sort"),
            separator(),
            it("filter", "Filter", "تصفية")
                .key("Ctrl+Shift+F")
                .icon("filter")
                .check(filtered),
            it("clearFilters", "Clear all filters", "مسح كل التصفيات")
                .icon("filterClear")
                .on(s.filter.as_ref().is_some_and(|f| !f.cols.is_empty())),
            separator(),
            it("validation", "Data validation…", "التحقق من صحة البيانات…").icon("check"),
            it("dedupe", "Remove duplicates…", "إزالة التكرارات…").icon("dedupe"),
            it("split", "Split text to columns…", "تقسيم النص إلى أعمدة…").icon("splitCols"),
            it("trim", "Trim whitespace", "إزالة المسافات الزائدة").icon("trim"),
            separator(),
            it("groupRows", "Group rows", "تجميع الصفوف"),
            it("ungroupRows", "Ungroup rows", "إلغاء تجميع الصفوف"),
            it("groupCols", "Group columns", "تجميع الأعمدة"),
            it("ungroupCols", "Ungroup columns", "إلغاء تجميع الأعمدة"),
            it(
                "collapse",
                "Collapse or expand group",
                "طي المجموعة أو توسيعها",
            ),
            separator(),
            it(
                "pivotRefresh",
                "Refresh pivot table",
                "تحديث الجدول المحوري",
            )
            .icon("refresh")
            .on(s.pivot.is_some()),
            it("names", "Named ranges…", "النطاقات المسماة…").icon("tag"),
        ];
        let tools = vec![
            it("recalc", "Recalculate", "إعادة الحساب")
                .key("F9")
                .icon("refresh"),
            it("insertFunction", "Function list", "قائمة الدوال").icon("fx"),
            it("spellNumbers", "Spell out numbers", "كتابة الأرقام بالحروف"),
            it("pageSetup", "Page setup…", "إعداد الصفحة…").icon("page"),
        ];
        [
            ("Edit", "تحرير", edit),
            ("View", "عرض", view),
            ("Insert", "إدراج", insert),
            ("Format", "تنسيق", format),
            ("Data", "بيانات", data),
            ("Tools", "أدوات", tools),
        ]
        .into_iter()
        .map(|(en, a, v)| (tr(en, a).to_string(), v))
        .collect()
    }

    /// Commands that act on the text of an open cell.
    fn edit_command(&mut self, cmd: &str) -> bool {
        use warraq_ui::clipboard;
        let Some(e) = &mut self.edit else {
            return false;
        };
        let t = &mut e.text;
        match cmd {
            "undo" => _ = t.undo(),
            "redo" => _ = t.redo(),
            "copy" | "cut" => {
                if !t.selected().is_empty() {
                    clipboard::set_text(t.selected());
                    if cmd == "cut" {
                        t.insert("");
                    }
                }
            }
            "paste" => t.insert(&clipboard::text().unwrap_or_default().replace("\r\n", "\n")),
            "selectall" => t.select_all(),
            "delete" => t.delete_forward(false),
            _ => return false,
        }
        true
    }
    pub fn run(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool {
        if self.edit_command(cmd) {
            return true;
        }
        // Everything else finishes the open cell first, except picking a function for it.
        if !matches!(
            cmd,
            "insertFunction"
                | "auto"
                | "formulaBar"
                | "zoomin"
                | "zoomout"
                | "zoomreset"
                | "zoom"
                | "sheet"
        ) && !self.close_edit_for_command(cx)
        {
            return true;
        }
        let sel = self.sel();
        let g = sel.last();
        let (i, at) = (self.i(), sel.at);
        let style = self.style();
        match cmd {
            "undo" | "redo" => {
                let done = if cmd == "undo" {
                    self.doc.undo()
                } else {
                    self.doc.redo()
                };
                if done {
                    self.object = self
                        .object
                        .filter(|id| self.sheet().objects.iter().any(|o| o.id == *id));
                    self.popup = None;
                    self.images.clear();
                    let b = &mut self.doc.book;
                    if b.sheets.get(b.active).is_none_or(|s| s.hidden) {
                        b.active = b.sheets.iter().position(|s| !s.hidden).unwrap_or(0);
                    }
                }
            }
            "cut" => self.copy(true, cx),
            "copy" => self.copy(false, cx),
            "paste" => self.paste(PasteHow::default(), cx),
            "pasteValues" => self.paste(
                PasteHow {
                    what: Paste::Values,
                    ..Default::default()
                },
                cx,
            ),
            "pasteFormulas" => self.paste(
                PasteHow {
                    what: Paste::Formulas,
                    ..Default::default()
                },
                cx,
            ),
            "pasteFormats" => self.paste(
                PasteHow {
                    what: Paste::Formats,
                    ..Default::default()
                },
                cx,
            ),
            "pasteWidths" => self.paste(
                PasteHow {
                    what: Paste::Widths,
                    ..Default::default()
                },
                cx,
            ),
            "pasteTranspose" => self.paste(
                PasteHow {
                    transpose: true,
                    ..Default::default()
                },
                cx,
            ),
            "selectall" => {
                // First the block around the cell, then the whole sheet.
                let r = self.region();
                let all = range(0, 0, MAX_ROWS - 1, MAX_COLS - 1);
                let to = if arg.is_empty() && g.is_cell() && !r.is_cell() {
                    r
                } else {
                    all
                };
                self.view().sel = Sel {
                    ranges: vec![to],
                    at: if to.has(at.r, at.c) { at } else { to.start() },
                    anchor: to.start(),
                    head: to.end(),
                };
            }
            "delete" => {
                if self.object.is_some() {
                    self.remove_object();
                } else {
                    self.change(|b, i| b.clear(i, &sel.ranges, Clear::Values));
                }
            }
            "clearFormats" => self.change(|b, i| b.clear(i, &sel.ranges, Clear::Formats)),
            "clearAll" => self.change(|b, i| b.clear(i, &sel.ranges, Clear::All)),
            "find" | "replace" => self.find = Some(Find::new(cmd == "replace", self.find.take())),
            "goto" => {
                if arg.is_empty() {
                    self.dialog = Some(Dialog::go_to());
                } else {
                    self.go_to(arg, cx);
                }
            }
            "fillDown" | "fillRight" => {
                let down = cmd == "fillDown";
                let Some(u) = self
                    .sheet()
                    .clamp(g)
                    .or(Some(g))
                    .filter(|u| u.area() < 2_000_000)
                else {
                    return true;
                };
                let u = Range {
                    r2: if g.whole_cols() { u.r2 } else { g.r2 },
                    c2: if g.whole_rows() { u.c2 } else { g.c2 },
                    ..g
                };
                // One line takes the value of the line before it.
                let (src, dst) = if down {
                    if u.rows() > 1 {
                        (Range { r2: u.r1, ..u }, u)
                    } else if u.r1 > 0 {
                        (
                            range(u.r1 - 1, u.c1, u.r1 - 1, u.c2),
                            Range { r1: u.r1 - 1, ..u },
                        )
                    } else {
                        return true;
                    }
                } else if u.cols() > 1 {
                    (Range { c2: u.c1, ..u }, u)
                } else if u.c1 > 0 {
                    (
                        range(u.r1, u.c1 - 1, u.r2, u.c1 - 1),
                        Range { c1: u.c1 - 1, ..u },
                    )
                } else {
                    return true;
                };
                self.change(|b, i| b.fill(i, src, dst, true));
            }

            "insertRowAbove" | "insertRowBelow" | "insertColLeft" | "insertColRight" => {
                let rows = cmd.contains("Row");
                let (n, a, z) = if rows {
                    (g.rows(), g.r1, g.r2)
                } else {
                    (g.cols(), g.c1, g.c2)
                };
                let to = if cmd.ends_with("Above") || cmd.ends_with("Left") {
                    a
                } else {
                    z + 1
                };
                if to >= if rows { MAX_ROWS } else { MAX_COLS } || n > 100_000 {
                    return true;
                }
                self.change(|b, i| b.shift_lines(i, rows, to, n as i64));
                let new = if rows {
                    range(to, g.c1, to + n - 1, g.c2)
                } else {
                    range(g.r1, to, g.r2, to + n - 1)
                };
                self.select_range(new);
            }
            "deleteRows" | "deleteCols" => {
                let rows = cmd == "deleteRows";
                let mut spans: Vec<(u32, u32)> = sel
                    .ranges
                    .iter()
                    .map(|g| if rows { (g.r1, g.r2) } else { (g.c1, g.c2) })
                    .collect();
                spans.sort_unstable();
                self.change(|b, i| {
                    let mut end = u32::MAX;
                    for (a, z) in spans.iter().rev() {
                        let z = (*z).min(end.saturating_sub(1));
                        if z >= *a && end > *a {
                            b.shift_lines(i, rows, *a, -((z - a + 1) as i64));
                            end = *a;
                        }
                    }
                });
                self.select(at);
            }
            "hideRows" | "showRows" | "hideCols" | "showCols" => {
                let (rows, hide) = (cmd.ends_with("Rows"), cmd.starts_with("hide"));
                self.change(|b, i| {
                    for g in &sel.ranges {
                        let (a, z) = if rows { (g.r1, g.r2) } else { (g.c1, g.c2) };
                        // Hidden lines beside the selection are shown too, as they cannot be selected.
                        let (a, z) = if hide {
                            (a, z)
                        } else {
                            (
                                a.saturating_sub(1),
                                (z + 1).min(if rows { MAX_ROWS } else { MAX_COLS } - 1),
                            )
                        };
                        let s = &b.sheets[i];
                        let zs = if rows { &s.heights } else { &s.widths };
                        let (mut a, mut z) = (a, z);
                        while !hide && a > 0 && zs.full(a).hidden {
                            a -= 1;
                        }
                        while !hide && z + 1 < zs.count && zs.full(z).hidden {
                            z += 1;
                        }
                        b.hide(i, rows, a, z, hide);
                    }
                });
            }
            "resizeRows" | "resizeCols" => {
                self.dialog = Some(Dialog::size(self, cmd == "resizeRows"))
            }
            "fitRows" | "fitCols" => {
                let rows = cmd == "fitRows";
                if rows {
                    let list = self.used();
                    self.change(|b, i| {
                        Arc::make_mut(&mut b.sheet_mut(i).heights).edit(
                            list.iter().flat_map(|g| (g.r1..=g.r2).take(5000)),
                            |_, z| z.fixed = false,
                        )
                    });
                }
                self.fit(rows, &sel.ranges);
            }
            "groupRows" | "groupCols" | "ungroupRows" | "ungroupCols" => {
                let (rows, add) = (cmd.ends_with("Rows"), cmd.starts_with("group"));
                let (a, z) = if rows { (g.r1, g.r2) } else { (g.c1, g.c2) };
                if z - a < 100_000 {
                    self.change(|b, i| {
                        let s = b.sheet_mut(i);
                        let m = Arc::make_mut(if rows {
                            &mut s.row_groups
                        } else {
                            &mut s.col_groups
                        });
                        for k in a..=z {
                            let v = m.get(&k).copied().unwrap_or(0);
                            match if add {
                                (v + 1).min(7)
                            } else {
                                v.saturating_sub(1)
                            } {
                                0 => _ = m.remove(&k),
                                v => _ = m.insert(k, v),
                            }
                        }
                        if !add {
                            b.hide(i, rows, a, z, false);
                        }
                    });
                }
            }
            "collapse" => self.collapse(cx),

            "addSheet" => {
                let rtl = if self.book().sheets.len() == 1 && self.sheet().used().is_none() {
                    self.ar
                } else {
                    self.sheet().rtl
                };
                let name = self.book().free_name(cx.tr("Sheet", "ورقة"));
                self.doc.edit(|b| b.add_sheet(i + 1, &name, rtl));
                self.object = None;
            }
            "sheet" => {
                let Ok(k) = arg.parse::<usize>() else {
                    return true;
                };
                if self.book().sheets.get(k).is_some_and(|s| s.hidden) {
                    self.doc.edit(|b| b.sheet_mut(k).hidden = false);
                }
                self.go_sheet(k);
            }
            "renameSheet" => {
                self.rename = Some((
                    self.sheet().id,
                    warraq_ui::edit::TextEdit::all(self.sheet().name.to_string()),
                ))
            }
            "copySheet" => _ = self.doc.edit(|b| b.duplicate_sheet(i)),
            "hideSheet" => {
                let next = (i + 1..self.book().sheets.len())
                    .chain((0..i).rev())
                    .find(|k| !self.book().sheets[*k].hidden);
                if let Some(k) = next {
                    self.doc.edit(|b| {
                        b.sheet_mut(i).hidden = true;
                        b.active = k;
                    });
                }
            }
            "deleteSheet" => {
                if self.sheet().used().is_some() && arg != "yes" {
                    self.dialog = Some(Dialog::confirm(
                        "deleteSheet",
                        ["Delete this sheet?", "حذف هذه الورقة؟"],
                        [
                            "Formulas that read it will show an error. You can undo this.",
                            "ستعرض الصيغ التي تقرأ منها خطأً. يمكنك التراجع عن ذلك.",
                        ],
                        ["Delete", "حذف"],
                    ));
                } else {
                    self.doc.edit(|b| b.delete_sheet(i));
                    self.object = None;
                }
            }
            "tabColor" => {
                self.change(|b, i| b.sheet_mut(i).tab = u32::from_str_radix(arg, 16).ok())
            }
            "sheetBack" if i > 0 => self.move_sheet(i, i - 1),
            "sheetForward" if i + 1 < self.book().sheets.len() => self.move_sheet(i, i + 1),
            "sheetBack" | "sheetForward" => {}

            "freeze" => {
                let f = match arg.split_once(',') {
                    Some((r, c)) => cell(r.parse().unwrap_or(0), c.parse().unwrap_or(0)),
                    None => at,
                };
                self.change(|b, i| b.sheet_mut(i).freeze = f);
                let v = self.view();
                (v.x, v.y) = (0., 0.);
                self.reveal(at);
            }
            "gridlines" => self.change(|b, i| {
                let s = b.sheet_mut(i);
                s.grid = !s.grid;
            }),
            "headers" => self.change(|b, i| {
                let s = b.sheet_mut(i);
                s.headings = !s.headings;
            }),
            "rtl" => self.change(|b, i| {
                let s = b.sheet_mut(i);
                s.rtl = !s.rtl;
            }),
            "formulaBar" => self.bar = !self.bar,
            "showFormulas" => self.formulas = !self.formulas,
            "zoomin" | "zoomout" => {
                const STEPS: [f32; 13] = [
                    0.25, 0.4, 0.5, 0.67, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 2., 3., 4.,
                ];
                let z = self.zoom();
                let to = if cmd == "zoomin" {
                    STEPS.iter().find(|s| **s > z + 0.01)
                } else {
                    STEPS.iter().rev().find(|s| **s < z - 0.01)
                };
                self.set_zoom(to.copied().unwrap_or(z), None);
            }
            "zoomreset" => self.set_zoom(1., None),
            "zoom" => {
                if let Some(v) = parse_number(arg.trim_end_matches('%')) {
                    self.set_zoom(v as f32 / 100., None);
                }
            }
            "zoomSelection" => {
                let s = self.sheet();
                let w = (s.widths.offset(g.c2 + 1) - s.widths.offset(g.c1)).max(1.);
                let h = (s.heights.offset(g.r2 + 1) - s.heights.offset(g.r1)).max(1.);
                let c = self.geo().cells();
                self.set_zoom(
                    ((c.w as f64 - 20.) / w)
                        .min((c.h as f64 - 20.) / h)
                        .clamp(0.25, 4.) as f32,
                    None,
                );
                self.reveal(g.end());
                self.reveal(g.start());
            }

            "bold" => self.restyle(0, |s| s.bold = !style.bold),
            "italic" => self.restyle(0, |s| s.italic = !style.italic),
            "underline" => self.restyle(0, |s| s.underline = (style.underline == 0) as u8),
            "strike" => self.restyle(0, |s| s.strike = !style.strike),
            "font" => {
                let f: Option<Arc<str>> = if arg == "Default" || arg == "افتراضي" || arg.is_empty()
                {
                    None
                } else {
                    Some(arg.into())
                };
                self.restyle(0, |s| s.font = f.clone());
            }
            "fontSize" => {
                if let Some(v) = parse_number(arg) {
                    self.set_size(v as f32);
                }
            }
            "fontSizeUp" | "fontSizeDown" => {
                let v = view::pt_size(self.book(), &style);
                self.set_size(if cmd == "fontSizeUp" { v + 1. } else { v - 1. });
            }
            "textColor" | "fillColor" => {
                let c = Color::parse(arg).map(|c| c.to_rgb() & 0xFFFFFF);
                self.restyle(0, |s| {
                    if cmd == "textColor" {
                        s.color = c
                    } else {
                        s.fill = c
                    }
                });
            }
            "numFormat" => self.set_format(arg),
            "numCurrency" => self.set_format("currency"),
            "numPercent" => self.set_format("0%"),
            "decUp" => self.step_decimals(1),
            "decDown" => self.step_decimals(-1),
            "borders" => {
                let (e, l) = match arg {
                    "all" => (Edges::All, Line::Thin),
                    "outer" => (Edges::Outer, Line::Thin),
                    "inner" => (Edges::Inner, Line::Thin),
                    "top" => (Edges::Top, Line::Thin),
                    "bottom" => (Edges::Bottom, Line::Thin),
                    "left" => (Edges::Left, Line::Thin),
                    "right" => (Edges::Right, Line::Thin),
                    "thickBottom" => (Edges::Bottom, Line::Medium),
                    "double" => (Edges::Bottom, Line::Double),
                    _ => (Edges::None, Line::Thin),
                };
                self.borders(e, l, None);
            }
            "alignLeft" | "alignCenter" | "alignRight" | "alignAuto" | "alignJustify" => {
                let a = match cmd {
                    "alignLeft" => HAlign::Left,
                    "alignCenter" => HAlign::Center,
                    "alignRight" => HAlign::Right,
                    "alignJustify" => HAlign::Justify,
                    _ => HAlign::Auto,
                };
                self.restyle(0, |s| s.halign = a);
            }
            "vTop" | "vMid" | "vBottom" => {
                let a = match cmd {
                    "vTop" => VAlign::Top,
                    "vMid" => VAlign::Middle,
                    _ => VAlign::Bottom,
                };
                self.restyle(0, |s| s.valign = a);
            }
            "wrap" => self.restyle(0, |s| s.wrap = !style.wrap),
            "indentMore" => self.restyle(0x52, |s| s.indent = (s.indent + 1).min(15)),
            "indentLess" => self.restyle(0x52, |s| s.indent = s.indent.saturating_sub(1)),
            "rotate" => self.restyle(0, |s| s.rotation = arg.parse().unwrap_or(0)),
            "mergeAll" | "mergeRows" | "mergeCols" => {
                let how = match cmd {
                    "mergeRows" => Join::Rows,
                    "mergeCols" => Join::Cols,
                    _ => Join::All,
                };
                if g.is_cell() {
                    cx.toast(cx.tr(
                        "Select more than one cell to merge.",
                        "حدّد أكثر من خلية لدمجها.",
                    ));
                } else if g.area() > 1_000_000 {
                    cx.toast(cx.tr("Select fewer cells.", "حدّد خلايا أقل."));
                } else {
                    self.change(|b, i| b.merge(i, g, how));
                    self.select_range(g);
                }
            }
            "unmerge" => {
                self.change(|b, i| sel.ranges.iter().for_each(|g| _ = b.unmerge(i, *g)));
            }
            "paintFormat" => self.take_format(arg == "keep"),
            "formatCells" => {
                self.dialog = Some(Dialog::format(self, if arg == "borders" { 3 } else { 0 }))
            }
            "conditional" => self.dialog = Some(Dialog::rules(self)),

            "sortAsc" => self.quick_sort(false, cx),
            "sortDesc" => self.quick_sort(true, cx),
            "sortRange" => self.dialog = Some(Dialog::sort(self)),
            "filter" => self.toggle_filter(cx),
            "clearFilters" => self.clear_filters(),
            "validation" => self.dialog = Some(Dialog::check(self, false)),
            "dropdown" => self.dialog = Some(Dialog::check(self, true)),
            "checkbox" => {
                self.change(|b, i| {
                    let s = b.sheet_mut(i);
                    set_check(
                        s,
                        &sel.ranges,
                        Some(Check {
                            kind: CheckKind::List,
                            a: "\"TRUE,FALSE\"".into(),
                            ..Default::default()
                        }),
                    );
                    for g in &sel.ranges {
                        for (r, c) in g.cells().take(20_000) {
                            if s.value(r, c).is_empty() {
                                s.set_value(r, c, false.into());
                            }
                        }
                    }
                });
            }
            "dedupe" => self.dialog = Some(Dialog::dedupe(self)),
            "split" => self.dialog = Some(Dialog::split()),
            "trim" => {
                let ranges = self.used();
                let mut n = 0;
                self.change(|b, i| {
                    let s = b.sheet_mut(i);
                    for (r, c) in ranges
                        .iter()
                        .flat_map(|g| s.cells_in(*g))
                        .collect::<Vec<_>>()
                    {
                        if let (Value::Text(t), None) = (s.value(r, c), s.formula(r, c)) {
                            let new = t.split_whitespace().collect::<Vec<_>>().join(" ");
                            if *new != *t {
                                s.set_value(r, c, new.into());
                                n += 1;
                            }
                        }
                    }
                });
                cx.toast(if cx.ar {
                    format!("عُدّلت {} خلية", digits(n, true))
                } else {
                    format!("Changed {n} cells")
                });
            }
            "names" => self.dialog = Some(Dialog::names(self)),
            "pivot" => self.dialog = Some(Dialog::pivot(self)),
            "pivotRefresh" => {
                if let Some(p) = self.sheet().pivot.clone() {
                    let ar = cx.ar;
                    if let Err(e) = self
                        .doc
                        .attempt(|b| crate::engine::pivot::write(b, i, &p, ar))
                    {
                        cx.toast(e.text(ar));
                    }
                }
            }
            "sparkline" => self.dialog = Some(Dialog::spark(self)),
            "table" => self.toggle_table(cx),
            "chart" => {
                let k = Kind::ALL
                    .into_iter()
                    .find(|k| format!("{k:?}") == arg)
                    .unwrap_or_default();
                self.add_chart(k, cx);
            }
            "picture" => cx.requests.push(Request::PickFile {
                tag: "picture",
                title: cx.tr("Insert picture", "إدراج صورة").into(),
                exts: vec!["png", "jpg", "jpeg", "gif", "bmp", "webp"],
            }),
            "objectPanel" => self.chart_panel = true,
            "objectFront" => self.order_object(true),
            "objectBack" => self.order_object(false),
            "dupObject" => self.duplicate_object(),
            "deleteObject" => self.remove_object(),

            "link" => self.dialog = Some(Dialog::link(self)),
            "openLink" => self.follow(at, cx),
            "note" => self.dialog = Some(Dialog::note(self)),
            "deleteNote" => {
                self.change(|b, i| _ = Arc::make_mut(&mut b.sheet_mut(i).notes).remove(&at))
            }
            "insertFunction" => self.dialog = Some(Dialog::functions()),
            "auto" => self.auto(arg),
            "today" | "now" => {
                let n = now();
                let (v, code) = if cmd == "today" {
                    (n.floor(), "dd/mm/yyyy")
                } else {
                    ((n.fract() * 1440.).floor() / 1440., "hh:mm")
                };
                self.change(|b, i| {
                    b.sheet_mut(i).set_formula(at.r, at.c, None);
                    b.sheet_mut(i).set_value(at.r, at.c, v.into());
                    b.restyle(i, &[at.into()], |s| {
                        if s.format.is_none() {
                            s.set_format(code)
                        }
                    });
                });
            }
            "recalc" => self.doc.recalc(),
            "spellNumbers" => {
                let to = cell(at.r, at.c + 1);
                let f = format!(
                    "=SPELLNUMBER({},\"{}\")",
                    cell_name(at.r, at.c),
                    if cx.ar { "ar" } else { "en" }
                );
                if self.sheet().value(at.r, at.c).num().is_none()
                    || to.c >= MAX_COLS
                    || !self.sheet().value(to.r, to.c).is_empty()
                {
                    cx.toast(cx.tr(
                        "Select a number with an empty cell after it.",
                        "حدّد رقماً بعده خلية فارغة.",
                    ));
                } else {
                    self.change(|b, i| _ = b.put(i, to.r, to.c, &f));
                }
            }
            "pageSetup" => self.dialog = Some(Dialog::page(self)),
            "print" => cx.requests.push(Request::Command("print")),
            "pasteSpecial" => self.dialog = Some(Dialog::paste()),
            _ => return false,
        }
        true
    }
    /// Starts a formula over the numbers above or beside the active cell.
    fn auto(&mut self, f: &str) {
        if let Some(e) = &mut self.edit {
            let t = if e.text.text.is_empty() {
                format!("={f}(")
            } else {
                format!("{f}(")
            };
            e.text.insert(&t);
            self.refocus = true;
            return;
        }
        let at = self.at();
        let s = self.sheet().clone();
        let num = |r: u32, c: u32| s.value(r, c).num().is_some();
        let sel = self.sel().last();
        if !sel.is_cell() && sel.r2 + 1 < MAX_ROWS && !sel.whole_cols() {
            // A selection of numbers gets its totals below.
            let cols: Vec<u32> = (sel.c1..=sel.c2)
                .filter(|c| (sel.r1..=sel.r2).any(|r| num(r, *c)))
                .collect();
            let last_empty = (sel.c1..=sel.c2).all(|c| s.is_empty_at(sel.r2, c));
            let (to, end) = if last_empty && sel.rows() > 1 {
                (sel.r2, sel.r2 - 1)
            } else {
                (sel.r2 + 1, sel.r2)
            };
            if !cols.is_empty() {
                self.change(|b, i| {
                    cols.iter().for_each(|c| {
                        _ = b.put(
                            i,
                            to,
                            *c,
                            &format!("={f}({})", range(sel.r1, *c, end, *c).name()),
                        )
                    })
                });
                return;
            }
        }
        let up = (0..at.r).rev().take_while(|r| num(*r, at.c)).last();
        let back = (0..at.c).rev().take_while(|c| num(at.r, *c)).last();
        let arg = match (up, back) {
            (Some(r), _) => range(r, at.c, at.r - 1, at.c).name(),
            (_, Some(c)) => range(at.r, c, at.r, at.c - 1).name(),
            _ => String::new(),
        };
        self.begin(Some(&format!("={f}({arg}")), false);
    }
    fn collapse(&mut self, cx: &mut Cx) {
        let at = self.at();
        let s = self.sheet();
        // The rows or columns grouped at the cell, or right after it where the heading of a group is.
        let find = |m: &std::collections::BTreeMap<u32, u8>, p: u32| {
            let from = if m.contains_key(&p) {
                p
            } else if m.contains_key(&(p + 1)) {
                p + 1
            } else {
                return None;
            };
            let level = m[&from];
            let mut a = from;
            while a > 0 && m.get(&(a - 1)).is_some_and(|l| *l >= level) {
                a -= 1;
            }
            let mut z = from;
            while m.get(&(z + 1)).is_some_and(|l| *l >= level) {
                z += 1;
            }
            Some((a, z))
        };
        let hit = find(&s.row_groups, at.r)
            .map(|x| (true, x))
            .or_else(|| find(&s.col_groups, at.c).map(|x| (false, x)));
        let Some((rows, (a, z))) = hit else {
            return cx.toast(cx.tr("There is no group here.", "لا توجد مجموعة هنا."));
        };
        let hidden = if rows {
            s.heights.full(a).hidden
        } else {
            s.widths.full(a).hidden
        };
        self.change(|b, i| b.hide(i, rows, a, z, !hidden));
        if !hidden && a > 0 {
            self.select(if rows {
                cell(a - 1, at.c)
            } else {
                cell(at.r, a - 1)
            });
        }
    }
    fn toggle_table(&mut self, cx: &mut Cx) {
        let at = self.at();
        let id = self.sheet().id;
        if let Some(name) = self.book().table_at(id, at.r, at.c).map(|t| t.name.clone()) {
            return self.change(|b, _| Arc::make_mut(&mut b.tables).retain(|t| t.name != name));
        }
        let g = self.region();
        if g.rows() < 2
            || self
                .book()
                .tables
                .iter()
                .any(|t| t.sheet == id && t.range.meets(&g))
            || self.sheet().merges.iter().any(|m| m.meets(&g))
        {
            return cx.toast(cx.tr(
                "Select a list without merged cells first.",
                "حدّد أولاً قائمة بلا خلايا مدمجة.",
            ));
        }
        let headers = self.has_header(g);
        let n = (1..)
            .find(|n| self.book().table(&format!("Table{n}")).is_none())
            .unwrap_or(1);
        self.change(|b, i| {
            Arc::make_mut(&mut b.tables).push(crate::engine::book::Table {
                name: format!("Table{n}").into(),
                sheet: id,
                range: g,
                headers,
                totals: false,
                style: "TableStyleMedium7".into(),
                stripes: true,
                col_stripes: false,
                first: false,
                last: false,
            });
            if headers && b.sheets[i].filter.is_none() {
                b.sheet_mut(i).filter = Some(Arc::new(Filter {
                    range: g,
                    cols: Default::default(),
                }));
            }
        });
        self.select_range(g);
    }
    pub fn toggle_ticks(&mut self, _cx: &mut Cx) {
        let at = self.at();
        let to = self.sheet().value(at.r, at.c) != Value::Bool(true);
        let sel = self.sel();
        self.change(|b, i| {
            let s = b.sheet_mut(i);
            for (r, c) in sel
                .ranges
                .iter()
                .flat_map(|g| s.cells_in(*g))
                .collect::<Vec<_>>()
            {
                if s.check_at(r, c).is_some_and(grid::is_tick_box) && s.formula(r, c).is_none() {
                    s.set_value(r, c, to.into());
                }
            }
        });
    }
    pub fn follow(&mut self, at: Cell, cx: &mut Cx) {
        let Some(l) = self.sheet().links.get(&at).cloned() else {
            return;
        };
        match l.url.strip_prefix('#') {
            Some(t) => _ = self.go_to(t, cx),
            None => cx.requests.push(Request::Link(l.url.to_string())),
        }
    }
}
/// Replaces the check on some cells and leaves it on the others.
pub fn set_check(s: &mut Sheet, ranges: &[Range], new: Option<Check>) {
    let v = Arc::make_mut(&mut s.checks);
    for k in v.iter_mut() {
        let mut keep = vec![];
        for g in &k.ranges {
            let mut parts = vec![*g];
            for cut in ranges {
                parts = parts.into_iter().flat_map(|p| subtract(p, *cut)).collect();
            }
            keep.extend(parts);
        }
        k.ranges = keep;
    }
    v.retain(|k| !k.ranges.is_empty());
    if let Some(mut k) = new {
        k.ranges = ranges.to_vec();
        v.push(k);
    }
}
pub fn subtract(g: Range, cut: Range) -> Vec<Range> {
    let Some(x) = g.intersect(&cut) else {
        return vec![g];
    };
    let mut out = vec![];
    if x.r1 > g.r1 {
        out.push(Range { r2: x.r1 - 1, ..g });
    }
    if x.r2 < g.r2 {
        out.push(Range { r1: x.r2 + 1, ..g });
    }
    if x.c1 > g.c1 {
        out.push(range(x.r1, g.c1, x.r2, x.c1 - 1));
    }
    if x.c2 < g.c2 {
        out.push(range(x.r1, x.c2 + 1, x.r2, g.c2));
    }
    out
}
