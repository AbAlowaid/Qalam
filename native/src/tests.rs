//! The shell driven through scripted Windows services and a small text editor.
use crate::{document, settings::Settings, shell::*};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use warraq_ui::{editor::*, theme::*, ui::*};
#[derive(Default)]
pub struct Note {
    text: String,
    undo: Vec<String>,
}
impl Note {
    pub fn new(s: &str) -> Note {
        Note {
            text: s.into(),
            undo: vec![],
        }
    }
}
impl Editor for Note {
    fn tool(&self) -> Tool {
        Tool::Midad
    }
    fn ui(&mut self, ui: &mut Ui, area: Rect, _cx: &mut Cx) {
        ui.p.fill(area, ui.t.desk);
        let id = ui.id("page");
        if let Event::Text(s) = ui.canvas(id, area, "Page", Some(self.text.clone())) {
            self.undo.push(self.text.clone());
            self.text += &s
        }
        ui.label(
            area,
            &self.text,
            20.,
            400,
            ui.t.ink,
            warraq_ui::text::Align::Center,
        )
    }
    fn menus(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        vec![(
            if ar { "تحرير" } else { "Edit" }.into(),
            vec![item("undo", if ar { "تراجع" } else { "Undo" })
                .key("Ctrl+Z")
                .on(!self.undo.is_empty())],
        )]
    }
    fn command(&mut self, c: &str, _: &str, _: &mut Cx) -> bool {
        if c == "undo" {
            if let Some(s) = self.undo.pop() {
                self.text = s
            }
        }
        c == "undo"
    }
    fn revision(&self) -> u64 {
        self.undo.len() as u64
    }
    fn formats(&self) -> Vec<Format> {
        vec![
            Format {
                ext: "txt",
                label: "Text".into(),
                full: true,
            },
            Format {
                ext: "docx",
                label: "Word".into(),
                full: true,
            },
        ]
    }
    fn save(&mut self, _: &str) -> Result<SaveJob, String> {
        let s = self.text.clone();
        Ok(Box::new(move || Ok(s.into_bytes())))
    }
    fn pages(&self) -> Option<Box<dyn Pages>> {
        Some(Box::new(Page(self.text.clone())))
    }
    fn losses(&self, _: bool) -> Vec<String> {
        if self.text.contains("macro") {
            vec!["Macros".into()]
        } else {
            vec![]
        }
    }
}
struct Page(String);
impl Pages for Page {
    fn count(&self) -> usize {
        1
    }
    fn size(&self, _: usize) -> (f32, f32) {
        (794., 1123.)
    }
    fn paint(&self, _: usize, p: &warraq_ui::gfx::Painter) {
        use warraq_ui::text::*;
        let l = TextLayout::plain(&self.0, &Style::ui(24., 400), &Para::default());
        p.text(&l, pt(90., 90.), Color::BLACK)
    }
}
#[test]
fn export_and_print_dialog() {
    let mut r = Rig::new(false, false, 1100., 740.);
    r.s.new_doc(Tool::Midad);
    r.sync();
    r.press("Page");
    r.text("مرحبا PDF");
    let p = r.dir.join("out.pdf");
    *r.w.save.borrow_mut() = Some(p.clone());
    r.s.command(&r.w, "exportpdf", "");
    r.settle();
    let b = std::fs::read(&p).unwrap();
    assert!(b.starts_with(b"%PDF-") && b.len() > 2000);
    r.key("Ctrl+P");
    r.settle();
    assert!(r.sees("Copies"));
    r.shot("print");
    r.key("Esc");
    assert!(!r.sees("Copies"));
}
#[derive(Default)]
struct Fake {
    save: RefCell<Option<PathBuf>>,
    title: RefCell<String>,
    windows: RefCell<Vec<Shell>>,
    closed: Cell<bool>,
    full: Cell<bool>,
}
impl Host for Fake {
    fn open_files(
        &self,
        _: &str,
        _: &[(String, Vec<String>)],
        _: bool,
        _: Option<&Path>,
    ) -> Vec<PathBuf> {
        vec![]
    }
    fn save_file(
        &self,
        _: &str,
        _: &str,
        _: &[(String, String)],
        _: usize,
        _: Option<&Path>,
    ) -> Option<(PathBuf, usize)> {
        self.save.take().map(|p| (p, 0))
    }
    fn title(&self, s: &str) {
        *self.title.borrow_mut() = s.into()
    }
    fn fullscreen(&self, on: bool) {
        self.full.set(on)
    }
    fn is_fullscreen(&self) -> bool {
        self.full.get()
    }
    fn maximized(&self) -> bool {
        false
    }
    fn focused(&self) -> bool {
        true
    }
    fn minimize(&self) {}
    fn toggle_max(&self) {}
    fn close(&self) {
        self.closed.set(true)
    }
    fn new_window(&self, s: Shell) {
        self.windows.borrow_mut().push(s)
    }
    fn only_window(&self) -> bool {
        true
    }
    fn reveal(&self, _: &Path) -> bool {
        true
    }
    fn link(&self, _: &str) -> bool {
        true
    }
    fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        Arc::new(|| {})
    }
    fn repaint(&self) {}
    fn look_changed(&self) {}
    fn owner(&self) -> warraq_ui::window::HWND {
        Default::default()
    }
}
struct Rig {
    s: Shell,
    h: Harness,
    w: Fake,
    _dir: tempfile::TempDir,
    dir: PathBuf,
}
thread_local!(static HOME: RefCell<Option<PathBuf>> = const { RefCell::new(None) });
/// Tests never touch the real profile.
pub fn data() -> PathBuf {
    HOME.with(|h| h.borrow().clone())
        .unwrap_or_else(|| std::env::temp_dir().join("warraq-native-tests"))
}
impl Rig {
    fn new(ar: bool, dark: bool, w: f32, h: f32) -> Rig {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().to_owned();
        HOME.with(|h| *h.borrow_mut() = Some(dir.join("profile")));
        let shared = Rc::new(Shared::default());
        shared.settings.borrow_mut().arabic = Some(ar);
        shared.dark.set(dark);
        Rig {
            s: Shell::new(shared),
            h: Harness::new(w, h, Tool::Warraq, dark, ar),
            w: Fake::default(),
            _dir: d,
            dir,
        }
    }
    fn sync(&mut self) {
        self.s.after(&self.w);
        self.h.theme = self.s.theme();
        self.h.ar = self.s.ar();
        self.h.send(Event::None, |u| self.s.frame(u));
        self.s.after(&self.w);
    }
    fn press(&mut self, l: &str) {
        self.h.press(l, |u| self.s.frame(u));
        self.sync()
    }
    fn key(&mut self, l: &str) {
        self.h.key(l, |u| self.s.frame(u));
        self.sync()
    }
    fn text(&mut self, l: &str) {
        self.h.text(l, |u| self.s.frame(u));
        self.sync()
    }
    /// Waits for background work.
    fn settle(&mut self) {
        let t = Instant::now();
        let mut quiet = Instant::now();
        while quiet.elapsed() < Duration::from_millis(150) && t.elapsed() < Duration::from_secs(5) {
            if self.s.wake(&self.w) {
                quiet = Instant::now();
                self.sync()
            }
            std::thread::sleep(Duration::from_millis(5))
        }
        self.sync()
    }
    fn sees(&self, l: &str) -> bool {
        self.h.mem.access.iter().any(|a| a.label.contains(l))
    }
    fn shot(&mut self, n: &str) {
        if let Some(d) = std::env::var_os("WARRAQ_RENDER_DIR") {
            self.h
                .png(&PathBuf::from(d).join(format!("shell-{n}.png")), |u| {
                    self.s.frame(u)
                })
        }
    }
    fn file(&self, n: &str, s: &str) -> PathBuf {
        let p = self.dir.join(n);
        std::fs::write(&p, s).unwrap();
        p
    }
}
#[test]
fn edit_save_conflict_and_close() {
    let mut r = Rig::new(false, false, 1100., 740.);
    let p = r.file("تقرير.txt", "One");
    r.s.open_path(&r.w, &p);
    r.settle();
    assert_eq!(*r.w.title.borrow(), "تقرير.txt · Midad");
    r.press("Page");
    r.text(" two");
    assert!(r.w.title.borrow().starts_with("• "));
    r.key("Ctrl+Z");
    assert!(
        !r.w.title.borrow().starts_with("• "),
        "undo returns to the saved state"
    );
    r.text(" three");
    r.key("Ctrl+S");
    r.settle();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "One three");
    // Another program changes the file.
    std::fs::write(&p, "theirs").unwrap();
    r.press("Page");
    r.text("!");
    r.key("Ctrl+S");
    r.settle();
    assert!(r.sees("The file changed on disk"));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "theirs");
    r.shot("conflict");
    r.press("Cancel");
    // Closing asks. Escape keeps the document.
    r.key("Ctrl+W");
    assert!(r.sees("Save changes?"));
    r.shot("unsaved");
    r.key("Esc");
    assert!(!r.sees("Save changes?") && r.sees("Page"));
    // Saving while closing goes through the conflict and then closes.
    r.key("Ctrl+W");
    r.press("Save");
    r.settle();
    r.press("Replace");
    r.settle();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "One three!");
    assert!(!r.sees("Page"), "closed after saving");
    r.key("Ctrl+Shift+T");
    r.settle();
    assert!(r.sees("Page"), "reopened");
}
#[test]
fn losses_and_discard() {
    let mut r = Rig::new(false, false, 1000., 700.);
    let p = r.file("a.docx", "macro");
    r.s.open_path(&r.w, &p);
    r.settle();
    r.press("Page");
    r.text("+");
    r.key("Ctrl+S");
    r.settle();
    assert!(r.sees("Saving in this format changes the document"));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "macro");
    r.shot("losses");
    let copy = r.dir.join("copy.txt");
    *r.w.save.borrow_mut() = Some(copy.clone());
    r.press("Save a copy…");
    r.settle();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "macro+");
    assert!(r.w.title.borrow().starts_with("copy.txt"));
    r.text("?");
    r.s.exit(&r.w);
    r.sync();
    r.press("Don't save");
    r.sync();
    assert!(r.w.closed.get());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "macro+");
    let s = Settings::load();
    assert_eq!((s.session.len(), s.active), (1, 1));
    assert_eq!(s.recent.len(), 2);
}
#[test]
fn recovery_round_trip() {
    let mut r = Rig::new(false, false, 1000., 700.);
    r.s.new_doc(Tool::Midad);
    r.sync();
    r.press("Page");
    r.text("مسودة");
    r.s.drafts(Arc::new(|| {}), true);
    let known = |p: &Path| p.extension().is_some_and(|e| e == "txt");
    assert!(
        crate::recovery::available(known).is_empty(),
        "owned while open"
    );
    // The process dies: locks are released, files stay.
    let shared = Rc::new(Shared::default());
    shared.settings.borrow_mut().arabic = Some(false);
    let dead = std::mem::replace(&mut r.s, Shell::new(shared.clone()));
    drop(dead);
    r.h = Harness::new(1000., 700., Tool::Warraq, false, false);
    *shared.drafts.borrow_mut() = crate::recovery::available(known);
    assert_eq!(shared.drafts.borrow().len(), 1);
    r.s.start(&r.w, vec![]);
    r.sync();
    assert!(r.sees("Unsaved work"));
    r.shot("recovery");
    r.press("Open all");
    r.settle();
    assert!(r
        .h
        .mem
        .access
        .iter()
        .any(|a| a.value.as_deref() == Some("مسودة")));
    assert!(r.w.title.borrow().starts_with("• Document 1 (recovered)"));
    let p = r.dir.join("kept.txt");
    *r.w.save.borrow_mut() = Some(p.clone());
    r.key("Ctrl+S");
    r.settle();
    assert_eq!(std::fs::read_to_string(p).unwrap(), "مسودة");
    assert!(crate::recovery::available(known).is_empty());
    assert_eq!(
        std::fs::read_dir(data().join("Recovery")).unwrap().count(),
        0
    );
}
#[test]
fn menus_palette_tabs_and_settings() {
    let mut r = Rig::new(false, false, 1100., 740.);
    r.sync();
    r.shot("home");
    r.key("Ctrl+N");
    r.key("Ctrl+N");
    assert!(r.sees("Document 1") && r.sees("Document 2"));
    r.press("File");
    r.shot("menu");
    assert!(r.h.mem.popup_open());
    r.key("Right");
    r.key("Down");
    r.key("Esc");
    assert!(!r.h.mem.popup_open());
    r.key("Ctrl+Shift+P");
    r.text("about");
    r.shot("palette");
    r.key("Enter");
    assert!(r.sees("About Warraq"));
    r.shot("about");
    r.key("Esc");
    r.key("Ctrl+,");
    r.shot("settings");
    r.press("العربية");
    assert!(r.s.ar());
    r.sync();
    r.shot("settings-ar");
    r.key("Esc");
    r.key("Ctrl+Tab");
    assert_eq!(*r.w.title.borrow(), "وَرَّاق");
    r.key("Ctrl+W");
    r.key("F11");
    assert!(r.w.full.get());
    r.key("F11");
    assert!(!r.w.full.get());
    assert_eq!(Settings::load().arabic, Some(true));
}
#[test]
fn home_views() {
    for (ar, dark, w, h) in [
        (false, false, 1280., 1000.),
        (true, true, 1280., 1000.),
        (true, false, 520., 900.),
    ] {
        let mut r = Rig::new(ar, dark, w, h);
        for n in ["ميزانية 2026.docx", "Quarterly report.txt", "notes.txt"] {
            let p = r.file(n, "x");
            r.s.shared.settings.borrow_mut().remember(&p);
        }
        // The profile folder is excluded, documents next to it are not.
        assert_eq!(r.s.shared.settings.borrow().recent.len(), 3);
        r.s.shared.settings.borrow_mut().recent[1].pinned = true;
        r.sync();
        r.shot(&format!("home-{ar}-{dark}-{w}"));
        r.h.hover(w / 2., h / 2., |u| r.s.frame(u));
        r.h.send(Event::Wheel { dx: 0., dy: -2000. }, |u| r.s.frame(u));
        r.press("notes.txt");
        r.settle();
        assert!(r.w.title.borrow().starts_with("notes.txt"));
        r.shot(&format!("doc-{ar}-{w}"));
    }
}
#[test]
fn unsupported_and_damaged_files() {
    let mut r = Rig::new(false, false, 900., 640.);
    let a = r.file("x.exe", "MZ");
    r.s.open_path(&r.w, &a);
    r.sync();
    assert!(r.sees("not supported"));
    r.key("Esc");
    let b = r.dir.join("bad.txt");
    std::fs::write(&b, [0xff, 0xfe, 0]).unwrap();
    r.s.open_path(&r.w, &b);
    r.settle();
    assert!(r.sees("Could not open"));
    r.press("OK");
    assert!(r.s.shared.settings.borrow().recent.is_empty());
    let _ = document::LIMIT;
}
