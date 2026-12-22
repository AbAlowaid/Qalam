//! The application around the editors: windows, tabs, menus, files, recovery and dialogs.
use crate::{
    document::{self, Stamp},
    editors,
    home::{self, Home},
    recovery::{self, Draft},
    settings::{Look, Page, Settings},
};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{mpsc, Arc},
    time::{Instant, SystemTime},
};
use warraq_output::{Meta, PrintAction, PrintDialog, PrintOptions};
use warraq_ui::{edit::TextEdit, editor::*, text::*, theme::*, ui::*};
pub const TITLE: f32 = 40.;
const MENU: f32 = 33.;

/// Actions the interface asks for. They run after the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    New(Tool),
    Open,
    Path(PathBuf),
    Pin(PathBuf),
    Show(PathBuf),
    Forget(PathBuf),
    Recovery,
    Tab(u64),
    Close(Vec<u64>),
    Cmd(String, String),
}
/// Windows services, replaced by a scripted version in tests.
pub trait Host {
    fn open_files(
        &self,
        title: &str,
        f: &[(String, Vec<String>)],
        many: bool,
        dir: Option<&Path>,
    ) -> Vec<PathBuf>;
    fn save_file(
        &self,
        title: &str,
        name: &str,
        f: &[(String, String)],
        sel: usize,
        dir: Option<&Path>,
    ) -> Option<(PathBuf, usize)>;
    fn title(&self, s: &str);
    fn fullscreen(&self, on: bool);
    fn is_fullscreen(&self) -> bool;
    fn maximized(&self) -> bool;
    fn focused(&self) -> bool;
    fn minimize(&self);
    fn toggle_max(&self);
    fn close(&self);
    fn new_window(&self, s: Shell);
    fn only_window(&self) -> bool;
    fn reveal(&self, p: &Path) -> bool;
    fn link(&self, url: &str) -> bool;
    fn waker(&self) -> Arc<dyn Fn() + Send + Sync>;
    fn repaint(&self);
    fn look_changed(&self);
    fn owner(&self) -> warraq_ui::window::HWND;
}
/// State shared by all windows of the process.
#[derive(Default)]
pub struct Shared {
    pub settings: RefCell<Settings>,
    pub drafts: RefCell<Vec<Draft>>,
    pub dark: Cell<bool>,
    pub contrast: Cell<Option<Theme>>,
    pub system_ar: Cell<bool>,
    ids: Cell<u64>,
    closed: RefCell<Vec<PathBuf>>,
}
impl Shared {
    fn next(&self) -> u64 {
        self.ids.set(self.ids.get() + 1);
        self.ids.get()
    }
    pub fn store(&self) {
        let _ = self.settings.borrow().store();
    }
}
pub struct Tab {
    id: u64,
    name: String,
    tool: Tool,
    path: Option<PathBuf>,
    ext: String,
    stamp: Option<Stamp>,
    time: Option<SystemTime>,
    editor: Option<Box<dyn Editor>>,
    /// Revision that matches the file on disk.
    clean: u64,
    /// Recovered work differs from any file even without new edits.
    touched: bool,
    saving: bool,
    draft: Option<Draft>,
    draft_rev: Option<u64>,
    drafting: bool,
    view: String,
    losses_ok: bool,
    changed: bool,
}
impl Tab {
    fn dirty(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|e| self.touched || e.revision() != self.clean)
    }
}
struct Ready {
    make: Opened,
    stamp: Stamp,
    time: Option<SystemTime>,
}
enum Done {
    Read(u64, Result<Ready, String>),
    Saved {
        tab: u64,
        rev: u64,
        path: PathBuf,
        ext: String,
        adopt: bool,
        r: Result<(Stamp, Option<SystemTime>), SaveError>,
    },
    Exported(PathBuf, Result<(), String>),
    Drafted(u64, u64, bool),
    Work(u64, &'static str, Box<dyn Any + Send>),
    Picked(u64, &'static str, PathBuf, io::Result<Vec<u8>>),
    Disk(u64, Option<SystemTime>, bool),
}
enum SaveError {
    Encode(String),
    Io(io::Error),
}
enum Dialog {
    Message(String, String),
    Unsaved(Vec<u64>),
    Losses(u64, Vec<String>),
    Conflict(u64),
    Link(String),
    Settings,
    Recovery,
    Palette,
    Keys,
    About,
    Print(Box<PrintDialog>, Box<dyn Pages>),
}
pub struct Shell {
    pub shared: Rc<Shared>,
    tabs: Vec<Tab>,
    active: Option<u64>,
    home: Home,
    dialog: Vec<Dialog>,
    todo: Vec<Do>,
    requests: Vec<(u64, Request)>,
    output: Option<(Box<dyn Pages>, PrintAction)>,
    toast: Option<(String, Instant)>,
    /// Tabs still to close, and whether the window follows.
    closing: Option<(Vec<u64>, bool)>,
    find: TextEdit,
    pick: usize,
    menu_open: Option<usize>,
    /// The menu whose popup is on screen.
    menu_shown: Option<usize>,
    chrome: bool,
    maximized: bool,
    focused: bool,
    caption: Rect,
    holes: Vec<Rect>,
    max: Rect,
    title: String,
    context: u64,
    drag: Option<f32>,
    ticks: u64,
    last_draft: u64,
    tx: mpsc::Sender<Done>,
    rx: mpsc::Receiver<Done>,
    pub done: bool,
}
fn spawn<T: Send + 'static>(
    tx: &mpsc::Sender<Done>,
    wake: Arc<dyn Fn() + Send + Sync>,
    job: impl FnOnce() -> T + Send + 'static,
    wrap: impl FnOnce(Result<T, ()>) -> Option<Done> + Send + 'static,
) {
    let tx = tx.clone();
    std::thread::spawn(move || {
        // A broken file must not take the other documents down.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).map_err(|_| ());
        if let Some(d) = wrap(r) {
            let _ = tx.send(d);
            wake()
        }
    });
}
fn time_of(p: &Path) -> Option<SystemTime> {
    p.metadata().and_then(|m| m.modified()).ok()
}
fn io_text(e: &io::Error, ar: bool) -> String {
    use io::ErrorKind::*;
    let t = |a: &str, b: &str| if ar { b } else { a }.to_string();
    match e.kind() {
        NotFound => t(
            "The file or folder no longer exists.",
            "لم يعد الملف أو المجلد موجودًا.",
        ),
        PermissionDenied => t(
            "Windows did not allow access. The file may be read-only or open in another program.",
            "لم يسمح Windows بالوصول. قد يكون الملف للقراءة فقط أو مفتوحًا في برنامج آخر.",
        ),
        FileTooLarge => t(
            "The file is larger than 1 GB.",
            "حجم الملف أكبر من 1 غيغابايت.",
        ),
        StorageFull => t("The disk is full.", "القرص ممتلئ."),
        _ if matches!(e.raw_os_error(), Some(32 | 33)) => t(
            "Another program is using the file. Close it there and try again.",
            "يستخدم برنامج آخر هذا الملف. أغلقه هناك ثم حاول مجددًا.",
        ),
        _ => e.to_string(),
    }
}
fn stem(name: &str) -> &str {
    let n = editors::for_name(name).map_or(0, |(_, e)| e.len() + 1);
    if n > 0 && name.len() > n && name.is_char_boundary(name.len() - n) {
        &name[..name.len() - n]
    } else {
        name
    }
}
impl Shell {
    pub fn new(shared: Rc<Shared>) -> Shell {
        let (tx, rx) = mpsc::channel();
        Shell {
            shared,
            tabs: vec![],
            active: None,
            home: Home::default(),
            dialog: vec![],
            todo: vec![],
            requests: vec![],
            output: None,
            toast: None,
            closing: None,
            find: TextEdit::default(),
            pick: 0,
            menu_open: None,
            menu_shown: None,
            chrome: true,
            maximized: false,
            focused: true,
            caption: Rect::default(),
            holes: vec![],
            max: Rect::default(),
            title: String::new(),
            context: 0,
            drag: None,
            ticks: 0,
            last_draft: 0,
            tx,
            rx,
            done: false,
        }
    }
    /// Opens the last session, then the files from the command line.
    pub fn start(&mut self, host: &dyn Host, files: Vec<PathBuf>) {
        if self.shared.settings.borrow().restore {
            self.restore(host)
        }
        for f in files {
            self.open_path(host, &f);
        }
        if !self.shared.drafts.borrow().is_empty() {
            self.dialog.push(Dialog::Recovery)
        }
    }
    fn restore(&mut self, host: &dyn Host) {
        let (list, active) = {
            let s = self.shared.settings.borrow();
            (s.session.clone(), s.active)
        };
        for p in list {
            if p.path.exists() {
                let id = self.open_path(host, &p.path);
                if let Some(t) = id.and_then(|i| self.tab(i)) {
                    t.view = p.view
                }
            }
        }
        self.active = active
            .checked_sub(1)
            .and_then(|i| self.tabs.get(i))
            .map(|t| t.id);
    }
    pub fn ar(&self) -> bool {
        self.shared
            .settings
            .borrow()
            .arabic
            .unwrap_or(self.shared.system_ar.get())
    }
    pub fn theme(&self) -> Theme {
        if let Some(t) = self.shared.contrast.get() {
            return t;
        }
        let dark = match self.shared.settings.borrow().look {
            Look::System => self.shared.dark.get(),
            Look::Light => false,
            Look::Dark => true,
        };
        Theme::get(self.now().map_or(Tool::Warraq, |t| t.tool), dark)
    }
    pub fn scale(&self) -> f32 {
        self.shared.settings.borrow().scale
    }
    pub fn caption(&self) -> (Rect, Vec<Rect>) {
        (self.caption, self.holes.clone())
    }
    pub fn max_button(&self) -> Rect {
        self.max
    }
    fn tr<'s>(&self, en: &'s str, ar: &'s str) -> &'s str {
        if self.ar() {
            ar
        } else {
            en
        }
    }
    fn tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn now(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| Some(t.id) == self.active)
    }
    fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()))
    }
    fn error(&mut self, title: impl Into<String>, s: impl Into<String>) {
        self.dialog.push(Dialog::Message(title.into(), s.into()))
    }
    fn select(&mut self, id: Option<u64>) {
        if self.active != id {
            if let Some(e) = self
                .active
                .and_then(|i| self.tab(i))
                .and_then(|t| t.editor.as_mut())
            {
                e.suspend()
            }
            self.active = id
        }
    }
    // ---- frame ----
    pub fn frame(&mut self, ui: &mut Ui) {
        let menus = self.menus();
        if self.chrome {
            self.shortcuts(ui, &menus);
        } else if ui.ev == Event::Key(key::F11) {
            self.todo.push(Do::Cmd("fullscreen".into(), String::new()));
            ui.ev = Event::None
        }
        let mut body = ui.size;
        if self.chrome {
            let (t, rest) = body.top(TITLE);
            self.title_row(ui, t);
            let (m, rest) = rest.top(MENU);
            self.menu_row(ui, m, &menus);
            body = rest
        } else {
            self.caption = Rect::default();
            self.holes.clear();
            self.max = Rect::default()
        }
        match self
            .active
            .and_then(|i| self.tabs.iter().position(|t| t.id == i))
        {
            None => {
                let s = self.shared.settings.borrow().clone();
                let n = self.shared.drafts.borrow().len();
                self.todo.extend(self.home.ui(ui, body, &s, n))
            }
            Some(i) => {
                if self.tabs[i].changed && self.chrome {
                    let (b, rest) = body.top(44.);
                    self.changed_bar(ui, b, i);
                    body = rest
                }
                let ar = ui.ar;
                let t = &mut self.tabs[i];
                match &mut t.editor {
                    Some(e) => {
                        let mut cx = Cx {
                            ar,
                            requests: vec![],
                        };
                        let id = t.id;
                        ui.scope(("tab", id), |ui| {
                            ui.clip(body, |ui| e.ui(ui, body, &mut cx))
                        });
                        self.requests
                            .extend(cx.requests.into_iter().map(|r| (id, r)))
                    }
                    None => {
                        ui.p.fill(body, ui.t.desk);
                        let s = format!("{} {}", ui.tr("Opening", "جارٍ فتح"), bidi(&t.name));
                        ui.label(body, &s, 15., 500, ui.t.ink2, Align::Center);
                    }
                }
            }
        }
        self.dialogs(ui);
        self.toasts(ui);
    }
    fn shortcuts(&mut self, ui: &mut Ui, menus: &[(String, Vec<Item>)]) {
        let Event::Key(k) = ui.ev else { return };
        if !self.dialog.is_empty() || ui.mem.overlay_open() {
            return;
        }
        let m = ui.mem.mods;
        let field = ui.mem.access.iter().any(|a| {
            a.id == ui.mem.focus && matches!(a.role, Role::TextInput | Role::MultilineTextInput)
        });
        if field && !m.ctrl && !m.alt && !(key::F1..=key::F1 + 11).contains(&k) {
            return;
        }
        fn hit(list: &[Item], k: u16, m: Mods, field: bool) -> Option<Item> {
            list.iter().find_map(|i| {
                if !i.sub.is_empty() {
                    return hit(&i.sub, k, m, field);
                }
                let text = matches!(
                    i.cmd.as_str(),
                    "undo" | "redo" | "cut" | "copy" | "paste" | "selectall" | "delete"
                );
                (i.enabled && !i.key.is_empty() && !(field && text) && shortcut(i.key, k, m))
                    .then(|| i.clone())
            })
        }
        let last = menus.len() - 1;
        for (n, (_, list)) in menus.iter().enumerate() {
            if let Some(i) = hit(list, k, m, field) {
                ui.ev = Event::None;
                ui.again();
                if n == 0 || n == last {
                    self.todo.push(Do::Cmd(i.cmd, i.arg))
                } else {
                    self.edit(&i.cmd, &i.arg)
                }
                return;
            }
        }
        let extra = [
            ("Ctrl+Tab", "next"),
            ("Ctrl+Shift+Tab", "previous"),
            ("Ctrl+F4", "close"),
            ("F12", "saveas"),
            ("Ctrl+Shift+T", "reopen"),
            ("F10", "menubar"),
        ];
        for (s, c) in extra {
            if shortcut(s, k, m) {
                ui.ev = Event::None;
                ui.again();
                if c == "menubar" {
                    self.menu_open = Some(0);
                    self.pick = 1;
                    let id = ui.id(("menu title", 0usize));
                    ui.focus(id);
                    ui.mem.key_nav = true
                } else {
                    self.todo.push(Do::Cmd(c.into(), String::new()))
                }
                return;
            }
        }
        if m.alt && !m.ctrl && !m.shift && (49..=57).contains(&k) {
            ui.ev = Event::None;
            let id = (k as usize - 49).checked_sub(1);
            let id = id.and_then(|i| self.tabs.get(i)).map(|t| t.id);
            self.select(id);
            ui.again()
        }
    }
    /// Sends a command to the open editor.
    fn edit(&mut self, cmd: &str, arg: &str) {
        let ar = self.ar();
        let Some(t) = self.active.and_then(|i| self.tab(i)) else {
            return;
        };
        let id = t.id;
        if let Some(e) = &mut t.editor {
            let mut cx = Cx {
                ar,
                requests: vec![],
            };
            e.command(cmd, arg, &mut cx);
            self.requests
                .extend(cx.requests.into_iter().map(|r| (id, r)))
        }
    }
    fn menus(&self) -> Vec<(String, Vec<Item>)> {
        let ar = self.ar();
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let t = self.now().filter(|t| t.editor.is_some());
        let doc = t.is_some();
        let s = self.shared.settings.borrow();
        let mut new: Vec<Item> = Tool::EDITORS
            .into_iter()
            .map(|t| {
                let i = item(
                    "new",
                    format!("{} · {}", editors::role(t, ar).0, t.name(ar)),
                )
                .arg(t.name(false));
                if self.now().map_or(Tool::Midad, |n| n.tool) == t {
                    i.key("Ctrl+N")
                } else {
                    i
                }
            })
            .collect();
        new.push(separator());
        for k in editors::KINDS {
            let list: Vec<Item> = (k.templates)()
                .into_iter()
                .map(|t| {
                    item("template", if ar { t.2 } else { t.1 }).arg(format!(
                        "{}/{}",
                        k.tool.name(false),
                        t.0
                    ))
                })
                .collect();
            if !list.is_empty() {
                let n = editors::role(k.tool, ar).0;
                let n = if ar {
                    format!("قوالب {n}")
                } else {
                    format!("{n} templates")
                };
                new.push(submenu(n, list))
            }
        }
        let recent: Vec<Item> = s
            .recent
            .iter()
            .take(12)
            .map(|r| {
                item(
                    "path",
                    bidi(&r.path.file_name().unwrap_or_default().to_string_lossy()),
                )
                .arg(r.path.to_string_lossy())
            })
            .collect();
        let any = !recent.is_empty();
        let file = vec![
            submenu(l("New", "جديد"), new),
            item("open", l("Open…", "فتح…"))
                .icon("folder")
                .key("Ctrl+O"),
            if any {
                submenu(l("Open recent", "فتح الأخيرة"), recent)
            } else {
                item("", l("Open recent", "فتح الأخيرة")).on(false)
            },
            separator(),
            item("save", l("Save", "حفظ"))
                .icon("save")
                .key("Ctrl+S")
                .on(doc),
            item("saveas", l("Save as…", "حفظ باسم…"))
                .key("Ctrl+Shift+S")
                .on(doc),
            item("saveall", l("Save all", "حفظ الكل")).on(self.tabs.iter().any(|t| t.dirty())),
            separator(),
            item("print", l("Print…", "طباعة…"))
                .icon("print")
                .key("Ctrl+P")
                .on(doc),
            item("exportpdf", l("Export as PDF…", "تصدير بصيغة PDF…"))
                .on(t.is_some_and(|t| t.tool != Tool::Qalam)),
            separator(),
            item("show", l("Show in folder", "إظهار في المجلد"))
                .on(t.is_some_and(|t| t.path.is_some())),
            item("window", l("New window", "نافذة جديدة")).key("Ctrl+Shift+N"),
            item("close", l("Close document", "إغلاق المستند"))
                .key("Ctrl+W")
                .on(self.active.is_some()),
            separator(),
            item("settings", l("Settings…", "الإعدادات…"))
                .icon("settings")
                .key("Ctrl+,"),
            item("exit", l("Close window", "إغلاق النافذة")).key("Alt+F4"),
        ];
        let help = vec![
            item("palette", l("Find a command…", "البحث عن أمر…"))
                .icon("search")
                .key("Ctrl+Shift+P"),
            item("keys", l("Keyboard shortcuts", "اختصارات لوحة المفاتيح"))
                .icon("keys")
                .key("F1"),
            item("fullscreen", l("Full screen", "ملء الشاشة"))
                .icon("expand")
                .key("F11"),
            separator(),
            item("about", l("About Warraq", "حول وَرَّاق")).icon("info"),
        ];
        let mut out = vec![(l("File", "ملف").to_string(), file)];
        if let Some(e) = t.and_then(|t| t.editor.as_ref()) {
            out.extend(e.menus(ar))
        }
        out.push((l("Help", "مساعدة").into(), help));
        out
    }
    fn title_row(&mut self, ui: &mut Ui, r: Rect) {
        let t = ui.t;
        ui.p.fill(r, t.paper2);
        let ar = ui.ar;
        self.holes.clear();
        self.caption = r;
        // The window buttons come last so keyboard focus starts with the documents.
        let (frame, rest) = r.end(138., ar);
        // Home
        let home = ui.tr("Home", "الرئيسية").to_owned();
        let word = Tool::Warraq.name(ar);
        let show = self.tabs.is_empty() || r.w > 760.;
        let ww = if show {
            ui.measure(word, 15., 600) + 10.
        } else {
            0.
        };
        let (h, rest) = rest.start(44. + ww, ar);
        let id = ui.id("home");
        let o = ui.interact(id, h, Role::Tab, &home, true);
        let on = self.active.is_none();
        ui.describe(Some(on), None);
        let a = ui.anim(id, o.hovered);
        if on && !self.tabs.is_empty() {
            ui.p.round(rect(h.x + 4., h.y + 6., h.w - 6., h.h), 8., t.paper);
        } else if a > 0. {
            ui.p.round(h.inset(4., 5.), 6., t.paper3.alpha(a))
        }
        let (m, wr) = h.start(44., ar);
        home::mark(
            ui.p,
            rect(m.center().x - 9., m.center().y - 5.5, 18., 11.5),
            t.ink,
            3.4,
        );
        if show {
            ui.label(wr, word, 15., 600, t.ink, Align::Start)
        }
        if o.focused && ui.mem.key_nav {
            ui.p.round_stroke(h.inset(4., 5.), 6., t.accent, 2.)
        }
        ui.tooltip(&o, h, &home);
        self.holes.push(h);
        if o.clicked {
            self.select(None)
        }
        // Tabs
        let n = self.tabs.len();
        let (_, rest) = rest.start(4., ar);
        let room = (rest.w - 40. - 90.).max(76.);
        let fits = ((room / 92.) as usize).max(1);
        let over = n > fits;
        let room = if over { room - 40. } else { room };
        let fits = fits.min(n).max(1) - (over && fits > 1) as usize;
        let w = (room / fits as f32).min(210.);
        let cur = self
            .tabs
            .iter()
            .position(|t| Some(t.id) == self.active)
            .unwrap_or(0);
        let first = if cur >= fits { cur + 1 - fits } else { 0 };
        let mut x = rest;
        let mut shift = None;
        for i in first..(first + fits).min(n) {
            let (b, y) = x.start(w, ar);
            x = y;
            self.holes.push(b);
            if let Some(s) = self.one_tab(ui, b, i) {
                shift = Some((i, s))
            }
        }
        if let Some((i, d)) = shift {
            let j = (i as isize + d) as usize;
            if j < n {
                self.tabs.swap(i, j);
                ui.again()
            }
        }
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        if over {
            let (b, y) = x.start(36., ar);
            x = y;
            self.holes.push(b);
            let id = ui.id("all tabs");
            if ui
                .icon_button(
                    "tab list",
                    b.inset(3., 5.),
                    "chevD",
                    l("All open documents", "كل المستندات المفتوحة"),
                    false,
                    true,
                )
                .clicked
            {
                ui.open_popup(id, b)
            }
            let items: Vec<_> = self
                .tabs
                .iter()
                .map(|t| {
                    item("tab", bidi(&t.name))
                        .arg(t.id.to_string())
                        .check(Some(t.id) == self.active)
                })
                .collect();
            if let Some(i) = ui.menu(id, &items, 220.) {
                self.select(i.arg.parse().ok())
            }
        }
        let (b, _) = x.start(38., ar);
        self.holes.push(b);
        let id = ui.id("new menu");
        if ui
            .icon_button(
                "new",
                b.inset(3., 4.),
                "plus",
                l("New document", "مستند جديد"),
                false,
                true,
            )
            .clicked
        {
            ui.open_popup(id, b)
        }
        let items: Vec<_> = Tool::EDITORS
            .into_iter()
            .map(|t| {
                item(
                    "new",
                    format!("{} · {}", editors::role(t, ar).0, t.name(ar)),
                )
                .arg(t.name(false))
            })
            .chain([
                separator(),
                item("open", l("Open a file…", "فتح ملف…")).icon("folder"),
            ])
            .collect();
        if let Some(i) = ui.menu(id, &items, 220.) {
            self.todo.push(Do::Cmd(i.cmd, i.arg))
        }
        // Window buttons
        let mut rest = frame;
        for (cmd, icon, tip) in [
            ("exit", "close", ui.tr("Close", "إغلاق").to_owned()),
            (
                "max",
                if self.maximized {
                    "winRestore"
                } else {
                    "winMax"
                },
                if self.maximized {
                    ui.tr("Restore", "استعادة")
                } else {
                    ui.tr("Maximize", "تكبير")
                }
                .to_owned(),
            ),
            ("min", "winMin", ui.tr("Minimize", "تصغير").to_owned()),
        ] {
            let (b, x) = rest.end(46., ar);
            rest = x;
            let id = ui.id(("window", cmd));
            let o = ui.interact(id, b, Role::Button, &tip, true);
            let a = ui.anim(id, o.hovered);
            let red = cmd == "exit";
            ui.p.fill(b, if red { rgb(0xc42b1c) } else { t.paper3 }.alpha(a));
            let c = if red {
                t.ink2.mix(Color::WHITE, a)
            } else {
                t.ink2
            };
            ui.p.icon(icon, b, 15., c.alpha(if self.focused { 1. } else { 0.6 }));
            if cmd == "max" {
                self.max = b
            } else {
                self.holes.push(b)
            }
            if o.focused && ui.mem.key_nav {
                ui.p.round_stroke(b.inset(3., 3.), 4., t.accent, 2.)
            }
            if o.clicked {
                self.todo.push(Do::Cmd(cmd.into(), String::new()))
            }
        }
        self.tab_menu(ui);
    }
    /// Returns -1 or 1 when the tab was dragged past a neighbour.
    fn one_tab(&mut self, ui: &mut Ui, r: Rect, i: usize) -> Option<isize> {
        let (t, ar) = (ui.t, ui.ar);
        let tab = &self.tabs[i];
        let (id, name, tool, dirty) = (tab.id, tab.name.clone(), tab.tool, tab.dirty());
        let on = self.active == Some(id);
        let close_tip = ui.tr("Close", "إغلاق").to_owned();
        let c = Theme::get(tool, t.dark).accent;
        let wid = ui.id(("doc tab", id));
        let over = ui.over(r);
        if over
            && ui.ev
                == (Event::Down {
                    button: Button::Middle,
                    clicks: 1,
                    touch: false,
                })
        {
            ui.ev = Event::None;
            self.todo.push(Do::Close(vec![id]));
        }
        let xb = r.end(30., ar).0;
        let xb = rect(xb.center().x - 11., r.center().y - 9., 22., 22.);
        let label = if dirty {
            format!("{name}، {}", ui.tr("unsaved", "غير محفوظ"))
        } else {
            name.clone()
        };
        // Drawn below, but it must get presses before the tab does.
        let body = r.end(30., ar).1;
        let o = ui.interact(wid, body, Role::Tab, &label, true);
        ui.describe(Some(on), None);
        let face = rect(r.x + 2., r.y + 6., r.w - 4., r.h);
        if on {
            ui.clip(r, |ui| {
                ui.p.round(face, 8., t.paper);
                ui.p.round_stroke(face, 8., t.line, 1.)
            });
        } else {
            let a = ui.anim(wid, over);
            if a > 0. {
                ui.p.round(
                    rect(face.x, face.y, face.w, 29.),
                    7.,
                    t.paper3.alpha(0.8 * a),
                )
            }
        }
        let (ic, tx) = rect(r.x + 4., r.y + 5., r.w - 8., r.h - 5.).start(26., ar);
        ui.p.round(
            rect(ic.center().x - 1.5, ic.center().y - 7., 4., 14.),
            1.5,
            c,
        );
        let tx = tx.end(26., ar).1;
        home::side(
            ui,
            tx,
            &home::shown(&name),
            13.,
            if on { 600 } else { 400 },
            if on { t.ink } else { t.ink2 },
        );
        if o.focused && ui.mem.key_nav {
            ui.p.round_stroke(
                rect(face.x + 2., face.y + 2., face.w - 4., 27.),
                6.,
                t.accent,
                2.,
            )
        }
        let x = (on || over || !dirty) && (on || over);
        if dirty && !ui.over(xb) {
            ui.p.ellipse(rect(xb.center().x - 4., xb.center().y - 4., 8., 8.), c)
        } else if x {
            if ui.over(xb) {
                ui.p.round(xb, 5., t.paper3.mix(t.ink, 0.08))
            }
            ui.p.icon("close", xb, 13., t.ink2)
        }
        let xid = ui.id(("x", id));
        let xo = ui.interact(xid, xb, Role::Button, &close_tip, true);
        if xo.focused && ui.mem.key_nav {
            ui.p.round_stroke(xb, 5., t.accent, 2.)
        }
        if xo.clicked {
            self.todo.push(Do::Close(vec![id]))
        }
        let path = self.tabs[i]
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        ui.tooltip(&o, r, &path.unwrap_or(name));
        if matches!(ui.ev, Event::None) && o.held && !on {
            self.select(Some(id));
            ui.again()
        }
        if o.clicked {
            self.select(Some(id))
        }
        if o.right {
            self.context = id;
            let m = ui.id("tab menu");
            ui.open_menu_at_pointer(m)
        }
        if ui.is_active(wid) && self.tabs.len() > 1 {
            let dx = ui.pos().x - ui.press_pos().x;
            if dx.abs() > 8. || self.drag.is_some() {
                self.drag = Some(dx);
                ui.cursor(Cursor::SizeWE);
                let p = ui.pos().x;
                let dir = if p < r.x - r.w * 0.1 {
                    -1
                } else if p > r.right() + r.w * 0.1 {
                    1
                } else {
                    0
                };
                let dir = if ar { -dir } else { dir };
                if dir != 0 && !(i == 0 && dir < 0) {
                    return Some(dir);
                }
            }
        } else if ui.mem.captured().then_some(()).is_none() {
            self.drag = None
        }
        None
    }
    fn tab_menu(&mut self, ui: &mut Ui) {
        let id = ui.id("tab menu");
        if !ui.popup_open(id) {
            return;
        }
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let c = self.context;
        let Some(i) = self.tabs.iter().position(|t| t.id == c) else {
            return ui.close_popup(id);
        };
        let has = self.tabs[i].path.is_some();
        let items = [
            item("close", l("Close", "إغلاق")).key("Ctrl+W"),
            item("others", l("Close others", "إغلاق الأخرى")).on(self.tabs.len() > 1),
            item("after", l("Close tabs after this", "إغلاق ما بعده")).on(i + 1 < self.tabs.len()),
            item(
                "reopen",
                l("Reopen closed document", "إعادة فتح المستند المغلق"),
            )
            .key("Ctrl+Shift+T")
            .on(!self.shared.closed.borrow().is_empty()),
            separator(),
            item("move", l("Move to a new window", "نقل إلى نافذة جديدة"))
                .on(self.tabs.len() > 1 && self.tabs[i].editor.is_some() && !self.tabs[i].saving),
            separator(),
            item("copypath", l("Copy path", "نسخ المسار")).on(has),
            item("showtab", l("Show in folder", "إظهار في المجلد")).on(has),
        ];
        let Some(p) = ui.menu(id, &items, 220.) else {
            return;
        };
        let ids = |f: &dyn Fn(usize) -> bool| {
            Do::Close(
                self.tabs
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| f(*n))
                    .map(|t| t.1.id)
                    .collect(),
            )
        };
        let d = match p.cmd.as_str() {
            "close" => Do::Close(vec![c]),
            "others" => ids(&|n| n != i),
            "after" => ids(&|n| n > i),
            "showtab" => Do::Show(self.tabs[i].path.clone().unwrap_or_default()),
            "copypath" => {
                if let Some(p) = &self.tabs[i].path {
                    warraq_ui::clipboard::set_text(&p.to_string_lossy())
                }
                return;
            }
            x => Do::Cmd(x.into(), c.to_string()),
        };
        self.todo.push(d)
    }
    fn menu_row(&mut self, ui: &mut Ui, r: Rect, menus: &[(String, Vec<Item>)]) {
        let (t, ar) = (ui.t, ui.ar);
        ui.p.fill(r, t.paper);
        let (mut x, _) = (r.start(6., ar).1, 0);
        let mut boxes = vec![];
        for (i, (name, _)) in menus.iter().enumerate() {
            let w = ui.measure(name, 13., 400) + 20.;
            let (b, y) = x.start(w, ar);
            x = y;
            boxes.push(b);
            let b = b.inset(0., 3.);
            let id = ui.id(("menu title", i));
            let pop = ui.id(("menu", i));
            let o = ui.interact(id, b, Role::MenuItem, name, true);
            let open = ui.popup_open(pop);
            let a = ui.anim(id, o.hovered || open);
            if a > 0. {
                ui.p.round(b, 6., t.paper3.alpha(a))
            }
            if o.focused && ui.mem.key_nav && !open {
                ui.p.round_stroke(b, 6., t.accent, 2.)
            }
            ui.label(b, name, 13., 400, t.ink, Align::Center);
            // Presses open at once; moving along the bar switches menus.
            let hover = o.hovered && self.menu_open.is_some_and(|m| m != i) && ui.mem.popup_open();
            if (o.held
                && !open
                && matches!(ui.mem.active_press(), Some(p) if b.contains(p))
                && self.menu_open.is_none())
                || (o.clicked && !open && self.menu_open.is_none())
                || hover
            {
                self.menu_open = Some(i)
            }
        }
        // Left and Right move between open menus when the menu itself did not use them.
        if let Some(i) = self.menu_open {
            let pop = ui.id(("menu", i));
            if !ui.popup_open(pop) {
                if self.menu_shown == Some(i) || i >= boxes.len() {
                    // Closed by Escape or a press elsewhere.
                    self.menu_open = None;
                    self.menu_shown = None
                } else {
                    ui.mem.close_popups();
                    ui.open_popup(pop, boxes[i]);
                }
            }
        }
        if let Some(i) = self.menu_open {
            let pop = ui.id(("menu", i));
            self.menu_shown = Some(i);
            let pick = ui.menu(pop, &menus[i].1, 230.);
            if let Some(p) = pick {
                self.menu_open = None;
                self.menu_shown = None;
                if i == 0 || i + 1 == menus.len() {
                    self.todo.push(Do::Cmd(p.cmd, p.arg))
                } else {
                    self.edit(&p.cmd, &p.arg)
                }
            } else if let Event::Key(k @ (key::LEFT | key::RIGHT)) = ui.ev {
                let n = menus.len();
                let step = if (k == key::RIGHT) != ar { 1 } else { n - 1 };
                ui.ev = Event::None;
                let next = (i + step) % n;
                self.menu_open = Some(next);
                self.menu_shown = Some(next);
                ui.mem.close_popups();
                let id = ui.id(("menu", next));
                ui.open_popup(id, boxes[next]);
            }
        }
        // Save state at the far end.
        if let Some(d) = self.now().filter(|t| t.editor.is_some()) {
            let s = if d.saving {
                ui.tr("Saving…", "جارٍ الحفظ…")
            } else if d.dirty() {
                ui.tr("Unsaved changes", "تغييرات غير محفوظة")
            } else if d.path.is_some() {
                ui.tr("Saved", "محفوظ")
            } else {
                ""
            };
            if x.w > 170. {
                ui.label(x.end(14., ar).1, s, 12., 400, t.ink2, Align::End)
            }
        }
        ui.p.line(
            pt(r.x, r.bottom() - 0.5),
            pt(r.right(), r.bottom() - 0.5),
            t.line,
            1.,
        );
    }
    fn changed_bar(&mut self, ui: &mut Ui, r: Rect, i: usize) {
        let t = ui.t;
        ui.p.fill(r, t.paper2);
        ui.p.fill(r, t.warn.alpha(0.14));
        let dirty = self.tabs[i].dirty();
        let (a, b, m) = if ui.ar {
            (
                "إعادة التحميل",
                "إبقاء نسختي",
                if dirty {
                    "غيّر برنامج آخر هذا الملف. إعادة التحميل تتجاهل تعديلاتك غير المحفوظة."
                } else {
                    "غيّر برنامج آخر هذا الملف."
                },
            )
        } else {
            (
                "Reload",
                "Keep mine",
                if dirty {
                    "Another program changed this file. Reloading discards your unsaved changes."
                } else {
                    "Another program changed this file."
                },
            )
        };
        let (wa, wb) = (ui.button_width(a, ""), ui.button_width(b, ""));
        let (x, rest) = r.inset(14., 6.).end(wa, ui.ar);
        let (y, rest) = rest.end(wb + 8., ui.ar);
        ui.label(rest, m, 13., 500, t.ink, Align::Start);
        if ui.button(x, a, "", false, true) {
            self.todo.push(Do::Cmd("reload".into(), String::new()))
        }
        if ui.button(y.start(wb, ui.ar).0, b, "", false, true) {
            self.tabs[i].changed = false
        }
    }
    fn toasts(&mut self, ui: &mut Ui) {
        let Some((s, at)) = &self.toast else { return };
        let ms = at.elapsed().as_millis() as u32;
        if ms > 4200 {
            self.toast = None;
            return;
        }
        ui.wake(4250 - ms);
        let s = s.clone();
        let w = (ui.measure(&s, 13.5, 500) + 36.).min(ui.size.w - 40.);
        let r = rect((ui.size.w - w) / 2., ui.size.h - 92., w, 40.);
        ui.layer(90, r, |ui| {
            let t = ui.t;
            ui.p.shadow(r, 9., 14., Color::BLACK.alpha(0.25));
            ui.p.round(r, 9., t.ink);
            ui.label(r.inset(14., 0.), &s, 13.5, 500, t.paper, Align::Center);
            ui.mem.access.push(Access {
                id: ui.id("toast"),
                role: Role::Status,
                label: s.clone(),
                value: None,
                rect: r,
                on: None,
                enabled: true,
                focusable: false,
            })
        })
    }
    // ---- dialogs ----
    fn dialogs(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.dialog.pop() else {
            return;
        };
        let keep = match &mut d {
            Dialog::Print(p, pages) => match p.ui(ui, &**pages) {
                None => true,
                Some(a) => {
                    if let Dialog::Print(_, pages) = d {
                        self.output = Some((pages, a))
                    }
                    ui.again();
                    return;
                }
            },
            Dialog::Message(a, b) => {
                let h = 130. + text_height(ui, b, 400.);
                let ok = ui.tr("OK", "حسنًا").to_owned();
                let (x, y) = ui.modal("message", 440., h, a, |ui, r| {
                    ui.paragraph(r, b, 13.5, ui.t.ink);
                    buttons(ui, r, &[&ok]).is_some()
                });
                !(x || y)
            }
            Dialog::Unsaved(ids) => self.unsaved(ui, ids),
            Dialog::Losses(id, list) => {
                let (title, body, go, copy, no) = if ui.ar {
                    (
                        "الحفظ بهذه الصيغة يغيّر المستند",
                        "لا يمكن الاحتفاظ بما يلي في صيغة الملف الأصلي:",
                        "حفظ على أي حال",
                        "حفظ نسخة…",
                        "إلغاء",
                    )
                } else {
                    (
                        "Saving in this format changes the document",
                        "The original file format cannot keep:",
                        "Save anyway",
                        "Save a copy…",
                        "Cancel",
                    )
                };
                let list = list
                    .iter()
                    .map(|s| format!("• {s}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                let h = (160. + text_height(ui, &list, 440.)).min(520.);
                let (x, y) = ui.modal("losses", 480., h, title, |ui, r| {
                    let k = ui.paragraph(r, body, 13.5, ui.t.ink2) + 8.;
                    let q = rect(r.x, r.y + k, r.w, r.h - k - 50.);
                    let th = text_height(ui, &list, r.w - 14.);
                    ui.scroll("loss list", q, th, |ui, a| {
                        ui.paragraph(rect(a.x, a.y, a.w - 14., a.h), &list, 13.5, ui.t.ink)
                    });
                    buttons(ui, r, &[copy, go, no])
                });
                match y {
                    Some(0) => self.todo.push(Do::Cmd("saveas".into(), id.to_string())),
                    Some(1) => {
                        if let Some(t) = self.tab(*id) {
                            t.losses_ok = true
                        }
                        self.todo.push(Do::Cmd("save".into(), id.to_string()))
                    }
                    Some(_) => self.closing = None,
                    None if x => self.closing = None,
                    None => {}
                }
                !(x || y.is_some())
            }
            Dialog::Conflict(id) => {
                let (title, body, go, copy, no) = if ui.ar {
                    (
                        "تغيّر الملف على القرص",
                        "عدّل برنامج آخر هذا الملف منذ أن فتحته. يمكنك حفظ عملك في ملف جديد أو استبدال النسخة الموجودة.",
                        "استبدال",
                        "حفظ نسخة…",
                        "إلغاء",
                    )
                } else {
                    (
                        "The file changed on disk",
                        "Another program changed this file after you opened it. Save your work to a new file or replace the version on disk.",
                        "Replace",
                        "Save a copy…",
                        "Cancel",
                    )
                };
                let (x, y) = ui.modal("conflict", 470., 210., title, |ui, r| {
                    ui.paragraph(r, body, 13.5, ui.t.ink);
                    buttons(ui, r, &[copy, go, no])
                });
                match y {
                    Some(0) => self.todo.push(Do::Cmd("saveas".into(), id.to_string())),
                    Some(1) => {
                        if let Some(t) = self.tab(*id) {
                            t.stamp = None;
                            t.changed = false
                        }
                        self.todo.push(Do::Cmd("save".into(), id.to_string()))
                    }
                    Some(_) => self.closing = None,
                    None if x => self.closing = None,
                    None => {}
                }
                !(x || y.is_some())
            }
            Dialog::Link(url) => {
                let (title, go, no) = if ui.ar {
                    ("فتح الرابط في المتصفح؟", "فتح", "إلغاء")
                } else {
                    ("Open this link in your browser?", "Open", "Cancel")
                };
                let h = (120. + text_height(ui, url, 420.)).min(360.);
                let (x, y) = ui.modal("link", 460., h, title, |ui, r| {
                    ui.paragraph(r, &format!("\u{2066}{url}\u{2069}"), 13.5, ui.t.ink2);
                    buttons(ui, r, &[go, no])
                });
                if y == Some(0) {
                    self.todo.push(Do::Cmd("link".into(), url.clone()))
                }
                !(x || y.is_some())
            }
            Dialog::Settings => self.settings(ui),
            Dialog::Recovery => self.recovery(ui),
            Dialog::Palette => self.palette(ui),
            Dialog::Keys => self.keys(ui),
            Dialog::About => {
                let (title, body) = if ui.ar {
                    (
                        "حول وَرَّاق",
                        "محرر مستندات عربي وإنجليزي يعمل على جهازك. تبقى ملفاتك على هذا الجهاز، ولا يرسل البرنامج أي بيانات استخدام.\n\nالخطوط المرفقة: IBM Plex Sans Arabic وAmiri وTinos وخطوط أخرى برخصة SIL Open Font License أو Apache. توجد نصوص التراخيص في مجلد البرنامج.",
                    )
                } else {
                    (
                        "About Warraq",
                        "An Arabic and English document suite that runs on your device. Your files stay on this device and no usage data is sent.\n\nBundled fonts, including IBM Plex Sans Arabic, Amiri and Tinos, use the SIL Open Font License or Apache License. The license texts are in the application folder.",
                    )
                };
                let v = env!("CARGO_PKG_VERSION");
                let (x, _) = ui.modal("about", 460., 330., title, |ui, r| {
                    let c = r.top(66.).0;
                    home::mark(
                        ui.p,
                        rect(c.center().x - 24., c.y + 8., 48., 30.),
                        ui.t.ink,
                        8.,
                    );
                    let s = format!("{} {v}", Tool::Warraq.name(ui.ar));
                    ui.label(
                        rect(r.x, r.y + 50., r.w, 28.),
                        &s,
                        16.,
                        600,
                        ui.t.ink,
                        Align::Center,
                    );
                    ui.paragraph(rect(r.x, r.y + 92., r.w, 150.), body, 13., ui.t.ink2);
                });
                !x
            }
        };
        if keep {
            // Dialogs opened meanwhile go on top.
            self.dialog.insert(0, d);
            if self.dialog.len() > 1 {
                let d = self.dialog.remove(0);
                let n = self.dialog.len();
                self.dialog.insert(n - 1, d);
            }
        } else {
            ui.again()
        }
    }
    fn unsaved(&mut self, ui: &mut Ui, ids: &[u64]) -> bool {
        let names: Vec<String> = ids
            .iter()
            .filter_map(|i| self.tabs.iter().find(|t| t.id == *i))
            .map(|t| t.name.clone())
            .collect();
        let one = names.len() == 1;
        let (title, save, drop, no) = if ui.ar {
            (
                "حفظ التغييرات؟",
                if one { "حفظ" } else { "حفظ الكل" },
                "عدم الحفظ",
                "إلغاء",
            )
        } else {
            (
                "Save changes?",
                if one { "Save" } else { "Save all" },
                "Don't save",
                "Cancel",
            )
        };
        let body = if one {
            if ui.ar {
                format!("ستفقد تغييراتك في {} إن لم تحفظها.", bidi(&names[0]))
            } else {
                format!(
                    "Your changes to {} will be lost if you don't save them.",
                    bidi(&names[0])
                )
            }
        } else {
            let list = names
                .iter()
                .take(8)
                .map(|n| format!("• {}", bidi(n)))
                .collect::<Vec<_>>()
                .join("\n");
            format!(
                "{}\n{list}",
                ui.tr(
                    "These documents have unsaved changes:",
                    "في هذه المستندات تغييرات غير محفوظة:"
                )
            )
        };
        let h = 128. + text_height(ui, &body, 400.);
        let (x, y) = ui.modal("unsaved", 440., h, title, |ui, r| {
            ui.paragraph(r, &body, 13.5, ui.t.ink);
            buttons(ui, r, &[save, drop, no])
        });
        match y {
            Some(0) => {
                for i in ids {
                    self.todo.push(Do::Cmd("save".into(), i.to_string()))
                }
            }
            Some(1) => {
                for i in ids {
                    if let Some(t) = self.tab(*i) {
                        t.clean = t.editor.as_ref().map_or(0, |e| e.revision());
                        t.touched = false
                    }
                }
                self.todo.push(Do::Close(vec![]))
            }
            Some(_) => self.closing = None,
            None if x => self.closing = None,
            None => {}
        }
        !(x || y.is_some())
    }
    fn settings(&mut self, ui: &mut Ui) -> bool {
        let mut s = self.shared.settings.borrow().clone();
        let old = s.clone();
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let mut act = None;
        let (x, _) = ui.modal("settings", 600., 590., l("Settings", "الإعدادات"), |ui, r| {
            ui.scroll("settings body", r, 640., |ui, a| {
                let a = a.end(14., ar).1;
                let mut y = a.y;
                let head = |ui: &mut Ui, y: &mut f32, s: &str| {
                    ui.label(rect(a.x, *y + 4., a.w, 26.), s, 13., 600, ui.t.ink2, Align::Start);
                    ui.p.line(pt(a.x, *y + 32.), pt(a.right(), *y + 32.), ui.t.line, 1.);
                    *y += 42.
                };
                let row = |ui: &mut Ui, y: &mut f32, s: &str, w: f32| {
                    let r = rect(a.x, *y, a.w, 34.);
                    let (c, n) = r.end(w, ar);
                    ui.label(n, s, 13.5, 400, ui.t.ink, Align::Start);
                    *y += 44.;
                    c
                };
                head(ui, &mut y, l("Appearance", "المظهر"));
                let c = row(ui, &mut y, l("Language", "اللغة"), 270.);
                let mut n = ar as usize;
                if ui.segments("language", c, &["English", "العربية"], &mut n) {
                    s.arabic = Some(n == 1)
                }
                let c = row(ui, &mut y, l("Theme", "السمة"), 270.);
                let mut n = s.look as usize;
                if ui.segments(
                    "theme",
                    c,
                    &[l("System", "النظام"), l("Light", "فاتح"), l("Dark", "داكن")],
                    &mut n,
                ) {
                    s.look = [Look::System, Look::Light, Look::Dark][n]
                }
                let c = row(ui, &mut y, l("Interface size", "حجم الواجهة"), 130.);
                const Z: [f32; 7] = [0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75];
                let names: Vec<String> = Z.iter().map(|z| format!("{:.0}%", z * 100.)).collect();
                let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                let at = Z.iter().position(|z| (z - s.scale).abs() < 0.01).unwrap_or(2);
                if let Some(i) = ui.select("scale", c, l("Interface size", "حجم الواجهة"), &names, at) {
                    s.scale = Z[i]
                }
                y += 8.;
                head(ui, &mut y, l("Files and recovery", "الملفات والاسترداد"));
                let c = row(
                    ui,
                    &mut y,
                    l("Keep a recovery copy of unsaved work", "الاحتفاظ بنسخة استرداد للعمل غير المحفوظ"),
                    190.,
                );
                const S: [u32; 5] = [5, 15, 60, 300, 0];
                let names = [
                    l("Every 5 seconds", "كل 5 ثوانٍ"),
                    l("Every 15 seconds", "كل 15 ثانية"),
                    l("Every minute", "كل دقيقة"),
                    l("Every 5 minutes", "كل 5 دقائق"),
                    l("Off", "إيقاف"),
                ];
                let at = S.iter().position(|v| *v == s.autosave).unwrap_or(1);
                if let Some(i) = ui.select("autosave", c, l("Recovery copy", "نسخة الاسترداد"), &names, at) {
                    s.autosave = S[i]
                }
                let c = row(ui, &mut y, "", a.w);
                ui.checkbox(
                    c,
                    l("Reopen documents from the last session", "إعادة فتح مستندات الجلسة السابقة"),
                    &mut s.restore,
                );
                let c = row(ui, &mut y, "", a.w);
                let clear = l("Clear list", "مسح القائمة");
                let (b, c) = c.end(ui.button_width(clear, ""), ar);
                if ui.checkbox(c, l("Remember recent files", "تذكّر الملفات الأخيرة"), &mut s.keep_recent)
                    && !s.keep_recent
                {
                    s.recent.clear()
                }
                if ui.button(b, clear, "", false, !s.recent.is_empty()) {
                    s.recent.clear()
                }
                y += 8.;
                head(ui, &mut y, l("Performance", "الأداء"));
                let c = row(ui, &mut y, "", a.w);
                ui.checkbox(
                    c,
                    l("Use the graphics processor for drawing", "استخدام معالج الرسوميات للعرض"),
                    &mut s.hardware,
                );
                y += 8.;
                head(ui, &mut y, l("Privacy and storage", "الخصوصية والتخزين"));
                let h = ui.paragraph(
                    rect(a.x, y, a.w, 60.),
                    l(
                        "Documents are processed on this device. Warraq makes no network connections and collects no usage data. Settings and recovery copies are kept in your Windows profile.",
                        "تُعالَج المستندات على هذا الجهاز. لا يتصل وَرَّاق بالشبكة ولا يجمع بيانات الاستخدام. تُحفظ الإعدادات ونسخ الاسترداد في ملف تعريف Windows الخاص بك.",
                    ),
                    13.,
                    ui.t.ink2,
                );
                y += h + 10.;
                let b = l("Open data folder", "فتح مجلد البيانات");
                let w = ui.button_width(b, "folder");
                if ui.button(rect(a.x, y, a.w, 34.).start(w, ar).0, b, "folder", false, true) {
                    act = crate::settings::home().ok().map(|h| Do::Show(h.join("settings.json")))
                }
            })
        });
        self.todo.extend(act);
        if s != old {
            let g = warraq_ui::gfx::gfx();
            if s.hardware != old.hardware {
                g.software.set(!s.hardware);
                g.reset_device()
            }
            *self.shared.settings.borrow_mut() = s;
            self.shared.store();
            self.todo.push(Do::Cmd("look".into(), String::new()));
            ui.again()
        }
        !x
    }
    fn recovery(&mut self, ui: &mut Ui) -> bool {
        let list: Vec<(String, Tool, u64)> = self
            .shared
            .drafts
            .borrow()
            .iter()
            .map(|d| {
                let i = d.info();
                let k = editors::for_name(&d.path().to_string_lossy());
                (i.name, k.map_or(Tool::Warraq, |k| k.0.tool), i.when)
            })
            .collect();
        if list.is_empty() {
            return false;
        }
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let h = (204. + list.len() as f32 * 50.).min(540.);
        let mut act = None;
        let (x, all) = ui.modal("recovery", 560., h, l("Unsaved work", "عمل غير محفوظ"), |ui, r| {
            let k = ui.paragraph(
                r,
                l(
                    "Warraq closed before these documents were saved. Open them to continue, then save them where you like.",
                    "أُغلق وَرَّاق قبل حفظ هذه المستندات. افتحها للمتابعة ثم احفظها حيث تشاء.",
                ),
                13.,
                ui.t.ink2,
            ) + 8.;
            let q = rect(r.x, r.y + k, r.w, r.h - k - 48.);
            ui.scroll("drafts", q, list.len() as f32 * 50., |ui, a| {
                for (i, (name, tool, when)) in list.iter().enumerate() {
                    let r = rect(a.x, a.y + i as f32 * 50., a.w, 48.).end(12., ar).1;
                    let (ic, rest) = r.start(42., ar);
                    home::file_icon(ui, rect(ic.center().x - 11., ic.center().y - 14., 22., 28.), *tool);
                    let (o, d) = (l("Open", "فتح"), l("Delete", "حذف"));
                    ui.scope(i, |ui| {
                        let (b, rest) = rest.end(ui.button_width(o, ""), ar);
                        if ui.button(b.inset(0., 8.), o, "", false, true) {
                            act = Some((i, true))
                        }
                        let (b, rest) = rest.end(ui.button_width(d, "") + 8., ar);
                        if ui.link(b.inset(4., 9.), d) {
                            act = Some((i, false))
                        }
                        let n = if name.is_empty() { l("Untitled", "بلا عنوان") } else { name };
                        home::side(ui, rect(rest.x, rest.y + 5., rest.w, 21.), &home::shown(n), 14., 500, ui.t.ink);
                        let when = home::date(*when, ar);
                        ui.label(rect(rest.x, rest.y + 25., rest.w, 18.), &when, 12., 400, ui.t.ink2, Align::Start);
                    })
                }
            });
            buttons(ui, r, &[l("Open all", "فتح الكل"), l("Later", "لاحقًا")])
        });
        if let Some((i, open)) = act {
            self.todo.push(Do::Cmd(
                if open { "recover" } else { "forgetdraft" }.into(),
                i.to_string(),
            ))
        }
        if all == Some(0) {
            for _ in 0..list.len() {
                self.todo.push(Do::Cmd("recover".into(), "0".into()))
            }
        }
        !(x || all.is_some() || matches!(act, Some((_, true))))
    }
    fn commands(&self) -> Vec<(String, &'static str, Do, bool)> {
        fn walk(
            list: &[Item],
            pre: &str,
            editor: bool,
            out: &mut Vec<(String, &'static str, Do, bool)>,
        ) {
            for i in list.iter().filter(|i| !i.sep && i.enabled) {
                let n = format!("{pre} › {}", i.label);
                if i.sub.is_empty() {
                    if i.cmd != "palette" && !i.cmd.is_empty() {
                        out.push((n, i.key, Do::Cmd(i.cmd.clone(), i.arg.clone()), editor))
                    }
                } else {
                    walk(&i.sub, &n, editor, out)
                }
            }
        }
        let mut out = vec![];
        let m = self.menus();
        for (i, (n, list)) in m.iter().enumerate() {
            walk(list, n, i > 0 && i + 1 < m.len(), &mut out)
        }
        for t in &self.tabs {
            out.push((
                format!("{} › {}", self.tr("Document", "مستند"), bidi(&t.name)),
                "",
                Do::Tab(t.id),
                false,
            ))
        }
        out
    }
    fn palette(&mut self, ui: &mut Ui) -> bool {
        let q = fold(&self.find.text);
        let words: Vec<&str> = q.split_whitespace().collect();
        let mut list = self.commands();
        list.retain(|c| {
            let n = fold(&c.0);
            words.iter().all(|w| n.contains(w))
        });
        list.truncate(200);
        let title = ui.tr("Find a command", "البحث عن أمر").to_owned();
        let hint = ui
            .tr("Type what you want to do", "اكتب ما تريد فعله")
            .to_owned();
        let mut run = None;
        for (k, d) in [(key::DOWN, 1), (key::UP, -1isize)] {
            if ui.ev == Event::Key(k) && !list.is_empty() {
                ui.ev = Event::None;
                self.pick = (self.pick as isize + d).rem_euclid(list.len() as isize) as usize;
                ui.again();
            }
        }
        if ui.ev == Event::Key(key::ENTER) {
            ui.ev = Event::None;
            run = Some(self.pick)
        }
        self.pick = self.pick.min(list.len().saturating_sub(1));
        let (mut find, pick) = (std::mem::take(&mut self.find), self.pick);
        let mut hot = pick;
        let (x, typed) = ui.modal("palette", 560., 440., &title, |ui, r| {
            let typed = ui.text_box("palette text", r.top(36.).0, &title, &hint, &mut find);
            let q = r.top(44.).1;
            ui.scroll_to("commands", pick as f32 * 34., pick as f32 * 34. + 34., q.h);
            ui.scroll("commands", q, list.len() as f32 * 34., |ui, a| {
                for (i, c) in list.iter().enumerate() {
                    let b = rect(a.x, a.y + i as f32 * 34., a.w - 10., 33.);
                    if !b.overlaps(&q) {
                        continue;
                    }
                    let id = ui.id(("command", i));
                    let o = ui.interact(id, b, Role::MenuItem, &c.0, true);
                    if i == pick {
                        ui.p.round(b, 6., ui.t.accent_soft)
                    } else if o.hovered {
                        ui.p.round(b, 6., ui.t.paper3.alpha(0.6));
                        if ui.ev == Event::Move {
                            hot = i
                        }
                    }
                    let (k, n) = b.inset(12., 0.).end(130., ui.ar);
                    ui.label(n, &c.0, 13.5, 400, ui.t.ink, Align::Start);
                    ui.label(k, c.1, 12., 400, ui.t.ink2, Align::End);
                    if o.clicked {
                        run = Some(i)
                    }
                }
            });
            if list.is_empty() {
                let s = ui
                    .tr("No matching command.", "لا يوجد أمر مطابق.")
                    .to_owned();
                ui.label(q.top(60.).0, &s, 13.5, 400, ui.t.ink2, Align::Center)
            }
            typed
        });
        self.find = find;
        self.pick = if typed { 0 } else { hot };
        if let Some(c) = run.and_then(|i| list.into_iter().nth(i)) {
            match c.2 {
                Do::Cmd(a, b) if c.3 => self.edit(&a, &b),
                d => self.todo.push(d),
            }
            return false;
        }
        !x
    }
    fn keys(&mut self, ui: &mut Ui) -> bool {
        let mut list: Vec<(String, String)> = self
            .commands()
            .into_iter()
            .filter(|c| !c.1.is_empty())
            .map(|c| (c.0, c.1.to_string()))
            .collect();
        let l = |a: &str, b: &str| if ui.ar { b } else { a }.to_string();
        list.extend([
            (l("Next document", "المستند التالي"), "Ctrl+Tab".into()),
            (
                l("Previous document", "المستند السابق"),
                "Ctrl+Shift+Tab".into(),
            ),
            (
                l(
                    "Go to a document by position",
                    "الانتقال إلى مستند حسب ترتيبه",
                ),
                "Alt+1…9".into(),
            ),
            (
                l("Reopen closed document", "إعادة فتح المستند المغلق"),
                "Ctrl+Shift+T".into(),
            ),
            (l("Menu bar", "شريط القوائم"), "Alt, F10".into()),
        ]);
        let title = l("Keyboard shortcuts", "اختصارات لوحة المفاتيح");
        let (x, _) = ui.modal("keys", 560., 520., &title, |ui, r| {
            ui.scroll("key list", r, list.len() as f32 * 30., |ui, a| {
                for (i, (n, k)) in list.iter().enumerate() {
                    let b = rect(a.x, a.y + i as f32 * 30., a.w - 12., 30.);
                    if i % 2 == 0 {
                        ui.p.round(b, 4., ui.t.paper2.alpha(0.7))
                    }
                    let (kr, nr) = b.inset(10., 0.).end(150., ui.ar);
                    ui.label(nr, n, 13., 400, ui.t.ink, Align::Start);
                    ui.label(kr, k, 12.5, 500, ui.t.ink2, Align::End);
                }
            })
        });
        !x
    }
    // ---- actions ----
    /// Runs everything the last frame asked for.
    pub fn after(&mut self, host: &dyn Host) {
        let (m, f) = (host.maximized(), host.focused());
        if (m, f) != (self.maximized, self.focused) {
            (self.maximized, self.focused) = (m, f);
            host.repaint()
        }
        let mut work = false;
        for _ in 0..8 {
            let r = std::mem::take(&mut self.requests);
            let d = std::mem::take(&mut self.todo);
            if r.is_empty() && d.is_empty() && self.output.is_none() {
                break;
            }
            work = true;
            for (id, r) in r {
                self.request(host, id, r)
            }
            for d in d {
                self.act(host, d)
            }
            if let Some((p, a)) = self.output.take() {
                self.output(host, &*p, a)
            }
        }
        if work {
            host.repaint()
        }
        let title = match self.now() {
            Some(t) => format!(
                "{}{} · {}",
                if t.dirty() { "• " } else { "" },
                t.name,
                t.tool.name(self.ar())
            ),
            None => Tool::Warraq.name(self.ar()).into(),
        };
        if title != self.title {
            host.title(&title);
            self.title = title
        }
    }
    fn act(&mut self, host: &dyn Host, d: Do) {
        match d {
            Do::New(t) => self.new_doc(t),
            Do::Open => self.open(host),
            Do::Path(p) => {
                self.open_path(host, &p);
            }
            Do::Pin(p) => {
                if let Some(r) = self
                    .shared
                    .settings
                    .borrow_mut()
                    .recent
                    .iter_mut()
                    .find(|r| r.path == p)
                {
                    r.pinned = !r.pinned
                }
                self.shared.store()
            }
            Do::Forget(p) => {
                self.shared
                    .settings
                    .borrow_mut()
                    .recent
                    .retain(|r| r.path != p);
                self.shared.store()
            }
            Do::Show(p) => {
                if !host.reveal(&p) {
                    let s = self
                        .tr(
                            "The file is no longer in that folder.",
                            "لم يعد الملف في ذلك المجلد.",
                        )
                        .to_owned();
                    self.toast(s)
                }
            }
            Do::Recovery => self.dialog.push(Dialog::Recovery),
            Do::Tab(id) => self.select(Some(id)),
            Do::Close(ids) => self.close(host, ids),
            Do::Cmd(c, a) => self.command(host, &c, &a),
        }
    }
    pub fn command(&mut self, host: &dyn Host, c: &str, a: &str) {
        let id = a.parse().ok().or(self.active);
        match c {
            "new" => {
                if let Some(t) = Tool::EDITORS.into_iter().find(|t| t.name(false) == a) {
                    self.new_doc(t)
                }
            }
            "template" => {
                let (t, n) = a.split_once('/').unwrap_or((a, ""));
                let k = editors::KINDS.iter().find(|k| k.tool.name(false) == t);
                if let Some(k) = k {
                    let name = self.untitled(k.tool);
                    let e = (k.from_template)(n, self.ar());
                    self.add(name, k.tool, Some(e));
                }
            }
            "open" => self.open(host),
            "path" => {
                self.open_path(host, Path::new(a));
            }
            "save" => {
                if let Some(i) = id {
                    self.save(host, i)
                }
            }
            "saveas" => {
                if let Some(i) = id {
                    self.save_as(host, i)
                }
            }
            "saveall" => {
                let v: Vec<_> = self
                    .tabs
                    .iter()
                    .filter(|t| t.dirty())
                    .map(|t| t.id)
                    .collect();
                for i in v {
                    self.save(host, i)
                }
            }
            "show" => {
                if let Some(p) = self.now().and_then(|t| t.path.clone()) {
                    self.act(host, Do::Show(p))
                }
            }
            "close" => {
                if let Some(i) = id {
                    self.close(host, vec![i])
                }
            }
            "exit" => self.exit(host),
            "min" => host.minimize(),
            "max" => host.toggle_max(),
            "window" => host.new_window(Shell::new(self.shared.clone())),
            "move" => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| Some(t.id) == id && !t.saving && t.editor.is_some())
                {
                    let t = self.tabs.remove(i);
                    if self.active == id {
                        self.active = self.tabs.get(i).or(self.tabs.last()).map(|t| t.id)
                    }
                    let mut s = Shell::new(self.shared.clone());
                    s.active = Some(t.id);
                    s.tabs.push(Tab {
                        drafting: false,
                        ..t
                    });
                    host.new_window(s)
                }
            }
            "next" | "previous" => {
                let n = self.tabs.len() + 1;
                let at = self
                    .tabs
                    .iter()
                    .position(|t| Some(t.id) == self.active)
                    .map_or(0, |i| i + 1);
                let to = (at + if c == "next" { 1 } else { n - 1 }) % n;
                let id = to.checked_sub(1).map(|i| self.tabs[i].id);
                self.select(id)
            }
            "reopen" => {
                let p = self.shared.closed.borrow_mut().pop();
                if let Some(p) = p {
                    self.open_path(host, &p);
                }
            }
            "reload" => self.reload(host),
            "print" | "exportpdf" => {
                let pages = self
                    .now()
                    .and_then(|t| t.editor.as_ref())
                    .and_then(|e| e.pages());
                match pages.filter(|p| p.count() > 0) {
                    Some(p) if c == "exportpdf" => {
                        self.output(host, &*p, PrintAction::ExportPdf(PrintOptions::default()))
                    }
                    Some(p) => {
                        let name = self.now().map_or(String::new(), |t| t.name.clone());
                        self.dialog
                            .push(Dialog::Print(Box::new(PrintDialog::new(&name, 0)), p))
                    }
                    None => {
                        let s = self
                            .tr("There is nothing to print.", "لا يوجد ما يُطبع.")
                            .to_owned();
                        self.toast(s)
                    }
                }
            }
            "settings" => self.dialog.push(Dialog::Settings),
            "palette" => {
                self.find = TextEdit::default();
                self.pick = 0;
                self.dialog.push(Dialog::Palette)
            }
            "keys" => self.dialog.push(Dialog::Keys),
            "about" => self.dialog.push(Dialog::About),
            "fullscreen" => {
                let on = !host.is_fullscreen();
                self.chrome = !on;
                host.fullscreen(on)
            }
            "look" => host.look_changed(),
            "link" => {
                if !host.link(a) {
                    let s = self
                        .tr("The link could not be opened.", "تعذّر فتح الرابط.")
                        .to_owned();
                    self.toast(s)
                }
            }
            "recover" | "forgetdraft" => {
                let i = a.parse().unwrap_or(0);
                if i >= self.shared.drafts.borrow().len() {
                    return;
                }
                let d = self.shared.drafts.borrow_mut().remove(i);
                if c == "recover" {
                    self.recover(host, d)
                } else {
                    d.discard()
                }
            }
            _ => self.edit(c, a),
        }
    }
    /// Prints or exports pages. Both draw on this thread because the pages belong to it.
    fn output(&mut self, host: &dyn Host, pages: &dyn Pages, a: PrintAction) {
        let ar = self.ar();
        let name = self.now().map_or(String::new(), |t| t.name.clone());
        match a {
            PrintAction::Cancel => {}
            PrintAction::Print(o) => match warraq_output::print(host.owner(), &name, pages, &o) {
                Ok(()) => self.toast(if ar {
                    "أُرسل المستند إلى الطابعة"
                } else {
                    "Sent to the printer"
                }),
                Err(s) => self.error(
                    if ar {
                        "لم تكتمل الطباعة"
                    } else {
                        "The document was not printed"
                    },
                    s,
                ),
            },
            PrintAction::ExportPdf(o) => {
                let title = if ar {
                    "تصدير بصيغة PDF"
                } else {
                    "Export as PDF"
                };
                let f = [("PDF".to_string(), "pdf".to_string())];
                let Some((p, _)) = host.save_file(title, stem(&name), &f, 0, self.dir().as_deref())
                else {
                    return;
                };
                let meta = Meta {
                    title: stem(&name).into(),
                    author: String::new(),
                    language: if ar { "ar" } else { "en" }.into(),
                };
                match warraq_output::pdf_with(pages, &meta, &o) {
                    Ok(b) => {
                        let wrote = move |p: &Path| {
                            document::save(p, &b, None)
                                .map(|_| ())
                                .map_err(|e| io_text(&e, ar))
                        };
                        let q = p.clone();
                        spawn(
                            &self.tx,
                            host.waker(),
                            move || wrote(&q),
                            move |r| Some(Done::Exported(p, r.unwrap_or(Err(String::new())))),
                        )
                    }
                    Err(s) => self.error(
                        if ar {
                            "لم يُنشأ ملف PDF"
                        } else {
                            "The PDF was not created"
                        },
                        s,
                    ),
                }
            }
        }
    }
    fn untitled(&self, tool: Tool) -> String {
        let base = editors::role(tool, self.ar());
        let base = match (tool, self.ar()) {
            (Tool::Daftar, false) => "Workbook",
            (Tool::Daftar, true) => "مصنف",
            (Tool::Midad, false) => "Document",
            (Tool::Midad, true) => "مستند",
            (Tool::Minbar, false) => "Presentation",
            (Tool::Minbar, true) => "عرض",
            (Tool::Qalam, false) => "PDF",
            (Tool::Qalam, true) => "ملف PDF",
            _ => base.0,
        };
        (1..)
            .map(|n| format!("{base} {n}"))
            .find(|n| self.tabs.iter().all(|t| t.name != *n))
            .unwrap_or_default()
    }
    fn add(&mut self, name: String, tool: Tool, editor: Option<Box<dyn Editor>>) -> u64 {
        let id = self.shared.next();
        self.tabs.push(Tab {
            id,
            name,
            tool,
            path: None,
            ext: String::new(),
            stamp: None,
            time: None,
            clean: editor.as_ref().map_or(0, |e| e.revision()),
            editor,
            touched: false,
            saving: false,
            draft: None,
            draft_rev: None,
            drafting: false,
            view: String::new(),
            losses_ok: false,
            changed: false,
        });
        self.select(Some(id));
        id
    }
    pub fn new_doc(&mut self, tool: Tool) {
        if let Some(k) = editors::of(tool) {
            let n = self.untitled(tool);
            self.add(n, tool, Some((k.blank)(self.ar())));
        }
    }
    fn dir(&self) -> Option<PathBuf> {
        self.now()
            .and_then(|t| t.path.as_ref()?.parent().map(|p| p.to_owned()))
    }
    fn open(&mut self, host: &dyn Host) {
        let ar = self.ar();
        let all: Vec<String> = editors::KINDS
            .iter()
            .flat_map(|k| k.opens.iter().map(|e| e.to_string()))
            .collect();
        let mut f = vec![(self.tr("All documents", "كل المستندات").to_string(), all)];
        f.extend(editors::KINDS.iter().map(|k| {
            (
                editors::role(k.tool, ar).0.to_string(),
                k.opens.iter().map(|e| e.to_string()).collect(),
            )
        }));
        let title = self.tr("Open", "فتح").to_owned();
        for p in host.open_files(&title, &f, true, self.dir().as_deref()) {
            self.open_path(host, &p);
        }
    }
    pub fn open_path(&mut self, host: &dyn Host, p: &Path) -> Option<u64> {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.to_owned());
        if let Some(t) = self
            .tabs
            .iter()
            .find(|t| t.path.as_ref().is_some_and(|q| same(q, &p)))
        {
            let id = t.id;
            self.select(Some(id));
            return Some(id);
        }
        let name = p.file_name()?.to_string_lossy().into_owned();
        let Some((kind, ext)) = editors::for_name(&name) else {
            let title = self
                .tr("This file type is not supported", "نوع الملف غير مدعوم")
                .to_owned();
            let s = if self.ar() {
                format!("لا يستطيع وَرَّاق فتح {}.", bidi(&name))
            } else {
                format!("Warraq cannot open {}.", bidi(&name))
            };
            self.error(title, s);
            return None;
        };
        let id = self.add(name, kind.tool, None);
        let t = self.tab(id)?;
        t.path = Some(p.clone());
        t.ext = ext.into();
        self.load(host, id, p, kind, ext);
        Some(id)
    }
    fn load(
        &self,
        host: &dyn Host,
        id: u64,
        p: PathBuf,
        kind: &'static editors::Kind,
        ext: &'static str,
    ) {
        let ar = self.ar();
        spawn(
            &self.tx,
            host.waker(),
            move || {
                let time = time_of(&p);
                let b = document::read(&p).map_err(|e| io_text(&e, ar))?;
                let stamp = document::stamp(&b);
                (kind.open)(b, ext).map(|make| Ready { make, stamp, time })
            },
            move |r| {
                let r = r.unwrap_or_else(|_| {
                    Err(if ar {
                        "الملف تالف أو يستخدم ميزة غير مدعومة."
                    } else {
                        "The file is damaged or uses an unsupported feature."
                    }
                    .into())
                });
                Some(Done::Read(id, r))
            },
        )
    }
    fn reload(&mut self, host: &dyn Host) {
        let Some(id) = self.active else { return };
        let Some(t) = self.tab(id) else { return };
        let (Some(p), Some(k)) = (t.path.clone(), editors::for_name(&t.name)) else {
            return;
        };
        if let Some(e) = &t.editor {
            t.view = e.view_state()
        }
        t.changed = false;
        self.load(host, id, p, k.0, k.1)
    }
    fn recover(&mut self, host: &dyn Host, d: Draft) {
        let info = d.info();
        let Some((kind, ext)) = editors::for_name(&d.path().to_string_lossy()) else {
            return;
        };
        let name = if info.name.is_empty() {
            self.untitled(kind.tool)
        } else {
            let n = stem(&info.name).to_string();
            format!("{n} ({})", self.tr("recovered", "مسترد"))
        };
        let id = self.add(name, kind.tool, None);
        let p = d.path().to_owned();
        if let Some(t) = self.tab(id) {
            t.touched = true;
            t.draft = Some(d)
        }
        self.load(host, id, p, kind, ext)
    }
    fn save(&mut self, host: &dyn Host, id: u64) {
        let ar = self.ar();
        let Some(t) = self.tab(id) else { return };
        let Some(e) = &t.editor else { return };
        if t.saving {
            return;
        }
        let known = e.formats().iter().any(|f| f.ext == t.ext);
        let Some(p) = t.path.clone().filter(|_| known) else {
            return self.save_as(host, id);
        };
        if !t.losses_ok {
            let l = e.losses(ar);
            if !l.is_empty() {
                self.select(Some(id));
                return self.dialog.push(Dialog::Losses(id, l));
            }
        }
        let (ext, stamp) = (t.ext.clone(), t.stamp);
        self.write(host, id, p, ext, stamp, true)
    }
    fn save_as(&mut self, host: &dyn Host, id: u64) {
        let title = self.tr("Save as", "حفظ باسم").to_owned();
        let Some(t) = self.tab(id) else { return };
        let Some(e) = &t.editor else { return };
        if t.saving {
            return;
        }
        let f = e.formats();
        let list: Vec<_> = f
            .iter()
            .map(|f| (f.label.clone(), f.ext.to_string()))
            .collect();
        let sel = f.iter().position(|f| f.ext == t.ext).unwrap_or(0);
        let name = stem(&t.name).to_string();
        let dir = t
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_owned());
        let Some((mut p, n)) = host.save_file(&title, &name, &list, sel, dir.as_deref()) else {
            self.closing = None;
            return;
        };
        // A typed ending wins over the list.
        let low = p.to_string_lossy().to_lowercase();
        let n = f
            .iter()
            .enumerate()
            .filter(|(_, f)| low.ends_with(&format!(".{}", f.ext)))
            .max_by_key(|(_, f)| f.ext.len())
            .map(|x| x.0)
            .unwrap_or_else(|| {
                let mut s = p.as_os_str().to_owned();
                s.push(format!(".{}", f[n].ext));
                p = s.into();
                n
            });
        if self
            .tabs
            .iter()
            .any(|t| t.id != id && t.path.as_ref().is_some_and(|q| same(q, &p)))
        {
            let (a, b) = if self.ar() {
                (
                    "الملف مفتوح",
                    "هذا الملف مفتوح في تبويب آخر. أغلقه أولًا أو اختر اسمًا آخر.",
                )
            } else {
                (
                    "The file is open",
                    "This file is open in another tab. Close it first or choose another name.",
                )
            };
            self.closing = None;
            return self.error(a, b);
        }
        self.write(host, id, p, f[n].ext.into(), None, f[n].full)
    }
    fn write(
        &mut self,
        host: &dyn Host,
        id: u64,
        path: PathBuf,
        ext: String,
        expect: Option<Stamp>,
        adopt: bool,
    ) {
        let Some(t) = self.tab(id) else { return };
        let Some(e) = &mut t.editor else { return };
        let rev = e.revision();
        let job = match e.save(&ext) {
            Ok(j) => j,
            Err(s) => {
                self.closing = None;
                let a = self
                    .tr("The document was not saved", "لم يُحفظ المستند")
                    .to_owned();
                return self.error(a, s);
            }
        };
        t.saving = true;
        let (p, x) = (path.clone(), ext.clone());
        spawn(
            &self.tx,
            host.waker(),
            move || {
                let b = job().map_err(SaveError::Encode)?;
                let s = document::save(&p, &b, expect).map_err(SaveError::Io)?;
                Ok((s, time_of(&p)))
            },
            move |r| {
                Some(Done::Saved {
                    tab: id,
                    rev,
                    path,
                    ext: x,
                    adopt,
                    r: r.unwrap_or(Err(SaveError::Encode(String::new()))),
                })
            },
        )
    }
    fn request(&mut self, host: &dyn Host, id: u64, r: Request) {
        match r {
            Request::PickFile { tag, title, exts } => {
                let f = [(title.clone(), exts.iter().map(|e| e.to_string()).collect())];
                if let Some(p) = host
                    .open_files(&title, &f, false, self.dir().as_deref())
                    .pop()
                {
                    spawn(
                        &self.tx,
                        host.waker(),
                        {
                            let p = p.clone();
                            move || document::read(&p)
                        },
                        move |r| r.ok().map(|r| Done::Picked(id, tag, p, r)),
                    )
                }
            }
            Request::SaveFile { name, ext, job } => {
                let title = self.tr("Save a copy", "حفظ نسخة").to_owned();
                let f = [(ext.to_uppercase(), ext.to_string())];
                if let Some((p, _)) =
                    host.save_file(&title, stem(&name), &f, 0, self.dir().as_deref())
                {
                    let ar = self.ar();
                    spawn(
                        &self.tx,
                        host.waker(),
                        {
                            let p = p.clone();
                            move || {
                                document::save(&p, &job()?, None)
                                    .map(|_| ())
                                    .map_err(|e| io_text(&e, ar))
                            }
                        },
                        move |r| Some(Done::Exported(p, r.unwrap_or(Err(String::new())))),
                    )
                }
            }
            Request::Toast(s) => self.toast(s),
            Request::Error(s) => {
                let t = self.tr("Something went wrong", "حدثت مشكلة").to_owned();
                self.error(t, s)
            }
            Request::Open { name, editor } => {
                let tool = editor.tool();
                let id = self.add(name, tool, Some(editor));
                if let Some(t) = self.tab(id) {
                    t.touched = true
                }
            }
            Request::Link(u) => self.dialog.push(Dialog::Link(u)),
            Request::Work { tag, job } => {
                let ar = self.ar();
                let _ = ar;
                spawn(&self.tx, host.waker(), job, move |r| {
                    r.ok().map(|r| Done::Work(id, tag, r))
                })
            }
            Request::Fullscreen(on) => {
                self.chrome = !on;
                host.fullscreen(on)
            }
            Request::Command(c) => self.command(host, c, ""),
        }
    }
    /// Applies finished background work. Returns true when something changed.
    pub fn wake(&mut self, host: &dyn Host) -> bool {
        let mut any = false;
        while let Ok(d) = self.rx.try_recv() {
            any = true;
            self.finish(host, d)
        }
        any
    }
    fn with_editor(&mut self, id: u64, f: impl FnOnce(&mut dyn Editor, &mut Cx)) {
        let ar = self.ar();
        if let Some(e) = self.tab(id).and_then(|t| t.editor.as_mut()) {
            let mut cx = Cx {
                ar,
                requests: vec![],
            };
            f(e.as_mut(), &mut cx);
            self.requests
                .extend(cx.requests.into_iter().map(|r| (id, r)))
        }
    }
    fn finish(&mut self, host: &dyn Host, d: Done) {
        let ar = self.ar();
        match d {
            Done::Read(id, Ok(r)) => {
                let Some(t) = self.tab(id) else { return };
                let mut e = (r.make)();
                if !t.view.is_empty() {
                    e.restore_view(&t.view)
                }
                t.clean = e.revision();
                t.editor = Some(e);
                t.losses_ok = false;
                if t.draft.is_none() {
                    t.stamp = Some(r.stamp);
                    t.time = r.time;
                    t.touched = false
                }
                if let Some(p) = t.path.clone() {
                    self.shared.settings.borrow_mut().remember(&p);
                    self.shared.store()
                }
            }
            Done::Read(id, Err(s)) => {
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                let name = bidi(&self.tabs[i].name);
                if self.tabs[i].editor.is_none() {
                    // An unreadable draft keeps its files on disk.
                    self.drop_tab(i)
                }
                let title = if ar {
                    format!("تعذّر فتح {name}")
                } else {
                    format!("Could not open {name}")
                };
                self.error(title, s)
            }
            Done::Saved {
                tab,
                rev,
                path,
                ext,
                adopt,
                r,
            } => {
                let Some(t) = self.tab(tab) else { return };
                t.saving = false;
                match r {
                    Ok((stamp, time)) if adopt => {
                        t.name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        if t.ext != ext {
                            t.losses_ok = false
                        }
                        t.ext = ext;
                        t.path = Some(path.clone());
                        t.stamp = Some(stamp);
                        t.time = time;
                        t.clean = rev;
                        t.touched = false;
                        t.changed = false;
                        if !t.dirty() && !t.drafting {
                            t.draft_rev = None;
                            if let Some(d) = t.draft.take() {
                                d.discard()
                            }
                        }
                        self.shared.settings.borrow_mut().remember(&path);
                        self.shared.store();
                        if self.closing.is_some() {
                            self.todo.push(Do::Close(vec![]))
                        }
                    }
                    Ok(_) => {
                        self.closing = None;
                        let n = bidi(&path.file_name().unwrap_or_default().to_string_lossy());
                        self.toast(if ar {
                            format!("حُفظت نسخة باسم {n}")
                        } else {
                            format!("Saved a copy as {n}")
                        })
                    }
                    Err(SaveError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
                        self.select(Some(tab));
                        self.dialog.push(Dialog::Conflict(tab))
                    }
                    Err(e) => {
                        self.closing = None;
                        let s = match e {
                            SaveError::Io(e) => io_text(&e, ar),
                            SaveError::Encode(s) => s,
                        };
                        let t = if ar {
                            "لم يُحفظ المستند"
                        } else {
                            "The document was not saved"
                        };
                        let more = if ar {
                            "ما زالت تغييراتك مفتوحة هنا. يمكنك حفظ نسخة في مكان آخر."
                        } else {
                            "Your changes are still open here. You can save a copy in another place."
                        };
                        self.error(t, format!("{s}\n{more}").trim().to_string())
                    }
                }
            }
            Done::Exported(p, Ok(())) => {
                let n = bidi(&p.file_name().unwrap_or_default().to_string_lossy());
                self.toast(if ar {
                    format!("حُفظ {n}")
                } else {
                    format!("Saved {n}")
                })
            }
            Done::Exported(_, Err(s)) => self.error(
                if ar {
                    "لم يُحفظ الملف"
                } else {
                    "The file was not saved"
                },
                s,
            ),
            Done::Drafted(id, rev, ok) => {
                if let Some(t) = self.tab(id) {
                    t.drafting = false;
                    if ok {
                        t.draft_rev = Some(rev)
                    }
                    if !t.dirty() {
                        t.draft_rev = None;
                        if let Some(d) = t.draft.take() {
                            d.discard()
                        }
                    }
                }
            }
            Done::Work(id, tag, r) => self.with_editor(id, |e, cx| e.finished(tag, r, cx)),
            Done::Picked(id, tag, p, Ok(b)) => {
                self.with_editor(id, |e, cx| e.picked(tag, p, b, cx))
            }
            Done::Picked(.., Err(e)) => {
                let t = if ar {
                    "تعذّرت قراءة الملف"
                } else {
                    "The file could not be read"
                };
                self.error(t, io_text(&e, ar))
            }
            Done::Disk(id, time, changed) => {
                if let Some(t) = self.tab(id) {
                    if !t.saving {
                        t.time = time;
                        t.changed |= changed
                    }
                }
            }
        }
        let _ = host;
    }
    // ---- closing ----
    fn close(&mut self, host: &dyn Host, ids: Vec<u64>) {
        let (list, window) = self.closing.get_or_insert((vec![], false));
        list.extend(ids);
        let (list, window) = (list.clone(), *window);
        let mut wait = vec![];
        let mut saving = false;
        for id in &list {
            if let Some(i) = self.tabs.iter().position(|t| t.id == *id) {
                if self.tabs[i].saving {
                    saving = true
                } else if self.tabs[i].dirty() {
                    wait.push(*id)
                } else if !window {
                    self.drop_tab(i)
                }
            }
        }
        if saving {
            return;
        }
        if !wait.is_empty() {
            if !self.dialog.iter().any(|d| {
                matches!(
                    d,
                    Dialog::Unsaved(_) | Dialog::Losses(..) | Dialog::Conflict(_)
                )
            }) {
                if let [one] = wait[..] {
                    self.select(Some(one))
                }
                self.dialog.push(Dialog::Unsaved(wait))
            }
            return;
        }
        self.closing = None;
        if window {
            self.leave(host)
        }
    }
    fn drop_tab(&mut self, i: usize) {
        let t = self.tabs.remove(i);
        if let Some(p) = &t.path {
            self.shared.closed.borrow_mut().push(p.clone())
        }
        if self.active == Some(t.id) {
            self.active = self.tabs.get(i).or(self.tabs.last()).map(|t| t.id)
        }
        if let (Some(d), true) = (t.draft, t.editor.is_some()) {
            d.discard()
        }
    }
    pub fn exit(&mut self, host: &dyn Host) {
        let ids = self.tabs.iter().map(|t| t.id).collect();
        self.closing = Some((vec![], true));
        self.close(host, ids)
    }
    fn session(&mut self) {
        let mut s = self.shared.settings.borrow_mut();
        let keep: Vec<&Tab> = self.tabs.iter().filter(|t| t.path.is_some()).collect();
        s.active = keep
            .iter()
            .position(|t| Some(t.id) == self.active)
            .map_or(0, |i| i + 1);
        s.session = keep
            .iter()
            .map(|t| Page {
                path: t.path.clone().unwrap_or_default(),
                view: t.editor.as_ref().map_or(t.view.clone(), |e| e.view_state()),
            })
            .collect()
    }
    fn leave(&mut self, host: &dyn Host) {
        if host.only_window() {
            self.session()
        }
        self.shared.store();
        for t in std::mem::take(&mut self.tabs) {
            if let Some(d) = t.draft {
                d.discard()
            }
        }
        self.done = true;
        host.close()
    }
    // ---- periodic work ----
    pub fn second(&mut self, host: &dyn Host) -> bool {
        self.ticks += 1;
        let every = self.shared.settings.borrow().autosave as u64;
        if every > 0 && self.ticks >= self.last_draft + every {
            self.last_draft = self.ticks;
            self.drafts(host.waker(), false)
        }
        if self.ticks.is_multiple_of(20) && self.dialog.is_empty() && host.only_window() {
            let old = self.shared.settings.borrow().session.clone();
            self.session();
            if self.shared.settings.borrow().session != old {
                self.shared.store()
            }
        }
        if self.ticks.is_multiple_of(3) {
            if let Some(t) = self.now().filter(|t| !t.saving && t.editor.is_some()) {
                if let (Some(p), Some(stamp), id, old) = (t.path.clone(), t.stamp, t.id, t.time) {
                    spawn(
                        &self.tx,
                        host.waker(),
                        move || {
                            let now = time_of(&p);
                            (now != old && now.is_some()).then(|| {
                                (
                                    now,
                                    document::read(&p).is_ok_and(|b| document::stamp(&b) != stamp),
                                )
                            })
                        },
                        move |r| r.ok().flatten().map(|(n, c)| Done::Disk(id, n, c)),
                    )
                }
            }
        }
        false
    }
    /// Stores recovery copies of unsaved documents. With `wait` it finishes before returning.
    pub fn drafts(&mut self, wake: Arc<dyn Fn() + Send + Sync>, wait: bool) {
        for t in &mut self.tabs {
            if !t.dirty() || t.drafting {
                continue;
            }
            let Some(e) = &mut t.editor else { continue };
            let rev = e.revision();
            if t.draft_rev == Some(rev) {
                continue;
            }
            let Some(ext) = e.formats().first().map(|f| f.ext) else {
                continue;
            };
            let Ok(job) = e.save(ext) else { continue };
            if t.draft.is_none() {
                t.draft = Draft::new(ext).ok()
            }
            let Some(d) = &t.draft else { continue };
            let p = d.path().to_owned();
            let info = recovery::Info {
                name: t.name.clone(),
                path: t.path.clone(),
                when: crate::settings::now(),
            };
            let run = move || job().is_ok_and(|b| recovery::store(&p, &b, &info).is_ok());
            if wait {
                run();
            } else {
                t.drafting = true;
                let id = t.id;
                spawn(&self.tx, wake.clone(), run, move |r| {
                    Some(Done::Drafted(id, rev, r.unwrap_or(false)))
                })
            }
        }
    }
    pub fn drop_files(&mut self, host: &dyn Host, files: Vec<PathBuf>) {
        for p in files.into_iter().take(30) {
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let mut used = false;
            if let Some(id) = self.active.filter(|_| {
                matches!(
                    &*ext,
                    "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg"
                )
            }) {
                if let Ok(b) = document::read(&p) {
                    self.with_editor(id, |e, cx| used = e.dropped(&ext, &b, cx))
                }
            }
            if !used {
                self.open_path(host, &p);
            }
        }
    }
}
fn same(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}
/// Isolates a name inside a sentence of the other direction.
pub fn bidi(s: &str) -> String {
    format!("\u{2068}{}\u{2069}", home::shown(s))
}
/// Search form: lower case, without Arabic diacritics, one form of alef.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| !matches!(*c as u32, 0x64b..=0x652 | 0x640 | 0x2066..=0x2069))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            c => c,
        })
        .collect()
}
fn text_height(ui: &mut Ui, s: &str, w: f32) -> f32 {
    ui.layout(
        s,
        &Style::ui(13.5, 400),
        &Para {
            width: w,
            wrap: true,
            rtl: ui.ar,
            ..Default::default()
        },
    )
    .height
}
/// Row of buttons at the bottom end, the first one primary. Returns the clicked index.
fn buttons(ui: &mut Ui, r: Rect, names: &[&str]) -> Option<usize> {
    let mut x = r.bottom_strip(36.).0;
    let mut out = None;
    // Laid out from the end so the primary action comes first in reading order.
    for (i, n) in names.iter().enumerate().rev() {
        let w = ui.button_width(n, "").max(84.);
        let (b, rest) = x.end(w, ui.ar);
        x = rest.end(8., ui.ar).1;
        if ui.button(b, n, "", i == 0, true) {
            out = Some(i)
        }
    }
    out
}
