#![windows_subsystem = "windows"]
mod canvas;
mod chrome;
mod commands;
mod deck;
mod document;
mod export;
mod grid;
mod home;
mod layout;
mod library;
#[cfg(test)]
static WINDOWS_UI_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());
mod office;
mod organize;
mod pdf;
mod print;
mod recovery;
mod rich;
mod show;
#[cfg(test)]
mod visual;

use std::{
    ffi::{OsStr, OsString},
    mem::zeroed,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut as nil,
    sync::mpsc,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::*,
    UI::{
        Controls::{Dialogs::*, EM_GETMODIFY, EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETMODIFY},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::*,
    },
};
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
const ACTION: u32 = WM_APP + 1;
const LAYOUT: u32 = WM_APP + 2;
const READY: u32 = WM_APP + 3;
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_DRAWITEM if l != 0 => return chrome::draw(l),
        WM_CTLCOLORSTATIC => {
            SetTextColor(w as HDC, 0x635b4b);
            SetBkColor(w as HDC, chrome::PAPER);
            SetDCBrushColor(w as HDC, chrome::PAPER);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_CLOSE => {
            PostMessageW(h, ACTION, 9, 0);
        }
        WM_COMMAND if w >> 16 == 0 => {
            PostMessageW(h, ACTION, w & 65535, 0);
        }
        WM_SIZE => {
            PostMessageW(h, LAYOUT, 0, 0);
        }
        WM_GETMINMAXINFO => {
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 580, y: 360 };
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
unsafe fn set(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
}
unsafe fn get(h: HWND) -> String {
    let mut v = vec![0; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, v.as_mut_ptr(), v.len() as i32);
    String::from_utf16_lossy(&v[..n as usize])
}
unsafe fn child(h: HWND, class: &str, s: &str, style: u32, id: usize, font: HFONT) -> HWND {
    let c = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(s).as_ptr(),
        WS_CHILD | style,
        0,
        0,
        0,
        0,
        h,
        id as HMENU,
        GetModuleHandleW(nil()),
        nil(),
    );
    SendMessageW(c, WM_SETFONT, font as usize, 0);
    c
}
unsafe fn dialog(h: HWND, ext: Option<&str>, ar: bool) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut o: OPENFILENAMEW = zeroed();
    o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    o.hwndOwner = h;
    let pattern = ext.map(|e| format!("*.{e}")).unwrap_or_else(|| {
        "*.txt;*.md;*.rtf;*.minbar;*.csv;*.tsv;*.pdf;*.docx;*.xlsx;*.pptx".into()
    });
    let filter = wide(format!(
        "{} ({pattern})\0{pattern}\0",
        if ar {
            "المستندات"
        } else {
            "Documents"
        }
    ));
    let suffix = wide(ext.unwrap_or(""));
    o.lpstrFilter = filter.as_ptr();
    o.lpstrFile = buf.as_mut_ptr();
    o.nMaxFile = buf.len() as u32;
    o.Flags = OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER;
    let ok = if ext.is_some() {
        o.lpstrDefExt = suffix.as_ptr();
        o.Flags |= OFN_OVERWRITEPROMPT;
        GetSaveFileNameW(&mut o)
    } else {
        o.Flags |= OFN_FILEMUSTEXIST;
        GetOpenFileNameW(&mut o)
    };
    (ok != 0).then(|| {
        PathBuf::from(OsString::from_wide(
            &buf[..buf.iter().position(|&c| c == 0).unwrap()],
        ))
    })
}
fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
enum Content {
    Text,
    Rich,
    Deck(deck::Deck),
    Grid(u8),
    Pages(Vec<String>),
    Pdf(usize),
}
struct Tab {
    view: HWND,
    button: HWND,
    path: Option<PathBuf>,
    original: Vec<u8>,
    kind: Content,
    page: usize,
    zoom: i32,
    id: usize,
    dirty: bool,
    recovered: bool,
    draft: Option<recovery::Draft>,
}
impl Tab {
    fn name(&self, ar: bool) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if ar {
                    "بلا عنوان".into()
                } else {
                    "Untitled".into()
                }
            })
    }
    unsafe fn changed(&self) -> bool {
        if self.recovered {
            return true;
        }
        match self.kind {
            Content::Grid(_) => grid::dirty(self.view),
            Content::Text | Content::Rich => SendMessageW(self.view, EM_GETMODIFY, 0, 0) != 0,
            Content::Deck(ref d) => d.dirty || SendMessageW(self.view, EM_GETMODIFY, 0, 0) != 0,
            _ => false,
        }
    }
    fn pages(&self) -> usize {
        match &self.kind {
            Content::Pages(v) => v.len(),
            Content::Deck(d) => d.slides.len(),
            Content::Pdf(n) => *n,
            _ => 0,
        }
    }
}
enum Loaded {
    Office(Vec<String>),
    Pdf(usize, pdf::Bitmap),
}
struct Job {
    path: PathBuf,
    id: usize,
    page: usize,
    width: u32,
    opening: bool,
}
struct App {
    h: HWND,
    ar: bool,
    font: HFONT,
    body: HFONT,
    buttons: Vec<HWND>,
    tools: Vec<HWND>,
    zoom_buttons: Vec<HWND>,
    status: HWND,
    home: HWND,
    library: library::Library,
    tabs: Vec<Tab>,
    active: usize,
    next: usize,
    tx: mpsc::SyncSender<Job>,
    pending: usize,
    exporting: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}
impl App {
    fn t(&self, en: &'static str, ar: &'static str) -> &'static str {
        if self.ar {
            ar
        } else {
            en
        }
    }
    unsafe fn error(&self) {
        MessageBoxW(self.h,wide(self.t("Could not complete this operation. Check the file format, size, permissions or external changes. Your original was preserved.","تعذّرت العملية. تحقّق من نوع الملف وحجمه والصلاحيات والتغييرات الخارجية. بقي الأصل محفوظًا.")).as_ptr(),wide("Warraq").as_ptr(),MB_ICONWARNING);
    }
    unsafe fn labels(&mut self) {
        let ar = self.ar;
        for x in &mut self.tabs {
            x.dirty = x.changed();
            set(
                x.button,
                &format!(
                    "{}{}",
                    if x.dirty { "● " } else { "" },
                    x.name(ar).replace('&', "&&")
                ),
            );
        }
        let brand = self.t("Warraq", "وَرَّاق");
        let mut status = self
            .t(
                "Ctrl+N   New text     •     Ctrl+O   Open     •     Drop files here",
                "Ctrl+N   نص جديد     •     Ctrl+O   فتح     •     أفلت الملفات هنا",
            )
            .to_owned();
        if let Some(x) = self.tabs.get(self.active) {
            let tool = match x.kind {
                Content::Grid(_) => self.t("Daftar", "دفتر"),
                Content::Deck(_) => self.t("Minbar", "منبر"),
                Content::Pdf(..) => self.t("Qalam", "قلم"),
                Content::Pages(_) if x.path.as_ref().is_some_and(|p| ext(p) == "pptx") => {
                    self.t("Minbar", "منبر")
                }
                Content::Pages(_) if x.path.as_ref().is_some_and(|p| ext(p) == "xlsx") => {
                    self.t("Daftar", "دفتر")
                }
                _ => self.t("Midad", "مداد"),
            };
            set(
                self.h,
                &format!(
                    "{}{}   —   {tool} · {brand}",
                    if x.dirty { "* " } else { "" },
                    x.name(ar)
                ),
            );
            status = if x.pages() > 0 {
                format!(
                    "{tool}    •    {}   {}/{}",
                    if x.editable() {
                        self.t("Slide", "شريحة")
                    } else {
                        self.t("Read-only preview", "معاينة للقراءة فقط")
                    },
                    x.page + 1,
                    x.pages()
                )
            } else {
                format!(
                    "{tool}    •    {}    •    {}",
                    match x.kind {
                        Content::Rich => "RTF",
                        Content::Grid(_) if grid::formulas(x.view) =>
                            self.t("Formulas on", "الصيغ مفعّلة"),
                        _ => "UTF-8",
                    },
                    if x.dirty {
                        self.t("Unsaved", "غير محفوظ")
                    } else {
                        self.t("Ready", "جاهز")
                    }
                )
            };
        } else {
            set(self.h, brand)
        }
        if self.pending > 0 {
            status = self.t("Opening…", "جارٍ الفتح…").into()
        }
        if self.exporting.is_some() {
            status = self.t("Exporting…", "جارٍ التصدير…").into();
        }
        set(self.status, &status);
        self.menu();
    }
    unsafe fn activate(&mut self, index: usize) {
        self.active = index;
        self.layout();
        self.labels();
        if let Some(x) = self.tabs.get(index) {
            SetFocus(x.view);
        } else {
            SetFocus(self.home);
        }
    }
    unsafe fn add(
        &mut self,
        path: Option<PathBuf>,
        original: Vec<u8>,
        kind: Content,
        s: &str,
        id: usize,
    ) {
        let v = match &kind {
            Content::Grid(delim) => grid::create(self.h, s, *delim, self.ar),
            Content::Pdf(..) => canvas::create(self.h),
            _ => {
                let ro = matches!(kind, Content::Pages(_));
                let v = child(
                    self.h,
                    "RICHEDIT50W",
                    "",
                    WS_VSCROLL
                        | WS_TABSTOP
                        | (ES_MULTILINE
                            | ES_AUTOVSCROLL
                            | ES_WANTRETURN
                            | if ro { ES_READONLY } else { 0 }) as u32,
                    0,
                    self.body,
                );
                if !matches!(kind, Content::Rich) {
                    SendMessageW(v, WM_USER + 89, 1, 0);
                }
                SendMessageW(v, EM_SETLIMITTEXT, document::LIMIT, 0);
                SendMessageW(v, EM_SETMARGINS, 3, 0x00180018);
                if matches!(kind, Content::Rich) && !original.is_empty() {
                    if !rich::load(v, &original) {
                        DestroyWindow(v);
                        self.error();
                        return;
                    }
                } else {
                    set(v, &s.replace("\r\n", "\n").replace('\n', "\r\n"));
                }
                SendMessageW(v, EM_SETMODIFY, 0, 0);
                v
            }
        };
        if v.is_null() {
            self.error();
            return;
        }
        let button = child(
            self.h,
            "BUTTON",
            "",
            WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
            100 + id,
            self.font,
        );
        if let Some(p) = &path {
            self.library.remember(p);
        }
        self.tabs.push(Tab {
            view: v,
            button,
            path,
            original,
            kind,
            page: 0,
            zoom: 100,
            id,
            dirty: false,
            draft: None,
            recovered: false,
        });
        self.activate(self.tabs.len() - 1)
    }
    unsafe fn open(&mut self, path: Option<PathBuf>, sheet: bool) {
        let id = self.next;
        self.next += 1;
        let mut bytes = Vec::new();
        let mut kind = if sheet {
            Content::Grid(b',')
        } else {
            Content::Text
        };
        if let Some(p) = &path {
            if let Some(i) = self.tabs.iter().position(|x| x.path.as_ref() == Some(p)) {
                self.activate(i);
                return;
            }
            match ext(p).as_str() {
                "pdf" | "docx" | "xlsx" | "pptx" => {
                    self.load(p.clone(), id, 0);
                    return;
                }
                "csv" => kind = Content::Grid(b','),
                "tsv" => kind = Content::Grid(b'\t'),
                "txt" | "md" | "rtf" | "minbar" => {}
                _ => {
                    self.error();
                    return;
                }
            }
            let Ok(data) = document::read(p) else {
                self.error();
                return;
            };
            bytes = data;
            match ext(p).as_str() {
                "rtf" => {
                    self.add(path, bytes, Content::Rich, "", id);
                    return;
                }
                "minbar" => {
                    let Some(d) = deck::Deck::read(&bytes) else {
                        self.error();
                        return;
                    };
                    let first = d.slides[0].clone();
                    self.add(path, bytes, Content::Deck(d), &first, id);
                    return;
                }
                _ => {}
            }
        }
        let Some(s) = document::decode(&bytes) else {
            self.error();
            return;
        };
        let s = if matches!(kind, Content::Grid(_)) {
            String::from_utf8(bytes.clone()).unwrap()
        } else {
            s
        };
        self.add(path, bytes, kind, &s, id);
    }
    unsafe fn load(&mut self, path: PathBuf, id: usize, page: usize) {
        let mut r = zeroed();
        GetClientRect(self.h, &mut r);
        if self
            .tx
            .try_send(Job {
                path,
                id,
                page,
                opening: !self.tabs.iter().any(|t| t.id == id),
                width: (r.right - 40).clamp(100, 3000) as u32,
            })
            .is_ok()
        {
            self.pending += 1;
            self.labels()
        } else {
            self.error()
        }
    }
    unsafe fn loaded(&mut self, j: Job, result: Result<Loaded, String>) {
        self.pending -= 1;
        if !j.opening && !self.tabs.iter().any(|x| x.id == j.id) {
            self.labels();
            return;
        }
        if j.opening && self.tabs.iter().any(|x| x.path.as_ref() == Some(&j.path)) {
            self.labels();
            return;
        }
        self.labels();
        match result {
            Ok(Loaded::Office(v)) if !v.is_empty() => {
                let s = v[0].clone();
                self.add(Some(j.path), vec![], Content::Pages(v), &s, j.id)
            }
            Ok(Loaded::Pdf(n, b)) => {
                if j.opening {
                    self.add(Some(j.path), vec![], Content::Pdf(n), "", j.id)
                }
                if let Some(x) = self.tabs.iter_mut().find(|x| x.id == j.id) {
                    canvas::set(x.view, b);
                    x.page = j.page;
                    x.kind = Content::Pdf(n);
                }
                self.layout();
                self.labels()
            }
            _ => self.error(),
        }
    }
    unsafe fn save(&mut self, as_new: bool) -> bool {
        let Some(x) = self.tabs.get(self.active) else {
            return false;
        };
        let suffix = match x.kind {
            Content::Grid(b',') => "csv",
            Content::Grid(_) => "tsv",
            Content::Text => "txt",
            Content::Rich => "rtf",
            Content::Deck(_) => "minbar",
            _ => return false,
        };
        let target = if as_new || x.path.is_none() {
            dialog(self.h, Some(suffix), self.ar)
        } else {
            x.path.clone()
        };
        let Some(path) = target else { return false };
        if !(ext(&path) == suffix || suffix == "txt" && ext(&path) == "md")
            || self
                .tabs
                .iter()
                .any(|y| x.id != y.id && y.path.as_ref() == Some(&path))
        {
            self.error();
            return false;
        }
        let same = x.path.as_ref() == Some(&path);
        let old = if same {
            Some(x.original.clone())
        } else if path.exists() {
            match document::read(&path) {
                Ok(v) => Some(v),
                Err(_) => {
                    self.error();
                    return false;
                }
            }
        } else {
            None
        };
        let Some(data) = self.tabs[self.active].snapshot(true) else {
            self.error();
            return false;
        };
        if let Err(err) = document::save(&path, &data, old.as_deref()) {
            let message = match err.kind() {
                std::io::ErrorKind::AlreadyExists => self.t(
                    "The file changed on disk. Use Save as to keep both versions.",
                    "تغيّر الملف على القرص. استخدم حفظ باسم للاحتفاظ بالنسختين.",
                ),
                std::io::ErrorKind::FileTooLarge => self.t(
                    "The editable file limit is 8 MiB.",
                    "الحد الأقصى للملف القابل للتحرير هو ٨ ميبيبايت.",
                ),
                _ => self.t(
                    "Save failed. Check permissions and free disk space.",
                    "تعذّر الحفظ. تحقق من الصلاحيات ومساحة القرص.",
                ),
            };
            MessageBoxW(
                self.h,
                wide(message).as_ptr(),
                wide("Warraq").as_ptr(),
                MB_ICONWARNING,
            );
            return false;
        }
        let x = &mut self.tabs[self.active];
        x.original = data;
        if let Content::Deck(d) = &mut x.kind {
            d.dirty = false
        }
        x.recovered = false;
        if let Some(d) = x.draft.take() {
            d.discard()
        }
        self.library.remember(&path);
        x.path = Some(path);
        if matches!(x.kind, Content::Grid(_)) {
            grid::saved(x.view)
        } else {
            SendMessageW(x.view, EM_SETMODIFY, 0, 0);
        }
        self.labels();
        true
    }
    unsafe fn backup(&mut self) {
        for x in &mut self.tabs {
            if !x.changed() {
                if let Some(d) = x.draft.take() {
                    d.discard()
                }
                continue;
            }
            let suffix = match x.kind {
                Content::Rich => "rtf",
                Content::Deck(_) => "minbar",
                Content::Grid(b',') => "csv",
                Content::Grid(_) => "tsv",
                _ => "txt",
            };
            let Some(bytes) = x.snapshot(false) else {
                set(
                    self.status,
                    if self.ar {
                        "تعذّر الاسترداد"
                    } else {
                        "Recovery failed"
                    },
                );
                continue;
            };
            if x.draft.is_none() {
                x.draft = recovery::Draft::new(suffix).ok()
            }
            if !x.draft.as_ref().is_some_and(|d| d.store(&bytes).is_ok()) {
                set(
                    self.status,
                    if self.ar {
                        "تعذّر حفظ نسخة الاسترداد"
                    } else {
                        "Recovery copy failed. Save your work."
                    },
                );
            }
        }
    }
    unsafe fn restore(&mut self) {
        let Ok(drafts) = recovery::available() else {
            return;
        };
        if drafts.is_empty()
            || MessageBoxW(
                self.h,
                wide(self.t(
                    "Recover unsaved documents from the previous session?",
                    "استرداد المستندات غير المحفوظة من الجلسة السابقة؟",
                ))
                .as_ptr(),
                wide(self.t("Recovery", "الاسترداد")).as_ptr(),
                MB_YESNO | MB_ICONQUESTION,
            ) != IDYES
        {
            return;
        }
        for d in drafts {
            let count = self.tabs.len();
            self.open(Some(d.path().to_owned()), false);
            if self.tabs.len() > count {
                let x = &mut self.tabs[self.active];
                x.path = None;
                x.recovered = true;
                x.draft = Some(d);
                self.labels()
            }
        }
    }
    unsafe fn close(&mut self) -> bool {
        let Some(x) = self.tabs.get(self.active) else {
            return true;
        };
        if x.changed() {
            match MessageBoxW(
                self.h,
                wide(self.t("Save your changes?", "حفظ التغييرات؟")).as_ptr(),
                wide(x.name(self.ar)).as_ptr(),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            ) {
                IDYES => {
                    if !self.save(false) {
                        return false;
                    }
                }
                IDNO => {}
                _ => return false,
            }
        }
        let x = self.tabs.remove(self.active);
        if let Some(d) = x.draft {
            d.discard()
        }
        DestroyWindow(x.view);
        DestroyWindow(x.button);

        if self.tabs.is_empty() {
            home::recent(self.home, &self.library.recent);
        }
        self.activate(self.active.min(self.tabs.len().saturating_sub(1)));
        true
    }
    unsafe fn action(&mut self, k: usize) {
        match k {
            1 | 2 => self.open(None, k == 2),
            3 => {
                if let Some(p) = dialog(self.h, None, self.ar) {
                    self.open(Some(p), false)
                }
            }
            4 | 5 => {
                self.save(k == 5);
            }
            6 | 7 => {
                if let Some(x) = self.tabs.get_mut(self.active) {
                    let page = if k == 6 {
                        x.page.saturating_sub(1)
                    } else {
                        x.page + 1
                    };
                    if page >= x.pages() || page == x.page {
                        return;
                    }
                    if let Content::Deck(d) = &mut x.kind {
                        d.sync(x.view, x.page);
                        x.page = page;
                        x.show_slide();
                        self.labels();
                        self.layout()
                    } else if let Content::Pages(v) = &x.kind {
                        x.page = page;
                        set(x.view, &v[page].replace('\n', "\r\n"));
                        self.labels();
                        self.layout()
                    } else if let Some(path) = x.path.clone() {
                        let id = x.id;
                        self.load(path, id, page)
                    }
                }
            }
            8 => {
                if self.active == self.tabs.len() && !self.tabs.is_empty() {
                    self.activate(self.tabs.len() - 1);
                    return;
                }
                self.close();
            }
            9 => {
                if self.exporting.is_some() {
                    self.labels();
                    return;
                }
                if self.active >= self.tabs.len() && !self.tabs.is_empty() {
                    self.activate(0)
                }
                while !self.tabs.is_empty() {
                    if !self.close() {
                        return;
                    }
                }
                DestroyWindow(self.h);
            }
            10 | 11 if !self.tabs.is_empty() => {
                let n = self.tabs.len();
                self.activate((self.active + if k == 10 { 1 } else { n - 1 }) % n)
            }
            12 => {
                self.ar = !self.ar;
                self.library.language = Some(self.ar);
                let _ = self.library.write();
                self.translate();
                self.layout();
                self.labels();
            }
            83 => {
                home::recent(self.home, &self.library.recent);
                self.activate(self.tabs.len());
            }
            84..=86 => {
                if let Some(x) = self.tabs.get_mut(self.active) {
                    let direction = k as i32 - 85;
                    match x.kind {
                        Content::Pdf(_) => canvas::zoom(x.view, direction),
                        Content::Grid(_) => grid::zoom(x.view, direction),
                        _ => {
                            x.zoom = if direction == 0 {
                                100
                            } else {
                                (x.zoom + direction * 10).clamp(30, 400)
                            };
                            SendMessageW(x.view, WM_USER + 225, x.zoom as usize, 100);
                        }
                    }
                    SetFocus(x.view);
                }
            }
            70..=81 => {
                if let Some(p) = self.library.recent.get(k - 70).cloned() {
                    self.open(Some(p), false)
                }
            }
            82 => {
                self.library.recent.clear();
                let _ = self.library.write();
                home::recent(self.home, &[]);
                self.labels();
            }
            60..=65 => {
                if let Some(&(cmd, _, _)) = self
                    .tabs
                    .get(self.active)
                    .and_then(|x| chrome::tools(x).get(k - 60))
                {
                    self.extra(cmd)
                }
            }
            13..=59 => self.extra(k),
            100.. => {
                if let Some(i) = self.tabs.iter().position(|x| x.id == k - 100) {
                    self.activate(i)
                }
            }
            _ => {}
        }
    }
    unsafe fn translate(&self) {
        for (i, (en, ar)) in [
            ("⌃ Warraq", "وَرَّاق ⌃"),
            ("New grid", "جدول جديد"),
            ("Open…", "فتح…"),
            ("Save", "حفظ"),
            ("Save as…", "حفظ باسم…"),
            ("Prev", "السابق"),
            ("Next", "التالي"),
            ("Close", "إغلاق"),
            ("عربي", "EN"),
        ]
        .iter()
        .enumerate()
        {
            set(self.buttons[i], self.t(en, ar))
        }
        home::language(self.home, self.ar);
        set(self.zoom_buttons[1], self.t("Reset", "ضبط"));
    }
}
fn job(j: &Job) -> Result<Loaded, String> {
    if ext(&j.path) == "pdf" {
        let doc = pdf::open(&j.path)?;
        Ok(Loaded::Pdf(doc.len(), doc.render(j.page, j.width)?))
    } else {
        office::read(&j.path).map(Loaded::Office)
    }
}
fn main() {
    unsafe { run() }
}
unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    if LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null() {
        return;
    }
    let instance = GetModuleHandleW(nil());
    home::fonts();
    let name = wide("WarraqNative");
    let wc = WNDCLASSW {
        hInstance: instance,
        lpszClassName: name.as_ptr(),
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(nil(), IDC_ARROW),
        hIcon: LoadIconW(instance, 1 as _),
        hbrBackground: CreateSolidBrush(chrome::PAPER),
        ..zeroed()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        name.as_ptr(),
        wide("Warraq").as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        1100,
        760,
        nil(),
        nil(),
        instance,
        nil(),
    );
    if h.is_null() {
        return;
    }
    let font = |pt: i32| {
        CreateFontW(
            -pt * GetDpiForWindow(h) as i32 / 72,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("IBM Plex Sans Arabic").as_ptr(),
        )
    };
    let (font, body) = (font(10), font(14));
    let (tx, rx) = mpsc::sync_channel::<Job>(8);
    let (done, results) = mpsc::channel();
    let handle = h as usize;
    std::thread::spawn(move || {
        while let Ok(j) = rx.recv() {
            let result = job(&j);
            if done.send((j, result)).is_err() {
                break;
            }
            PostMessageW(handle as HWND, READY, 0, 0);
        }
    });
    let library = library::Library::read();
    let mut app = App {
        h,
        ar: std::env::args_os()
            .skip(1)
            .find_map(|a| {
                if a == "--ar" {
                    Some(true)
                } else if a == "--en" {
                    Some(false)
                } else {
                    None
                }
            })
            .or(library.language)
            .unwrap_or(windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 1023 == 1),
        library,
        font,
        body,
        buttons: (1..=9)
            .map(|id| {
                child(
                    h,
                    "BUTTON",
                    "",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                    match id {
                        1 => 83,
                        9 => 12,
                        _ => id,
                    },
                    font,
                )
            })
            .collect(),
        status: child(h, "STATIC", "", WS_VISIBLE | 0x80, 0, font),
        home: home::create(h, false),
        zoom_buttons: ["−", "Fit", "+"]
            .iter()
            .enumerate()
            .map(|(i, s)| {
                child(
                    h,
                    "BUTTON",
                    s,
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                    84 + i,
                    font,
                )
            })
            .collect(),
        tools: (60..66)
            .map(|id| child(h, "BUTTON", "", WS_TABSTOP | BS_OWNERDRAW as u32, id, font))
            .collect(),
        tabs: vec![],
        active: 0,
        next: 1,
        tx,
        pending: 0,
        exporting: None,
    };
    app.translate();
    home::recent(app.home, &app.library.recent);
    app.activate(0);
    DragAcceptFiles(h, 1);
    ShowWindow(h, SW_SHOW);
    UpdateWindow(h);
    SetFocus(app.home);
    for path in std::env::args_os().skip(1) {
        if path == "--ar" || path == "--en" {
            continue;
        }
        if let Ok(p) = std::path::absolute(path) {
            app.open(Some(p), false)
        }
    }
    app.restore();
    SetTimer(h, 1, 250, None);
    SetTimer(h, 2, 15000, None);
    let mut msg = zeroed();
    while GetMessageW(&mut msg, nil(), 0, 0) > 0 {
        if msg.hwnd == h {
            match msg.message {
                ACTION => {
                    app.action(msg.wParam);
                    continue;
                }
                LAYOUT => {
                    app.layout();
                    continue;
                }
                WM_TIMER if msg.wParam == 2 => {
                    app.backup();
                    continue;
                }
                READY | WM_TIMER => {
                    app.check_export();
                    // A modal Windows file picker can consume READY during its own loop.
                    while let Ok((j, result)) = results.try_recv() {
                        app.loaded(j, result)
                    }
                    if app
                        .tabs
                        .get(app.active)
                        .is_some_and(|x| x.changed() != x.dirty)
                    {
                        app.labels()
                    }
                    continue;
                }
                WM_DROPFILES => {
                    let drop = msg.wParam as HDROP;
                    for i in 0..DragQueryFileW(drop, u32::MAX, nil(), 0).min(16) {
                        let mut buf = vec![0; 32768];
                        let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), 32768);
                        if n > 0 {
                            app.open(Some(OsString::from_wide(&buf[..n as usize]).into()), false)
                        }
                    }
                    DragFinish(drop);
                    continue;
                }
                _ => {}
            }
        }
        if msg.message == WM_KEYDOWN && msg.wParam == VK_F5 as usize {
            app.action(45);
            continue;
        }
        if msg.message == WM_KEYDOWN && GetKeyState(VK_CONTROL as i32) < 0 {
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let cmd = match msg.wParam {
                78 => {
                    if shift {
                        2
                    } else {
                        1
                    }
                }
                79 => 3,
                189 | 109 => 84,
                48 | 96 => 85,
                187 | 107 => 86,
                69 => 15,
                80 => 16,
                77 => 40,
                83 => {
                    if shift {
                        5
                    } else {
                        4
                    }
                }
                87 => 8,
                9 => {
                    if shift {
                        11
                    } else {
                        10
                    }
                }
                _ => 0,
            };
            if cmd != 0 {
                app.action(cmd);
                continue;
            }
        }
        if (app.buttons.contains(&msg.hwnd)
            || app.zoom_buttons.contains(&msg.hwnd)
            || app.tools.contains(&msg.hwnd)
            || app.tabs.iter().any(|x| x.button == msg.hwnd))
            && IsDialogMessageW(h, &msg) != 0
        {
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    DeleteObject(font);
    DeleteObject(body);
}
