//! Menus, toolbar, context menu and everything they run.
use crate::{build::LINK, dialogs::*, editor::*, fonts, model::*, ops, templates};
use std::rc::Rc;
use warraq_ui::{
    edit::TextEdit,
    editor::{Cx, Request},
    theme::*,
    ui::*,
};
/// Shortcuts for the help dialog.
pub const KEYS: [(&str, &str, &str); 40] = [
    ("Ctrl+B", "Bold", "غامق"),
    ("Ctrl+I", "Italic", "مائل"),
    ("Ctrl+U", "Underline", "تسطير"),
    ("Ctrl+Shift+X", "Strikethrough", "يتوسطه خط"),
    ("Ctrl+\\", "Clear formatting", "مسح التنسيق"),
    ("Ctrl+Shift+.", "Increase font size", "تكبير الخط"),
    ("Ctrl+Shift+,", "Decrease font size", "تصغير الخط"),
    ("Ctrl+Alt+0", "Normal text", "نص عادي"),
    ("Ctrl+Alt+1 … 3", "Headings", "العناوين"),
    ("Ctrl+L", "Align left", "محاذاة لليسار"),
    ("Ctrl+E", "Center", "توسيط"),
    ("Ctrl+R", "Align right", "محاذاة لليمين"),
    ("Ctrl+J", "Justify", "ضبط"),
    ("Ctrl+Shift+L", "Bulleted list", "قائمة نقطية"),
    (
        "Tab",
        "Increase indent, or next cell",
        "زيادة المسافة البادئة أو الخلية التالية",
    ),
    (
        "Shift+Tab",
        "Decrease indent, or previous cell",
        "تقليل المسافة البادئة أو الخلية السابقة",
    ),
    ("Shift+Enter", "Line break", "سطر جديد في الفقرة نفسها"),
    ("Ctrl+Enter", "Page break", "فاصل صفحة"),
    ("Ctrl+K", "Link", "رابط"),
    ("Ctrl+Click", "Open link", "فتح الرابط"),
    ("Ctrl+Alt+F", "Footnote", "حاشية سفلية"),
    ("Ctrl+Z", "Undo", "تراجع"),
    ("Ctrl+Y", "Redo", "إعادة"),
    ("Ctrl+C", "Copy", "نسخ"),
    ("Ctrl+X", "Cut", "قص"),
    ("Ctrl+V", "Paste", "لصق"),
    ("Ctrl+Shift+V", "Paste as plain text", "لصق كنص عادي"),
    ("Ctrl+A", "Select all", "تحديد الكل"),
    ("Ctrl+F", "Find", "بحث"),
    ("Ctrl+H", "Find and replace", "بحث واستبدال"),
    ("F3", "Next match", "المطابقة التالية"),
    ("Shift+F3", "Previous match", "المطابقة السابقة"),
    ("Ctrl+Left / Right", "Move by word", "الانتقال كلمة كلمة"),
    ("Ctrl+Up / Down", "Move by paragraph", "الانتقال فقرة فقرة"),
    (
        "Ctrl+Home / End",
        "Start or end of document",
        "أول المستند أو آخره",
    ),
    ("Ctrl++", "Zoom in", "تكبير"),
    ("Ctrl+-", "Zoom out", "تصغير"),
    ("Ctrl+0", "Actual size", "الحجم الفعلي"),
    ("Shift+F10", "Context menu", "القائمة السياقية"),
    ("Ctrl+/", "Keyboard shortcuts", "اختصارات لوحة المفاتيح"),
];
const STYLES: [(&str, &str, &str, &str); 7] = [
    ("Normal", "Normal text", "نص عادي", "Ctrl+Alt+0"),
    ("Heading1", "Heading 1", "عنوان 1", "Ctrl+Alt+1"),
    ("Heading2", "Heading 2", "عنوان 2", "Ctrl+Alt+2"),
    ("Heading3", "Heading 3", "عنوان 3", "Ctrl+Alt+3"),
    ("Title", "Title", "عنوان رئيسي", ""),
    ("Subtitle", "Subtitle", "عنوان فرعي", ""),
    ("Quote", "Quote", "اقتباس", ""),
];
impl Midad {
    /// Styles offered in the toolbar: built-in ones and those of the file.
    fn style_names(&self, ar: bool) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = STYLES
            .iter()
            .map(|s| (s.0.to_owned(), if ar { s.2 } else { s.1 }.to_owned()))
            .collect();
        for d in &self.doc.styles.defs {
            let low = d.name.to_lowercase();
            if d.kind == StyleKind::Para
                && !v.iter().any(|x| x.0 == *d.id)
                && !low.starts_with("toc ")
                && !["header", "footer", "footnote text", "balloon text"].contains(&low.as_str())
                && v.len() < 60
            {
                v.push((d.id.to_string(), d.name.clone()))
            }
        }
        v
    }
    pub fn style_name(&self, id: &str, ar: bool) -> String {
        self.style_names(ar)
            .into_iter()
            .find(|s| s.0 == id)
            .map_or_else(
                || {
                    self.doc
                        .styles
                        .def(id)
                        .map_or(id.to_owned(), |d| d.name.clone())
                },
                |s| s.1,
            )
    }
    pub fn menu_bar(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        let l = |en: &str, a: &str| if ar { a } else { en }.to_owned();
        let k = self.look();
        let i = |c: &str, en: &str, a: &str| item(c, l(en, a));
        let pic = k.picture.is_some();
        let edit = vec![
            i("undo", "Undo", "تراجع")
                .key("Ctrl+Z")
                .icon("undo")
                .on(self.hist.can_undo()),
            i("redo", "Redo", "إعادة")
                .key("Ctrl+Y")
                .icon("redo")
                .on(self.hist.can_redo()),
            separator(),
            i("cut", "Cut", "قص")
                .key("Ctrl+X")
                .icon("cut")
                .on(self.has_sel()),
            i("copy", "Copy", "نسخ")
                .key("Ctrl+C")
                .icon("copy")
                .on(self.has_sel()),
            i("paste", "Paste", "لصق").key("Ctrl+V").icon("paste"),
            i("pastePlain", "Paste as plain text", "لصق كنص عادي").key("Ctrl+Shift+V"),
            separator(),
            i("selectall", "Select all", "تحديد الكل").key("Ctrl+A"),
            separator(),
            i("find", "Find…", "بحث…").key("Ctrl+F").icon("search"),
            i("replace", "Find and replace…", "بحث واستبدال…")
                .key("Ctrl+H")
                .icon("replace"),
            i("findNext", "Next match", "المطابقة التالية")
                .key("F3")
                .on(self.find.is_some()),
            i("findPrev", "Previous match", "المطابقة السابقة")
                .key("Shift+F3")
                .on(self.find.is_some()),
        ];
        let view = vec![
            i("layoutPrint", "Print layout", "تخطيط الطباعة").check(!self.web),
            i("layoutWeb", "Web layout", "تخطيط الويب").check(self.web),
            separator(),
            i("ruler", "Ruler", "المسطرة")
                .icon("ruler")
                .check(self.ruler),
            i("outline", "Document outline", "مخطط المستند")
                .icon("outline")
                .check(self.panel == Panel::Outline),
            i("comments", "Comments", "التعليقات")
                .icon("comment")
                .check(self.panel == Panel::Comments)
                .on(!self.doc.comments.is_empty()),
            separator(),
            i("zoomin", "Zoom in", "تكبير").key("Ctrl++").icon("zoomIn"),
            i("zoomout", "Zoom out", "تصغير")
                .key("Ctrl+-")
                .icon("zoomOut"),
            i("zoomreset", "Actual size", "الحجم الفعلي").key("Ctrl+0"),
            i("zoomFit", "Fit width", "ملاءمة العرض").icon("fitW"),
        ];
        let hf = matches!(self.story, Story::Hf(_));
        let toc = self.toc_range().is_some();
        let insert = vec![
            i("link", "Link…", "رابط…").key("Ctrl+K").icon("link"),
            i("picture", "Picture…", "صورة…").icon("image"),
            i("table", "Table…", "جدول…").icon("table"),
            i("pageBreak", "Page break", "فاصل صفحة")
                .key("Ctrl+Enter")
                .icon("pageBreak")
                .on(!k.cell && self.story == Story::Body),
            submenu(
                l("Section break", "فاصل مقطع"),
                vec![
                    i("section", "Next page", "الصفحة التالية").arg("next"),
                    i("section", "Continuous", "متصل").arg("continuous"),
                ],
            )
            .on(!k.cell && self.story == Story::Body),
            separator(),
            i("editHeader", "Edit header", "تعديل الترويسة").icon("pageHeader"),
            i("editFooter", "Edit footer", "تعديل التذييل").icon("pageFooter"),
            i("pageNumber", "Page number", "رقم الصفحة").icon("pageNum"),
            i("pageCount", "Number of pages", "عدد الصفحات").on(hf),
            separator(),
            i("footnote", "Footnote", "حاشية سفلية")
                .key("Ctrl+Alt+F")
                .icon("note")
                .on(self.story == Story::Body),
            if toc {
                i("toc", "Update table of contents", "تحديث جدول المحتويات").icon("refresh")
            } else {
                i("toc", "Table of contents", "جدول المحتويات")
                    .icon("outline")
                    .on(self.story == Story::Body && !k.cell)
            },
            separator(),
            i("dateGreg", "Date", "التاريخ الميلادي").icon("calendar"),
            i("dateHijri", "Hijri date", "التاريخ الهجري").icon("calendar"),
            i("time", "Time", "الوقت"),
            i("specialChars", "Special characters…", "رموز خاصة…").icon("lang"),
        ];
        let res = &k.res;
        use warraq_ui::text::Align as A;
        let (left, right) = if res.rtl {
            (A::End, A::Start)
        } else {
            (A::Start, A::End)
        };
        let lh = |v: f32, en: &str, a: &str| {
            i("lineHeight", en, a)
                .arg(v.to_string())
                .check(matches!(res.line, Spacing::Times(k) if (k - v).abs() < 0.01))
        };
        let p = self.para_at(&self.sel().0.path);
        let dir = p.and_then(|p| p.fmt.rtl);
        let format = vec![
            submenu(
                l("Text", "النص"),
                vec![
                    i("bold", "Bold", "غامق")
                        .key("Ctrl+B")
                        .check(k.style.weight >= 600),
                    i("italic", "Italic", "مائل")
                        .key("Ctrl+I")
                        .check(k.style.italic),
                    i("underline", "Underline", "تسطير")
                        .key("Ctrl+U")
                        .check(k.style.underline),
                    i("strike", "Strikethrough", "يتوسطه خط")
                        .key("Ctrl+Shift+X")
                        .check(k.style.strike),
                    i("superscript", "Superscript", "رمز علوي").check(k.style.script > 0),
                    i("subscript", "Subscript", "رمز سفلي").check(k.style.script < 0),
                    separator(),
                    i("sizeUp", "Increase font size", "تكبير الخط").key("Ctrl+Shift+."),
                    i("sizeDown", "Decrease font size", "تصغير الخط").key("Ctrl+Shift+,"),
                    separator(),
                    i("case", "UPPERCASE", "أحرف كبيرة").arg("upper"),
                    i("case", "lowercase", "أحرف صغيرة").arg("lower"),
                    i("case", "Capitalize Each Word", "تكبير أول كل كلمة").arg("title"),
                    i("case", "Sentence case", "أول الجملة كبير").arg("sentence"),
                ],
            )
            .icon("textColor"),
            submenu(
                l("Paragraph style", "نمط الفقرة"),
                STYLES
                    .iter()
                    .map(|s| i("style", s.1, s.2).arg(s.0).key(s.3).check(*k.id == *s.0))
                    .collect(),
            )
            .icon("heading"),
            submenu(
                l("Align", "محاذاة"),
                vec![
                    i("align", "Align left", "محاذاة لليسار")
                        .arg("left")
                        .key("Ctrl+L")
                        .check(res.align == left),
                    i("align", "Center", "توسيط")
                        .arg("center")
                        .key("Ctrl+E")
                        .check(res.align == A::Center),
                    i("align", "Align right", "محاذاة لليمين")
                        .arg("right")
                        .key("Ctrl+R")
                        .check(res.align == right),
                    i("align", "Justify", "ضبط")
                        .arg("justify")
                        .key("Ctrl+J")
                        .check(res.align == A::Justify),
                ],
            )
            .icon("alignLeft"),
            submenu(
                l("Direction", "الاتجاه"),
                vec![
                    i("dir", "Right-to-left", "من اليمين لليسار")
                        .arg("rtl")
                        .check(dir == Some(true)),
                    i("dir", "Left-to-right", "من اليسار لليمين")
                        .arg("ltr")
                        .check(dir == Some(false)),
                    i("dir", "Direction from the text", "الاتجاه حسب النص")
                        .arg("auto")
                        .check(dir.is_none()),
                ],
            )
            .icon("rtl"),
            submenu(
                l("Lists", "القوائم"),
                [
                    vec![i("list", "Bulleted list", "قائمة نقطية")
                        .arg("bullet")
                        .key("Ctrl+Shift+L")],
                    lists(ar),
                    vec![
                        separator(),
                        i("indentMore", "Increase indent", "زيادة المسافة البادئة")
                            .icon("indentMore"),
                        i("indentLess", "Decrease indent", "تقليل المسافة البادئة")
                            .icon("indentLess"),
                        i("restart", "Restart numbering", "بدء الترقيم من جديد")
                            .on(k.list.as_deref().is_some_and(|l| l != "bullet")),
                    ],
                ]
                .concat(),
            )
            .icon("bulletList"),
            submenu(
                l("Spacing", "التباعد"),
                vec![
                    lh(1., "Single", "مفرد"),
                    lh(1.15, "1.15", "١٫١٥"),
                    lh(1.5, "1.5", "١٫٥"),
                    lh(2., "Double", "مزدوج"),
                    separator(),
                    i(
                        "spaceBefore",
                        "Add space before paragraph",
                        "إضافة مسافة قبل الفقرة",
                    ),
                    i(
                        "spaceAfter",
                        "Add space after paragraph",
                        "إضافة مسافة بعد الفقرة",
                    ),
                    i(
                        "spaceClear",
                        "Remove paragraph spacing",
                        "إزالة مسافات الفقرة",
                    ),
                ],
            )
            .icon("lineSpacing"),
            separator(),
            i("paragraph", "Paragraph…", "الفقرة…").icon("alignJustify"),
            i("pageSetup", "Page setup…", "إعداد الصفحة…").icon("sliders"),
            submenu(l("Picture", "الصورة"), pic_items(ar, self))
                .icon("image")
                .on(pic),
            separator(),
            i("painter", "Copy formatting", "نسخ التنسيق")
                .icon("painter")
                .check(self.painter.is_some()),
            i(
                "painterApply",
                "Apply copied formatting",
                "تطبيق التنسيق المنسوخ",
            )
            .on(self.painter.is_some()),
            i("clearFormat", "Clear formatting", "مسح التنسيق")
                .key("Ctrl+\\")
                .icon("clearFmt"),
        ];
        let mut table = vec![
            i("table", "Insert table…", "إدراج جدول…").icon("table"),
            separator(),
        ];
        table.extend(table_items(ar, self, &k));
        let tools = vec![
            i("stats", "Word count…", "عدد الكلمات…").icon("sigma"),
            i("spell", "Check spelling", "التدقيق الإملائي").check(!self.spell.off),
            separator(),
            i(
                "digits",
                "Use Arabic-Indic digits (١٢٣)",
                "استخدام الأرقام العربية (١٢٣)",
            )
            .arg("ar"),
            i(
                "digits",
                "Use Western digits (123)",
                "استخدام الأرقام الغربية (123)",
            )
            .arg("en"),
            separator(),
            i("changes", "Accept all changes", "قبول كل التغييرات")
                .arg("accept")
                .icon("check")
                .on(self.has_changes()),
            i("changes", "Reject all changes", "رفض كل التغييرات")
                .arg("reject")
                .icon("close")
                .on(self.has_changes()),
            separator(),
            i(
                "shortcuts",
                "Midad keyboard shortcuts",
                "اختصارات لوحة المفاتيح في مداد",
            )
            .key("Ctrl+/")
            .icon("keys"),
        ];
        vec![
            (l("Edit", "تحرير"), edit),
            (l("View", "عرض"), view),
            (l("Insert", "إدراج"), insert),
            (l("Format", "تنسيق"), format),
            (l("Table", "جدول"), table),
            (l("Tools", "أدوات"), tools),
        ]
    }
    pub fn tool_items(&self, ar: bool, w: f32) -> Vec<ToolItem> {
        let l = |en: &str, a: &str| if ar { a } else { en }.to_owned();
        let k = self.look();
        let res = &k.res;
        let b = |c: &str, en: &str, a: &str, icon: &'static str| item(c, l(en, a)).icon(icon);
        use warraq_ui::text::Align as A;
        use ToolItem::*;
        let (left, right) = if res.rtl {
            (A::End, A::Start)
        } else {
            (A::Start, A::End)
        };
        let narrow = w < 700.;
        thread_local!(static FONTS: Rc<Vec<String>> = Rc::new(font_menu()));
        let sizes: Vec<String> = fonts::SIZES.iter().map(|s| digits(s, ar)).collect();
        let pt = (k.style.size / PT * 10.).round() / 10.;
        let align = |a: &str, en: &str, x: &str, icon, on: bool| {
            Button(b("align", en, x, icon).arg(a).check(on))
        };
        let mut v = vec![
            Button(
                b("undo", "Undo", "تراجع", "undo")
                    .key("Ctrl+Z")
                    .on(self.hist.can_undo()),
            ),
            Button(
                b("redo", "Redo", "إعادة", "redo")
                    .key("Ctrl+Y")
                    .on(self.hist.can_redo()),
            ),
            Button(
                b("painter", "Copy formatting", "نسخ التنسيق", "painter")
                    .check(self.painter.is_some()),
            ),
            Sep,
            Combo {
                cmd: "styleName".into(),
                tip: l("Paragraph style", "نمط الفقرة"),
                value: self.style_name(&k.id, ar),
                width: if narrow { 96. } else { 124. },
                options: Rc::new(self.style_names(ar).into_iter().map(|s| s.1).collect()),
                fonts: false,
            },
            Combo {
                cmd: "font".into(),
                tip: l("Font", "الخط"),
                value: k.style.family.to_string(),
                width: if narrow { 100. } else { 134. },
                options: FONTS.with(|f| f.clone()),
                fonts: true,
            },
            Combo {
                cmd: "size".into(),
                tip: l("Font size", "حجم الخط"),
                value: digits(pt, ar),
                width: 58.,
                options: Rc::new(sizes),
                fonts: false,
            },
            Sep,
            Button(
                b("bold", "Bold", "غامق", "bold")
                    .key("Ctrl+B")
                    .check(k.style.weight >= 600),
            ),
            Button(
                b("italic", "Italic", "مائل", "italic")
                    .key("Ctrl+I")
                    .check(k.style.italic),
            ),
            Button(
                b("underline", "Underline", "تسطير", "underline")
                    .key("Ctrl+U")
                    .check(k.style.underline),
            ),
            Button(
                b("strike", "Strikethrough", "يتوسطه خط", "strike")
                    .key("Ctrl+Shift+X")
                    .check(k.style.strike),
            ),
            Color {
                cmd: "color".into(),
                tip: l("Text colour", "لون النص"),
                icon: "textColor",
                value: Some(k.style.color.unwrap_or(warraq_ui::theme::Color::BLACK)),
                clearable: true,
            },
            Color {
                cmd: "highlight".into(),
                tip: l("Highlight", "تمييز"),
                icon: "highlighter",
                value: k.style.highlight,
                clearable: true,
            },
            Sep,
            align(
                "left",
                "Align left",
                "محاذاة لليسار",
                "alignLeft",
                res.align == left,
            ),
            align(
                "center",
                "Center",
                "توسيط",
                "alignCenter",
                res.align == A::Center,
            ),
            align(
                "right",
                "Align right",
                "محاذاة لليمين",
                "alignRight",
                res.align == right,
            ),
            align(
                "justify",
                "Justify",
                "ضبط",
                "alignJustify",
                res.align == A::Justify,
            ),
            Button(
                b("dir", "Right-to-left", "من اليمين لليسار", "rtl")
                    .arg("rtl")
                    .check(res.rtl),
            ),
            Button(
                b("dir", "Left-to-right", "من اليسار لليمين", "ltr")
                    .arg("ltr")
                    .check(!res.rtl),
            ),
            Sep,
            Button(
                b("list", "Bulleted list", "قائمة نقطية", "bulletList")
                    .arg("bullet")
                    .check(k.list.as_deref() == Some("bullet")),
            ),
            Button(
                b("list", "Numbered list", "قائمة مرقمة", "numberList")
                    .arg("number")
                    .check(k.list.as_deref().is_some_and(|l| l != "bullet")),
            ),
            Menu({
                let mut m = b("", "List style", "نمط القائمة", "arabicList");
                m.sub = lists(ar);
                m
            }),
            Button(b(
                "indentLess",
                "Decrease indent",
                "تقليل المسافة البادئة",
                "indentLess",
            )),
            Button(b(
                "indentMore",
                "Increase indent",
                "زيادة المسافة البادئة",
                "indentMore",
            )),
            Menu({
                let mut m = b("", "Line spacing", "تباعد الأسطر", "lineSpacing");
                let on = |v: f32| matches!(res.line, Spacing::Times(k) if (k - v).abs() < 0.01);
                m.sub = [
                    (1., "Single", "مفرد"),
                    (1.15, "1.15", "١٫١٥"),
                    (1.5, "1.5", "١٫٥"),
                    (2., "Double", "مزدوج"),
                ]
                .map(|(v, en, a)| item("lineHeight", l(en, a)).arg(v.to_string()).check(on(v)))
                .to_vec();
                m.sub.extend([
                    separator(),
                    item(
                        "spaceBefore",
                        l("Add space before paragraph", "إضافة مسافة قبل الفقرة"),
                    ),
                    item(
                        "spaceAfter",
                        l("Add space after paragraph", "إضافة مسافة بعد الفقرة"),
                    ),
                    item(
                        "spaceClear",
                        l("Remove paragraph spacing", "إزالة مسافات الفقرة"),
                    ),
                    separator(),
                    item("paragraph", l("Paragraph…", "الفقرة…")),
                ]);
                m
            }),
            Sep,
            Button(
                b("link", "Link", "رابط", "link")
                    .key("Ctrl+K")
                    .check(k.link.is_some()),
            ),
            Button(b("picture", "Picture", "صورة", "image")),
            Button(b("table", "Table", "جدول", "table")),
            Button(
                b("pageBreak", "Page break", "فاصل صفحة", "pageBreak")
                    .key("Ctrl+Enter")
                    .on(!k.cell && self.story == Story::Body),
            ),
            Button(b("footnote", "Footnote", "حاشية سفلية", "note").on(self.story == Story::Body)),
            Sep,
            Button(b("clearFormat", "Clear formatting", "مسح التنسيق", "clearFmt").key("Ctrl+\\")),
            Button(b("find", "Find", "بحث", "search").key("Ctrl+F")),
        ];
        // Tools for a picture or a table come first, where they are needed.
        let mut ctx = vec![];
        if let Some(p) = k.picture.as_ref().and_then(|p| self.doc.picture(p.1)) {
            for (a, en, x, icon, w) in wraps() {
                ctx.push(Button(b("picWrap", en, x, icon).arg(a).check(p.wrap == w)))
            }
            ctx.push(Button(
                b("picCrop", "Crop", "اقتصاص", "crop").check(self.crop),
            ));
            ctx.push(Button(b(
                "pictureProps",
                "Picture details",
                "تفاصيل الصورة",
                "sliders",
            )));
            ctx.push(Sep)
        } else if k.cell {
            ctx.extend([
                Button(b("t", "Insert row below", "إدراج صف أسفل", "insertRow").arg("rowBelow")),
                Button(
                    b("t", "Insert column after", "إدراج عمود بعد", "insertCol").arg("colAfter"),
                ),
                Button(
                    b("t", "Merge cells", "دمج الخلايا", "merge")
                        .arg("merge")
                        .on(k.cells),
                ),
                Button(
                    b("t", "Split merged cell", "فصل الخلية المدمجة", "unmerge")
                        .arg("split")
                        .on(k.merged),
                ),
                Color {
                    cmd: "shade".into(),
                    tip: l("Cell shading", "تظليل الخلية"),
                    icon: "fill",
                    value: None,
                    clearable: true,
                },
                Menu({
                    let mut m = b("", "Table", "الجدول", "borders");
                    m.sub = table_items(ar, self, &k);
                    m
                }),
                Sep,
            ])
        }
        v.splice(4..4, ctx);
        v
    }
    pub fn context(&self, ar: bool) -> Vec<Item> {
        let l = |en: &str, a: &str| if ar { a } else { en }.to_owned();
        let i = |c: &str, en: &str, a: &str| item(c, l(en, a));
        let k = self.look();
        let mut v = vec![];
        if let Some((w, hints)) = &self.spell.hints {
            match hints {
                None => {
                    v.push(i("", "Looking for suggestions…", "جارٍ البحث عن اقتراحات…").on(false))
                }
                Some(h) if h.is_empty() => {
                    v.push(i("", "No suggestions", "لا توجد اقتراحات").on(false))
                }
                Some(h) => v.extend(h.iter().map(|h| item("correct", h.clone()).arg(h.clone()))),
            }
            v.extend([
                separator(),
                i("ignore", "Ignore", "تجاهل").arg(w.clone()),
                i("learn", "Add to dictionary", "إضافة إلى القاموس").arg(w.clone()),
                separator(),
            ])
        }
        v.extend([
            i("cut", "Cut", "قص")
                .key("Ctrl+X")
                .icon("cut")
                .on(self.has_sel()),
            i("copy", "Copy", "نسخ")
                .key("Ctrl+C")
                .icon("copy")
                .on(self.has_sel()),
            i("paste", "Paste", "لصق").key("Ctrl+V").icon("paste"),
            i("pastePlain", "Paste as plain text", "لصق كنص عادي").key("Ctrl+Shift+V"),
        ]);
        if k.picture.is_some() {
            v.push(separator());
            v.extend(pic_items(ar, self))
        } else {
            v.push(separator());
            if k.link.is_some() {
                v.extend([
                    i("openLink", "Open link", "فتح الرابط").icon("link"),
                    i("link", "Edit link…", "تعديل الرابط…").key("Ctrl+K"),
                    i("unlink", "Remove link", "إزالة الرابط"),
                ])
            } else {
                v.push(i("link", "Link…", "رابط…").key("Ctrl+K").icon("link"))
            }
            v.push(i("paragraph", "Paragraph…", "الفقرة…"))
        }
        if k.cell {
            v.push(separator());
            v.push(submenu(l("Table", "الجدول"), table_items(ar, self, &k)).icon("table"))
        }
        v
    }
    /// Runs a command. Returns false when it is unknown.
    pub fn run(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool {
        let base = {
            let id = self.look().id;
            self.doc.styles.get(&id).latin.clone()
        };
        let body = self.story == Story::Body;
        match cmd {
            "undo" => self.undo(),
            "redo" => self.redo(),
            "cut" => {
                if self.copy() {
                    self.edit(0, |e| e.remove())
                }
            }
            "copy" => {
                self.copy();
            }
            "paste" => self.paste(false, cx),
            "pastePlain" => self.paste(true, cx),
            "selectall" => self.select_all(),
            "find" => self.open_find(false),
            "replace" => self.open_find(true),
            "findNext" => self.next_hit(true),
            "findPrev" => self.next_hit(false),
            "zoomin" | "zoomout" => {
                let k = if cmd == "zoomin" { 1.1 } else { 1. / 1.1 };
                let c = self.view.center();
                self.zoom_to(self.zoom * k, c)
            }
            "zoomreset" => {
                let c = self.view.center();
                self.zoom_to(1., c)
            }
            "zoomFit" => self.fit_width(),
            "layoutPrint" | "layoutWeb" => {
                let web = cmd == "layoutWeb";
                if web != self.web {
                    if web {
                        self.leave_story()
                    }
                    self.web = web;
                    self.dirty = true;
                    self.scroll = pt(0., 0.);
                    self.reveal = true
                }
            }
            "ruler" => self.ruler = !self.ruler,
            "outline" | "comments" => {
                let p = if cmd == "outline" {
                    Panel::Outline
                } else {
                    Panel::Comments
                };
                self.panel = if self.panel == p { Panel::None } else { p }
            }
            "bold" => {
                let on = !self.all_style(|s| s.weight >= 600);
                self.style(|s, _| s.weight = if on { 700 } else { 400 })
            }
            "italic" => {
                let on = !self.all_style(|s| s.italic);
                self.style(|s, _| s.italic = on)
            }
            "underline" => {
                let on = !self.all_style(|s| s.underline);
                self.style(|s, _| s.underline = on)
            }
            "strike" => {
                let on = !self.all_style(|s| s.strike);
                self.style(|s, _| s.strike = on)
            }
            "superscript" | "subscript" => {
                let k = if cmd == "superscript" { 1 } else { -1 };
                let on = !self.all_style(|s| s.script == k);
                self.style(|s, _| s.script = if on { k } else { 0 })
            }
            "color" => {
                let c = Color::parse(arg);
                self.style(|s, _| {
                    s.color = c.or(if s.link.is_some() {
                        Some(rgb(LINK))
                    } else {
                        base.color
                    })
                })
            }
            "highlight" => {
                let c = Color::parse(arg);
                self.style(|s, _| s.highlight = c)
            }
            "font" => match fonts::clean(arg) {
                Some(f) => self.style(|s, _| s.family = f.clone()),
                None => return true,
            },
            "size" => {
                let s: String = arg
                    .chars()
                    .map(|c| match c {
                        '٠'..='٩' => (b'0' + (c as u32 - 0x660) as u8) as char,
                        '٫' | ',' => '.',
                        c => c,
                    })
                    .collect();
                match s
                    .trim()
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (1. ..=1638.).contains(v))
                {
                    Some(v) => {
                        let v = (v * 2.).round() / 2. * PT;
                        self.style(|s, _| s.size = v)
                    }
                    None => {
                        cx.toast(cx.tr("Type a size from 1 to 1638.", "اكتب حجماً من 1 إلى 1638."))
                    }
                }
            }
            "sizeUp" | "sizeDown" => {
                let up = cmd == "sizeUp";
                self.style(|s, _| {
                    let p = s.size / PT;
                    let n = if up {
                        fonts::SIZES
                            .iter()
                            .copied()
                            .find(|v| *v > p + 0.01)
                            .unwrap_or(p + 4.)
                    } else {
                        fonts::SIZES
                            .iter()
                            .rev()
                            .copied()
                            .find(|v| *v < p - 0.01)
                            .unwrap_or((p - 1.).max(1.))
                    };
                    s.size = n * PT
                })
            }
            "clearFormat" => self.clear_format(),
            "case" => {
                let arg = arg.to_owned();
                // Whether the next letter starts a word or a sentence, across style runs.
                let mut fresh = true;
                self.map_text(false, |t, start| {
                    if start {
                        fresh = true
                    }
                    match arg.as_str() {
                        "upper" => t.to_uppercase(),
                        "lower" => t.to_lowercase(),
                        k => {
                            let mut o = String::with_capacity(t.len());
                            for c in t.chars() {
                                if c.is_alphabetic() {
                                    if fresh {
                                        o.extend(c.to_uppercase())
                                    } else {
                                        o.extend(c.to_lowercase())
                                    }
                                    fresh = false
                                } else {
                                    o.push(c);
                                    fresh = match k {
                                        "title" => !matches!(c, '\'' | '’') && !c.is_numeric(),
                                        _ => fresh || matches!(c, '.' | '!' | '?' | '؟'),
                                    }
                                }
                            }
                            o
                        }
                    }
                });
            }
            "digits" => {
                let ar = arg == "ar";
                let done = self.map_text(true, |t, _| {
                    t.chars()
                        .map(|c| match c {
                            '0'..='9' if ar => char::from_u32(0x660 + c as u32 - 48).unwrap_or(c),
                            '٠'..='٩' | '۰'..='۹' if !ar => {
                                (b'0' + (c as u32 & 15) as u8) as char
                            }
                            c => c,
                        })
                        .collect()
                });
                cx.toast(if done {
                    cx.tr("Digits changed.", "تم تغيير الأرقام.")
                } else {
                    cx.tr("No digits to change.", "لا توجد أرقام لتغييرها.")
                })
            }
            "painter" => {
                self.painter = match self.painter {
                    Some(_) => None,
                    None => {
                        let f = self
                            .para_at(&self.sel().0.path)
                            .map(|p| p.fmt.clone())
                            .unwrap_or_default();
                        Some((ops::clean(&self.caret_style()), f))
                    }
                }
            }
            "painterApply" => self.paint_format(),
            "style" => self.set_style(arg),
            "styleName" => {
                let id = [false, true].iter().find_map(|ar| {
                    self.style_names(*ar)
                        .into_iter()
                        .find(|s| s.1.eq_ignore_ascii_case(arg.trim()))
                });
                match id {
                    Some(s) => self.set_style(&s.0),
                    None => cx
                        .toast(cx.tr("There is no style with this name.", "لا يوجد نمط بهذا الاسم.")),
                }
            }
            "align" => self.set_align(arg),
            "dir" => {
                let v = match arg {
                    "rtl" => Some(true),
                    "ltr" => Some(false),
                    _ => None,
                };
                self.fmt(|f| f.rtl = v)
            }
            "list" => self.toggle_list(arg),
            "restart" => {
                let Some(l) = self.look().res.list else {
                    return true;
                };
                let Some(n) = self.doc.num(l.num).cloned() else {
                    return true;
                };
                // This item and the ones after it move to a copy of the list.
                self.edit(0, |e| {
                    let id = e.doc.nums.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                    let group = e.doc.nums.iter().map(|n| n.group).max().unwrap_or(0) + 1;
                    std::sync::Arc::make_mut(&mut e.doc.nums).push(Num {
                        id,
                        saved: false,
                        group,
                        ..n
                    });
                    let mut p = Some(e.sel().0.path);
                    while let Some(path) = p {
                        if let Some(q) = para_mut(e.doc.story_mut(e.story), &path) {
                            if let Some(x) = &mut q.fmt.list {
                                if x.num == l.num {
                                    x.num = id
                                }
                            }
                        }
                        p = step_para(e.blocks(), &path, true)
                    }
                })
            }
            "indentMore" => self.indent(1),
            "indentLess" => self.indent(-1),
            "lineHeight" => {
                if let Ok(v) = arg.parse::<f32>() {
                    self.fmt(|f| f.line = Some(Spacing::Times(v)))
                }
            }
            "spaceBefore" => self.fmt(|f| f.before = Some(12. * PT)),
            "spaceAfter" => self.fmt(|f| f.after = Some(12. * PT)),
            "spaceClear" => self.fmt(|f| {
                f.before = Some(0.);
                f.after = Some(0.)
            }),
            "paragraph" => self.dialog = Some(self.para_form()),
            "pageSetup" => self.dialog = Some(self.page_form()),
            "link" => {
                let r = self.link_range();
                let url = r
                    .as_ref()
                    .and_then(|_| self.look().link)
                    .unwrap_or_default();
                let had = r.is_some();
                self.dialog = Some(Dialog::Link {
                    url: TextEdit::all(&*url),
                    text: TextEdit::new(""),
                    had,
                    sel: self.has_sel() || had,
                })
            }
            "unlink" => self.set_link(None, None),
            "openLink" => {
                if let Some(l) = self.look().link {
                    self.open_link(&l, cx)
                }
            }
            "picture" | "picReplace" => {
                self.picking = cmd == "picReplace";
                cx.requests.push(Request::PickFile {
                    tag: "midad-picture",
                    title: cx.tr("Choose a picture", "اختر صورة").into(),
                    exts: vec!["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"],
                })
            }
            "pictureProps" => self.dialog = self.picture_form(),
            "picWrap" => {
                if let Some(w) = wraps().iter().find(|w| w.0 == arg) {
                    self.set_picture(|p| set_wrap(p, w.4))
                }
            }
            "picCrop" => self.crop = !self.crop && self.picture().is_some(),
            "picReset" => self.set_picture(|p| {
                if let Some((w, h)) = crate::build::dims(&p.data) {
                    p.crop = [0.; 4];
                    p.rot = 0.;
                    p.h = p.w * h as f32 / w.max(1) as f32
                }
            }),
            "picDelete" => {
                if self.picture().is_some() {
                    self.edit(0, |e| e.remove())
                }
            }
            "table" => self.dialog = Some(Dialog::Table { rows: 3, cols: 3 }),
            "pageBreak" if body && self.table_at().is_none() => {
                let end = self
                    .para_at(&self.head.path)
                    .is_some_and(|p| p.len() == self.head.byte);
                self.insert_text("\u{c}", 0);
                if end {
                    self.enter()
                }
            }
            "section" if body && self.table_at().is_none() => {
                let (_, s) = self.section_here();
                let kind = if arg == "continuous" {
                    SectionBreak::Continuous
                } else {
                    SectionBreak::NextPage
                };
                self.edit(0, |e| {
                    e.remove();
                    let a = e.head.clone();
                    // The rest of the old section keeps its break in the next paragraph.
                    e.head = ops::split(e.doc.story_mut(Story::Body), &a);
                    e.anchor = e.head.clone();
                    if let Some(p) = para_mut(e.doc.story_mut(Story::Body), &a.path) {
                        p.fmt.section = Some(s.clone())
                    }
                    let (i, _) = e.section_here();
                    e.section_mut(Some(i), |s| s.kind = kind)
                })
            }
            "editHeader" => self.enter_hf(true, self.near),
            "editFooter" => self.enter_hf(false, self.near),
            "hfClose" => self.leave_story(),
            "pageNumber" => {
                if body {
                    self.relayout(None);
                    self.enter_hf(false, self.near);
                    let empty = self.blocks().len() == 1
                        && matches!(&self.blocks()[0], Block::Para(p) if p.is_empty());
                    if empty {
                        self.set_align("center")
                    }
                }
                self.insert_object(Obj::PageNumber)
            }
            "pageCount" => self.insert_object(Obj::PageCount),
            "footnote" => self.insert_footnote(),
            "toc" => self.insert_toc(),
            "dateGreg" => self.insert_text(&templates::gregorian(cx.ar), 0),
            "dateHijri" => match templates::hijri(cx.ar) {
                Some(s) => self.insert_text(&s, 0),
                None => cx.toast(cx.tr(
                    "Windows did not provide the Hijri calendar on this device.",
                    "لم يوفّر ويندوز التقويم الهجري على هذا الجهاز.",
                )),
            },
            "time" => self.insert_text(&templates::time(cx.ar), 0),
            "specialChars" => self.dialog = Some(Dialog::Chars),
            "stats" => {
                self.relayout(None);
                self.dialog = Some(self.stats())
            }
            "spell" => self.spell.off = !self.spell.off,
            "correct" => self.correct(arg),
            "ignore" => self.spell.ignore(arg),
            "learn" => self.spell.learn(arg, cx),
            "changes" => self.resolve_changes(arg == "accept"),
            "shortcuts" => self.dialog = Some(Dialog::Keys),
            "shade" => {
                let c = Color::parse(arg);
                self.each_cell(|x, _| x.shade = c)
            }
            "tableProps" => self.dialog = self.table_form(),
            "t" => return self.table_op(arg),
            "pageBreak" | "section" => {}
            _ => return false,
        }
        if !matches!(cmd, "find" | "replace" | "copy") && self.dialog.is_none() {
            self.focus = true
        }
        self.blink = std::time::Instant::now();
        true
    }
    fn table_op(&mut self, op: &str) -> bool {
        self.focus = true;
        match op {
            "rowAbove" => self.table_edit(|t, r, c| {
                ops::insert_row(t, r.0, r.0);
                Some((r.0, ops::cell_at(&t.rows[r.0], c.0).unwrap_or(0)))
            }),
            "rowBelow" => self.table_edit(|t, r, c| {
                ops::insert_row(t, r.1 + 1, r.1);
                Some((r.1 + 1, ops::cell_at(&t.rows[r.1 + 1], c.0).unwrap_or(0)))
            }),
            "colBefore" => self.table_edit(|t, r, c| {
                ops::insert_col(t, c.0);
                Some((r.0, ops::cell_at(&t.rows[r.0], c.0).unwrap_or(0)))
            }),
            "colAfter" => self.table_edit(|t, r, c| {
                ops::insert_col(t, c.1 + 1);
                Some((r.0, ops::cell_at(&t.rows[r.0], c.1 + 1).unwrap_or(0)))
            }),
            "delRow" => {
                self.table_edit(|t, r, _| ops::delete_rows(t, r.0, r.1).then_some((r.0, 0)))
            }
            "delCol" => self.table_edit(|t, r, c| {
                ops::delete_cols(t, c.0, c.1).then(|| {
                    let row = r.0.min(t.rows.len() - 1);
                    (
                        row,
                        ops::cell_at(&t.rows[row], c.0).unwrap_or(t.rows[row].cells.len() - 1),
                    )
                })
            }),
            "delTable" => self.table_edit(|_, _, _| None),
            "merge" => {
                let s = self.span();
                self.table_edit(|t, _, _| Some(ops::merge(t, &s)))
            }
            "split" => {
                if let Some((_, r, c)) = self.table_at() {
                    self.table_edit(|t, _, _| {
                        ops::split_cell(t, r, c);
                        Some((r, c))
                    })
                }
            }
            "header" => self.table_edit(|t, r, _| {
                t.rows[0].header = !t.rows[0].header;
                Some((r.0, 0))
            }),
            "borders" => self.table_edit(|t, r, _| {
                let none = t
                    .rows
                    .iter()
                    .flat_map(|r| &r.cells)
                    .all(|c| c.borders.iter().all(|b| b.kind == LineKind::None));
                let e = if none {
                    edge(0.5, rgb(0x7f7f7f))
                } else {
                    NO_EDGE
                };
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    c.borders = [e; 4];
                    edited(&mut c.src)
                }
                Some((r.0, 0))
            }),
            "equalize" => self.table_edit(|t, r, _| {
                let w = t.cols.iter().sum::<f32>() / t.cols.len().max(1) as f32;
                t.cols.fill(w);
                Some((r.0, 0))
            }),
            "vtop" => self.each_cell(|c, _| c.valign = 0),
            "vmiddle" => self.each_cell(|c, _| c.valign = 1),
            "vbottom" => self.each_cell(|c, _| c.valign = 2),
            "rtl" | "ltr" => self.table_edit(|t, r, _| {
                t.rtl = op == "rtl";
                Some((r.0, 0))
            }),
            _ => return false,
        }
        true
    }
}
fn font_menu() -> Vec<String> {
    let g = warraq_ui::gfx::gfx();
    let mut v: Vec<String> = fonts::MENU.iter().map(|s| (*s).to_owned()).collect();
    let mut rest: Vec<String> = g
        .families()
        .into_iter()
        .filter(|f| !v.contains(f) && !f.starts_with('@'))
        .collect();
    rest.sort();
    v.extend(rest);
    v
}
type Wrap = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    ImgWrap,
);
fn wraps() -> [Wrap; 5] {
    [
        (
            "inline",
            "In line with text",
            "ضمن سطر النص",
            "wrapInline",
            ImgWrap::Inline,
        ),
        (
            "square",
            "Text around",
            "النص حولها",
            "wrapLeft",
            ImgWrap::Square,
        ),
        (
            "top",
            "Break text above and below",
            "النص أعلى الصورة وأسفلها",
            "wrapCenter",
            ImgWrap::TopBottom,
        ),
        ("behind", "Behind text", "خلف النص", "back", ImgWrap::Behind),
        (
            "front",
            "In front of text",
            "أمام النص",
            "front",
            ImgWrap::Front,
        ),
    ]
}
fn lists(ar: bool) -> Vec<Item> {
    [
        ("number", "Numbered list", "قائمة مرقمة"),
        (
            "arabicAlpha",
            "Numbered list (أ، ب، ج)",
            "قائمة مرقمة (أ، ب، ج)",
        ),
        (
            "arabicAbjad",
            "Numbered list (أ، ب، ج، د: abjad)",
            "قائمة مرقمة أبجدية (أ، ب، ج، د)",
        ),
        (
            "hindiNumbers",
            "Numbered list (١، ٢، ٣)",
            "قائمة مرقمة (١، ٢، ٣)",
        ),
        (
            "lowerLetter",
            "Lettered list (a, b, c)",
            "قائمة بحروف لاتينية (a, b, c)",
        ),
        (
            "lowerRoman",
            "Roman list (i, ii, iii)",
            "قائمة رومانية (i, ii, iii)",
        ),
    ]
    .map(|(k, en, a)| item("list", if ar { a } else { en }).arg(k))
    .to_vec()
}
fn pic_items(ar: bool, e: &Midad) -> Vec<Item> {
    let l = |en: &str, a: &str| if ar { a } else { en }.to_owned();
    let now = e.picture().and_then(|p| e.doc.picture(p.1)).map(|p| p.wrap);
    let mut v: Vec<Item> = wraps()
        .iter()
        .map(|w| {
            item("picWrap", l(w.1, w.2))
                .arg(w.0)
                .check(now == Some(w.4))
        })
        .collect();
    v.extend([
        separator(),
        item("picCrop", l("Crop", "اقتصاص"))
            .icon("crop")
            .check(e.crop),
        item("picReset", l("Reset picture", "استعادة الصورة")).icon("refresh"),
        item("picReplace", l("Replace picture…", "استبدال الصورة…")).icon("replace"),
        item("pictureProps", l("Picture details…", "تفاصيل الصورة…")).icon("sliders"),
        item("picDelete", l("Delete picture", "حذف الصورة")).icon("trash"),
    ]);
    v
}
fn table_items(ar: bool, _e: &Midad, k: &Look) -> Vec<Item> {
    let l = |en: &str, a: &str| if ar { a } else { en }.to_owned();
    let i = |c: &str, en: &str, a: &str| item("t", l(en, a)).arg(c).on(k.cell);
    vec![
        i("rowAbove", "Insert row above", "إدراج صف أعلى").icon("insertRow"),
        i("rowBelow", "Insert row below", "إدراج صف أسفل"),
        i("colBefore", "Insert column before", "إدراج عمود قبل").icon("insertCol"),
        i("colAfter", "Insert column after", "إدراج عمود بعد"),
        separator(),
        i("delRow", "Delete row", "حذف الصف"),
        i("delCol", "Delete column", "حذف العمود"),
        i("delTable", "Delete table", "حذف الجدول").icon("trash"),
        separator(),
        i("merge", "Merge cells", "دمج الخلايا")
            .icon("merge")
            .on(k.cells),
        i("split", "Split merged cell", "فصل الخلية المدمجة")
            .icon("unmerge")
            .on(k.merged),
        submenu(
            l("Cell alignment", "محاذاة الخلية"),
            vec![
                i("vtop", "Align cell to the top", "محاذاة الخلية للأعلى").check(k.valign == 0),
                i("vmiddle", "Center cell vertically", "توسيط الخلية عمودياً").check(k.valign == 1),
                i("vbottom", "Align cell to the bottom", "محاذاة الخلية للأسفل")
                    .check(k.valign == 2),
            ],
        )
        .icon("vMid")
        .on(k.cell),
        separator(),
        i("header", "Header row", "صف العنوان"),
        i("borders", "Show or hide borders", "إظهار الحدود أو إخفاؤها").icon("borders"),
        i("equalize", "Equal column widths", "أعمدة متساوية العرض"),
        i("rtl", "Table right-to-left", "الجدول من اليمين لليسار"),
        i("ltr", "Table left-to-right", "الجدول من اليسار لليمين"),
        separator(),
        item("tableProps", l("Table properties…", "خصائص الجدول…"))
            .icon("sliders")
            .on(k.cell),
    ]
}
