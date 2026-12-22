#![windows_subsystem = "windows"]
//! Warraq for Windows. See ARCHITECTURE.md.
mod document;
mod editors;
mod home;
mod recovery;
mod settings;
mod shell;
#[cfg(test)]
mod tests;
use shell::{Host, Shared, Shell};
use std::{
    cell::Cell,
    fs::File,
    hash::Hasher,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use warraq_ui::{
    dialogs,
    theme::{Rect, Theme},
    ui::Ui,
    window::{self, App, Placement, Window, HWND},
};
struct Main {
    shell: Shell,
    closed: Cell<bool>,
    /// Files and session to open once the first frame is on screen.
    start: Option<Vec<PathBuf>>,
}
impl Host for Window {
    fn open_files(
        &self,
        title: &str,
        f: &[(String, Vec<String>)],
        many: bool,
        dir: Option<&Path>,
    ) -> Vec<PathBuf> {
        dialogs::open(self.hwnd, title, f, many, dir)
    }
    fn save_file(
        &self,
        title: &str,
        name: &str,
        f: &[(String, String)],
        sel: usize,
        dir: Option<&Path>,
    ) -> Option<(PathBuf, usize)> {
        dialogs::save(self.hwnd, title, name, f, sel, dir)
    }
    fn title(&self, s: &str) {
        self.set_title(s)
    }
    fn fullscreen(&self, on: bool) {
        self.set_fullscreen(on)
    }
    fn is_fullscreen(&self) -> bool {
        self.is_fullscreen()
    }
    fn maximized(&self) -> bool {
        self.maximized()
    }
    fn focused(&self) -> bool {
        self.focused()
    }
    fn minimize(&self) {
        self.minimize()
    }
    fn toggle_max(&self) {
        self.toggle_max()
    }
    fn close(&self) {
        self.request_close()
    }
    fn new_window(&self, s: Shell) {
        let p = self.placement();
        let d = 32;
        let at = Placement {
            x: p.x + d,
            y: p.y + d,
            maximized: false,
            ..p
        };
        Window::open(Main::app(s, None), Some(at), true);
    }
    fn only_window(&self) -> bool {
        window::windows().len() <= 1
    }
    fn reveal(&self, p: &Path) -> bool {
        dialogs::reveal(p)
    }
    fn link(&self, url: &str) -> bool {
        dialogs::open_link(url)
    }
    fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let w = self.waker();
        Arc::new(move || w.wake())
    }
    fn repaint(&self) {
        self.repaint()
    }
    fn look_changed(&self) {
        for w in window::windows() {
            w.refresh_frame();
            w.repaint()
        }
    }
    fn owner(&self) -> HWND {
        self.hwnd
    }
}
impl Main {
    fn app(shell: Shell, start: Option<Vec<PathBuf>>) -> Box<dyn App> {
        Box::new(Main {
            shell,
            closed: Cell::new(false),
            start,
        })
    }
}
impl App for Main {
    fn theme(&self) -> Theme {
        self.shell.theme()
    }
    fn arabic(&self) -> bool {
        self.shell.ar()
    }
    fn zoom(&self) -> f32 {
        self.shell.scale()
    }
    fn frame(&mut self, ui: &mut Ui) {
        self.shell.frame(ui)
    }
    fn after(&mut self, win: &Window) {
        if let Some(files) = self.start.take() {
            self.shell.start(win, files)
        }
        self.shell.after(win)
    }
    fn wake(&mut self, win: &Window) -> bool {
        self.shell.wake(win)
    }
    fn close(&mut self, win: &Window) -> bool {
        if !self.shell.done {
            self.shell.exit(win)
        }
        if self.shell.done && !self.closed.replace(true) {
            self.shell.shared.settings.borrow_mut().window = Some(win.placement());
            self.shell.shared.store()
        }
        self.shell.done
    }
    fn drop_files(&mut self, files: Vec<PathBuf>, win: &Window) {
        self.shell.drop_files(win, files)
    }
    fn caption(&self) -> (Rect, Vec<Rect>) {
        self.shell.caption()
    }
    fn max_button(&self) -> Rect {
        self.shell.max_button()
    }
    fn message(&mut self, data: &str, win: &Window) {
        for p in serde_json::from_str::<Vec<PathBuf>>(data).unwrap_or_default() {
            self.shell.open_path(win, &p);
        }
    }
    fn system_changed(&mut self) {
        read_system(&self.shell.shared)
    }
    fn end_session(&mut self) {
        self.shell.drafts(Arc::new(|| {}), true)
    }
    fn second(&mut self, win: &Window) -> bool {
        self.shell.second(win)
    }
}
fn read_system(s: &Shared) {
    s.dark.set(window::system_dark());
    s.contrast.set(window::high_contrast());
    s.system_ar
        .set(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 1);
}
/// The first process keeps this file open. Later launches hand their files to it.
fn first_instance(files: &[PathBuf]) -> Option<File> {
    let path = settings::home().ok()?.join("instance.lock");
    let start = Instant::now();
    loop {
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(&path);
        if let Ok(f) = lock {
            return Some(f);
        }
        if let Some(h) = window::other_instance() {
            let data = serde_json::to_string(files).unwrap_or_default();
            if window::send_to(h, &data) {
                return None;
            }
        }
        if start.elapsed() > Duration::from_secs(10) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}
fn main() {
    if let Ok(h) = settings::home() {
        std::panic::set_hook(Box::new(move |i| {
            let _ = std::fs::write(h.join("last-error.txt"), format!("{i}\n"));
        }));
    }
    unsafe {
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
            windows::core::w!("Warraq.Native"),
        );
    }
    let mut h = std::hash::DefaultHasher::new();
    h.write(
        settings::home()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_bytes(),
    );
    window::init(&format!("{:016x}", h.finish()));
    let files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter_map(|p| std::path::absolute(p).ok())
        .collect();
    let Some(_lock) = first_instance(&files) else {
        return;
    };
    let shared = Rc::new(Shared::default());
    let s = settings::Settings::load();
    warraq_ui::gfx::gfx().software.set(!s.hardware);
    let at = s.window;
    *shared.settings.borrow_mut() = s;
    read_system(&shared);
    *shared.drafts.borrow_mut() =
        recovery::available(|p| editors::for_name(&p.to_string_lossy()).is_some());
    if Window::open(Main::app(Shell::new(shared), Some(files)), at, true).is_some() {
        window::run()
    }
    let end = Instant::now();
    while document::WRITING.load(std::sync::atomic::Ordering::SeqCst) > 0
        && end.elapsed() < Duration::from_secs(60)
    {
        std::thread::sleep(Duration::from_millis(10))
    }
    // Graphics drivers can deadlock when thread-local devices are released under the loader lock.
    // Everything that matters is on disk by now.
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
}
