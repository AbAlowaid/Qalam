use super::*;
use std::io::Write;

impl Tab {
    pub fn editable(&self) -> bool {
        !matches!(self.kind, Content::Pages(_) | Content::Pdf(..))
    }
    pub unsafe fn snapshot(&mut self, commit: bool) -> Option<Vec<u8>> {
        match &mut self.kind {
            Content::Text => Some(document::encode(&get(self.view), &self.original)),
            Content::Rich => rich::bytes(self.view),
            Content::Deck(d) => {
                d.sync(self.view, self.page);
                serde_json::to_vec(&d.slides).ok()
            }
            Content::Grid(_) => Some(
                if commit {
                    grid::text(self.view)
                } else {
                    grid::snapshot(self.view)
                }
                .into_bytes(),
            ),
            _ => None,
        }
    }
    pub unsafe fn show_slide(&self) {
        if let Content::Deck(d) = &self.kind {
            set(
                self.view,
                &d.slides[self.page]
                    .replace("\r\n", "\n")
                    .replace('\n', "\r\n"),
            );
            SendMessageW(self.view, EM_SETMODIFY, 0, 0);
            SetFocus(self.view);
        }
    }
}

enum Output {
    Word(String),
    Book(Vec<Vec<String>>),
    Slides(Vec<String>),
    Pdf(PathBuf, Vec<(usize, i32)>),
}
impl Output {
    fn write(self, path: &Path) -> Result<(), String> {
        let data = match self {
            Self::Word(s) => export::docx(&s),
            Self::Book(rows) => export::xlsx(&rows),
            Self::Slides(slides) => export::pptx(&slides),
            Self::Pdf(source, order) => organize::rewrite(&source, &order),
        }?;
        let mut f = tempfile::NamedTempFile::new_in(path.parent().ok_or("path")?)
            .map_err(|e| e.to_string())?;
        f.write_all(&data)
            .and_then(|_| f.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        f.persist_noclobber(path).map_err(|e| e.to_string())?;
        Ok(())
    }
}
fn page_order(n: usize, page: usize, k: usize) -> Option<Vec<(usize, i32)>> {
    if page >= n || n > 20000 {
        return None;
    }
    let mut order: Vec<_> = (0..n).map(|i| (i, 0)).collect();
    match k {
        50 => order[page].1 = 90,
        51 => order[page].1 = -90,
        52 if n > 1 => {
            order.remove(page);
        }
        53 if page > 0 => order.swap(page, page - 1),
        54 if page + 1 < n => order.swap(page, page + 1),
        55 => return Some(vec![(page, 0)]),
        _ => return None,
    }
    Some(order)
}
impl App {
    pub unsafe fn menu(&self) {
        let bar = CreateMenu();
        let group = |en, ar, items: &[(usize, &'static str, &'static str)]| {
            let sub = CreatePopupMenu();
            for &(id, en, ar) in items {
                AppendMenuW(
                    sub,
                    if id == 0 { MF_SEPARATOR } else { MF_STRING },
                    id,
                    wide(self.t(en, ar)).as_ptr(),
                );
            }
            AppendMenuW(bar, MF_POPUP, sub as usize, wide(self.t(en, ar)).as_ptr());
        };
        let mut file = vec![
            (13, "New rich document", "مستند منسّق جديد"),
            (14, "New presentation", "عرض تقديمي جديد"),
            (1, "New plain text\tCtrl+N", "نص جديد\tCtrl+N"),
            (
                2,
                "New spreadsheet\tCtrl+Shift+N",
                "جدول جديد\tCtrl+Shift+N",
            ),
            (3, "Open…\tCtrl+O", "فتح…\tCtrl+O"),
        ];
        if let Some(x) = self.tabs.get(self.active) {
            if x.editable() {
                file.extend([
                    (4, "Save\tCtrl+S", "حفظ\tCtrl+S"),
                    (5, "Save as…\tCtrl+Shift+S", "حفظ باسم…\tCtrl+Shift+S"),
                    (
                        15,
                        "Export Office copy…\tCtrl+E",
                        "تصدير نسخة أوفيس…\tCtrl+E",
                    ),
                ]);
            }
            if !matches!(x.kind, Content::Grid(_) | Content::Pdf(..)) {
                file.push((
                    16,
                    "Print current view…\tCtrl+P",
                    "طباعة العرض الحالي…\tCtrl+P",
                ))
            }
            file.push((8, "Close document\tCtrl+W", "إغلاق المستند\tCtrl+W"));
        }
        file.push((9, "Exit", "خروج"));
        group("&File", "ملف", &file);
        if !self.library.recent.is_empty() {
            let recent = CreatePopupMenu();
            for (i, p) in self.library.recent.iter().enumerate() {
                let label = p.to_string_lossy().replace('&', "&&");
                AppendMenuW(recent, MF_STRING, 70 + i, wide(label).as_ptr());
            }
            AppendMenuW(recent, MF_SEPARATOR, 0, nil());
            AppendMenuW(
                recent,
                MF_STRING,
                82,
                wide(self.t("Clear recent files", "مسح قائمة الملفات الأخيرة")).as_ptr(),
            );
            AppendMenuW(
                bar,
                MF_POPUP,
                recent as usize,
                wide(self.t("&Recent", "الأخيرة")).as_ptr(),
            );
        }
        if let Some(x) = self.tabs.get(self.active) {
            match x.kind {
                Content::Rich => group(
                    "&Format",
                    "تنسيق",
                    &[
                        (30, "Bold\tCtrl+B", "عريض\tCtrl+B"),
                        (31, "Italic\tCtrl+I", "مائل\tCtrl+I"),
                        (32, "Underline\tCtrl+U", "تسطير\tCtrl+U"),
                        (33, "Larger type", "تكبير الخط"),
                        (34, "Smaller type", "تصغير الخط"),
                    ],
                ),
                Content::Grid(_) => group(
                    "&Data",
                    "بيانات",
                    &[if grid::formulas(x.view) {
                        (20, "Show formula source", "إظهار الصيغ")
                    } else {
                        (20, "Calculate formulas", "حساب الصيغ")
                    }],
                ),
                Content::Deck(_) => group(
                    "&Slides",
                    "شرائح",
                    &[
                        (40, "Add slide\tCtrl+M", "إضافة شريحة\tCtrl+M"),
                        (41, "Duplicate", "تكرار"),
                        (42, "Delete slide", "حذف الشريحة"),
                        (43, "Move earlier", "نقل للأمام"),
                        (44, "Move later", "نقل للخلف"),
                        (46, "Undo slide operation", "تراجع عن عملية الشريحة"),
                        (45, "Present\tF5", "عرض\tF5"),
                    ],
                ),
                Content::Pages(_) => group(
                    "&Preview",
                    "معاينة",
                    &[(17, "Edit a text-only copy", "تحرير نسخة نصية فقط")],
                ),
                Content::Pdf(..) => group(
                    "&Pages",
                    "صفحات",
                    &[
                        (50, "Rotate clockwise…", "تدوير يمينًا…"),
                        (51, "Rotate counterclockwise…", "تدوير يسارًا…"),
                        (52, "Remove page…", "إزالة الصفحة…"),
                        (53, "Move earlier…", "نقل للأمام…"),
                        (54, "Move later…", "نقل للخلف…"),
                        (55, "Extract page…", "استخراج الصفحة…"),
                    ],
                ),
                _ => {}
            }
        }
        group(
            "&Workspace",
            "مساحة العمل",
            &[
                (10, "Next tab\tCtrl+Tab", "اللسان التالي\tCtrl+Tab"),
                (
                    11,
                    "Previous tab\tCtrl+Shift+Tab",
                    "اللسان السابق\tCtrl+Shift+Tab",
                ),
                (12, "العربية", "English"),
            ],
        );
        if !self.tabs.is_empty() {
            let docs = CreatePopupMenu();
            AppendMenuW(
                docs,
                MF_STRING,
                83,
                wide(self.t("Home", "الرئيسية")).as_ptr(),
            );
            for (i, t) in self.tabs.iter().enumerate() {
                AppendMenuW(
                    docs,
                    if i == self.active {
                        MF_CHECKED
                    } else {
                        MF_STRING
                    },
                    100 + t.id,
                    wide(t.name(self.ar).replace('&', "&&")).as_ptr(),
                );
            }
            AppendMenuW(
                bar,
                MF_POPUP,
                docs as usize,
                wide(self.t("&Documents", "المستندات")).as_ptr(),
            );
        }
        let old = GetMenu(self.h);
        if SetMenu(self.h, bar) != 0 {
            if !old.is_null() {
                DestroyMenu(old);
            }
            DrawMenuBar(self.h);
        } else {
            DestroyMenu(bar);
        }
    }
    pub unsafe fn extra(&mut self, k: usize) {
        if k == 13 || k == 14 {
            let id = self.next;
            self.next += 1;
            self.add(
                None,
                vec![],
                if k == 13 {
                    Content::Rich
                } else {
                    Content::Deck(deck::Deck::new(vec![String::new()]))
                },
                "",
                id,
            );
            return;
        }
        let Some(x) = self.tabs.get_mut(self.active) else {
            return;
        };
        match k {
            15 | 50..=55 => {
                self.export_copy(k);
                return;
            }
            16 if !matches!(x.kind, Content::Grid(_) | Content::Pdf(..)) => {
                if print::text(self.h, x.view).is_err() {
                    self.error()
                }
            }
            17 => {
                if let Content::Pages(v) = &x.kind {
                    let id = self.next;
                    self.next += 1;
                    let (kind, s) = match x.path.as_deref().map(ext).as_deref() {
                        Some("pptx") => (Content::Deck(deck::Deck::new(v.clone())), v[0].clone()),
                        Some("xlsx") => {
                            let Some(s) = grid::tsv_to_csv(&v[x.page]) else {
                                self.error();
                                return;
                            };
                            (Content::Grid(b','), s)
                        }
                        _ => (Content::Text, v.join("\n\n")),
                    };
                    if s.len() > document::LIMIT {
                        self.error();
                        return;
                    }
                    self.add(None, vec![], kind, &s, id);
                    if let Some(y) = self.tabs.iter_mut().find(|a| a.id == id) {
                        y.recovered = true
                    }
                }
            }
            20 if matches!(x.kind, Content::Grid(_)) => {
                grid::toggle_formulas(x.view);
                SetFocus(x.view);
            }
            30..=34 if matches!(x.kind, Content::Rich) => rich::style(x.view, k),
            40..=46 => {
                if let Content::Deck(d) = &mut x.kind {
                    d.sync(x.view, x.page);
                    let p = if k == 45 {
                        show::present(self.h, &d.slides, x.page, self.ar)
                    } else {
                        d.change(x.page, k)
                    };
                    if k != 45 || x.page != p {
                        x.page = p;
                        x.show_slide()
                    }
                }
            }
            _ => return,
        }
        self.layout();
        self.labels()
    }
    unsafe fn export_copy(&mut self, k: usize) {
        if self.exporting.is_some() {
            return;
        }
        let Some(x) = self.tabs.get_mut(self.active) else {
            return;
        };
        let (suffix, output) = match &mut x.kind {
            Content::Grid(_) if k == 15 => {
                let Some(rows) = grid::rows(x.view) else {
                    self.error();
                    return;
                };
                ("xlsx", Output::Book(rows))
            }
            Content::Deck(d) if k == 15 => {
                d.sync(x.view, x.page);
                ("pptx", Output::Slides(d.slides.clone()))
            }
            Content::Text | Content::Rich if k == 15 => ("docx", Output::Word(get(x.view))),
            Content::Pdf(n) if k >= 50 => {
                let Some(order) = page_order(*n, x.page, k) else {
                    MessageBoxW(
                        self.h,
                        wide(self.t(
                            "This page cannot move further or be removed.",
                            "لا يمكن نقل هذه الصفحة أكثر أو حذفها.",
                        ))
                        .as_ptr(),
                        wide("Warraq").as_ptr(),
                        MB_ICONINFORMATION,
                    );
                    return;
                };
                let Some(source) = x.path.clone() else { return };
                ("pdf", Output::Pdf(source, order))
            }
            _ => return,
        };
        let message = if suffix == "pdf" {
            self.t("Save the page change in a new PDF. Removing a page does not securely redact information.","احفظ تغيير الصفحة في ملف PDF جديد. لا تضمن إزالة الصفحة محو البيانات الحساسة.")
        } else {
            self.t("Export text and literal values to a new Office file. Formatting, formulas and objects are not preserved.","تصدير النص والقيم إلى ملف أوفيس جديد. لن تُحفظ التنسيقات والصيغ والعناصر.")
        };
        if MessageBoxW(
            self.h,
            wide(message).as_ptr(),
            wide(self.t("Export copy", "تصدير نسخة")).as_ptr(),
            MB_OKCANCEL | MB_ICONINFORMATION,
        ) != IDOK
        {
            return;
        }
        let Some(path) = dialog(self.h, Some(suffix), self.ar) else {
            return;
        };
        if ext(&path) != suffix || path.exists() {
            MessageBoxW(
                self.h,
                wide(self.t(
                    "Choose a new file name with the requested extension.",
                    "اختر اسم ملف جديدًا بالامتداد المطلوب.",
                ))
                .as_ptr(),
                wide("Warraq").as_ptr(),
                MB_ICONWARNING,
            );
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.exporting = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(output.write(&path).map(|_| path));
        });
        self.labels()
    }
    pub unsafe fn check_export(&mut self) {
        if let Some(rx) = &self.exporting {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(Ok(path)) => Some(path),
                _ => None,
            };
            self.exporting = None;
            self.labels();
            if let Some(path) = result {
                self.open(Some(path), false)
            } else {
                MessageBoxW(self.h,wide(self.t("Export failed. Check disk space, permissions and document compatibility. Signed, encrypted and complex PDFs may be unsupported.","فشل التصدير. تحقق من المساحة والصلاحيات وتوافق المستند. قد لا تُدعم ملفات PDF الموقعة أو المشفرة أو المعقدة.")).as_ptr(),wide("Warraq").as_ptr(),MB_ICONWARNING);
            }
        }
    }
}
#[test]
fn orders() {
    assert_eq!(page_order(3, 1, 53).unwrap(), [(1, 0), (0, 0), (2, 0)]);
    assert_eq!(page_order(3, 1, 52).unwrap(), [(0, 0), (2, 0)]);
    assert!(page_order(1, 0, 52).is_none());
}
