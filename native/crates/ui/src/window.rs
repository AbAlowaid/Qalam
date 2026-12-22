//! Win32 host: custom title bar with Snap support, pointer, touch, keyboard, IME, DPI and UI Automation.
use crate::{gfx::Surface, theme::*, ui::*};
use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Toggled,
    TreeId, TreeInfo, TreeUpdate,
};
use accesskit_windows::SubclassingAdapter;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Instant,
};
pub use windows::Win32::Foundation::HWND;
use windows::{
    core::{w, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{
            Accessibility::*,
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::*,
            Input::{Ime::*, KeyboardAndMouse::*, Pointer::*},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};

const WM_ACCESS: u32 = WM_APP + 10;
/// Posted by workers and other windows to run [`App::wake`].
pub const WM_WAKE: u32 = WM_APP + 11;
thread_local! {
    static CLASS: RefCell<HSTRING> = RefCell::new(HSTRING::from("WarraqWindow"));
}
fn class() -> HSTRING {
    CLASS.with(|c| c.borrow().clone())
}

/// The part of the interface that lives in one window.
pub trait App {
    fn theme(&self) -> Theme;
    fn arabic(&self) -> bool;
    fn frame(&mut self, ui: &mut Ui);
    /// Runs after each frame, outside painting. Native modal dialogs are allowed here.
    fn after(&mut self, win: &Window);
    /// Worker results or timers. Return true to repaint.
    fn wake(&mut self, win: &Window) -> bool;
    /// Return true to destroy the window now.
    fn close(&mut self, win: &Window) -> bool;
    fn drop_files(&mut self, files: Vec<PathBuf>, win: &Window);
    /// Draggable part of the title bar, minus the given holes.
    fn caption(&self) -> (Rect, Vec<Rect>);
    fn max_button(&self) -> Rect;
    /// Text from another launch of the application.
    fn message(&mut self, _data: &str, _win: &Window) {}
    fn system_changed(&mut self) {}
    /// Windows is signing out. Store unsaved work now.
    fn end_session(&mut self) {}
    /// Extra interface scale on top of the monitor DPI.
    fn zoom(&self) -> f32 {
        1.
    }
    /// Seconds since the last user action are not tracked here; called about once per second.
    fn second(&mut self, _win: &Window) -> bool {
        false
    }
}
#[derive(Clone, Copy)]
struct Finger {
    id: u32,
    start: Point,
    pos: Point,
}
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Idle,
    /// Down but undecided: tap, long press, pan or drag.
    Wait(Instant),
    Pan,
    Drag,
    Pinch,
    Done,
}
struct Input {
    clicks: u8,
    last_click: (Instant, Point, Button),
    high: Option<u16>,
    fingers: Vec<Finger>,
    touch: Touch,
    velocity: Point,
    last_pan: Instant,
}
pub struct Window {
    pub hwnd: HWND,
    app: RefCell<Option<Box<dyn App>>>,
    mem: RefCell<Mem>,
    surface: RefCell<Option<Surface>>,
    access: RefCell<Option<SubclassingAdapter>>,
    input: RefCell<Input>,
    move_pending: Cell<bool>,
    tracking: Cell<bool>,
    fullscreen: Cell<Option<WINDOWPLACEMENT>>,
    painted: Cell<bool>,
    /// An event arrived while a native dialog or another call held the application.
    missed: Cell<bool>,
    messages: RefCell<Vec<String>>,
    releasing: Cell<bool>,
    alt: Cell<bool>,
}
struct Activate(isize);
impl ActivationHandler for Activate {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        // The next frame sends the full tree.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as _)), WM_WAKE, WPARAM(1), LPARAM(0));
        }
        None
    }
}
struct Act(isize);
impl ActionHandler for Act {
    fn do_action(&mut self, r: ActionRequest) {
        let p = Box::into_raw(Box::new(r));
        unsafe {
            if PostMessageW(
                Some(HWND(self.0 as _)),
                WM_ACCESS,
                WPARAM(0),
                LPARAM(p as isize),
            )
            .is_err()
            {
                drop(Box::from_raw(p))
            }
        }
    }
}
thread_local! {
    static WINDOWS: RefCell<Vec<Rc<Window>>> = const { RefCell::new(vec![]) };
}
pub fn windows() -> Vec<Rc<Window>> {
    WINDOWS.with(|w| w.borrow().clone())
}
fn find(h: HWND) -> Option<Rc<Window>> {
    WINDOWS.with(|w| w.borrow().iter().find(|x| x.hwnd == h).cloned())
}
/// Call once at startup before creating windows. `profile` separates instances with different data folders.
pub fn init(profile: &str) {
    CLASS.with(|c| *c.borrow_mut() = HSTRING::from(format!("WarraqWindow-{profile}")));
    let name = class();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(name.as_ptr()),
            ..Default::default()
        });
    }
}
/// Finds a window of another running instance.
pub fn other_instance() -> Option<HWND> {
    unsafe { FindWindowW(&class(), None).ok().filter(|h| !h.is_invalid()) }
}
/// Hands text to another instance's window. Returns false when it did not accept it.
pub fn send_to(h: HWND, text: &str) -> bool {
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    let c = COPYDATASTRUCT {
        dwData: 0x5741_5251,
        cbData: text.len() as u32,
        lpData: text.as_ptr() as _,
    };
    let mut r = 0usize;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let ok = SendMessageTimeoutW(
            h,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&c as *const _ as isize),
            SMTO_ABORTIFHUNG,
            5000,
            Some(&mut r),
        );
        ok.0 != 0 && r == 1
    }
}
/// Windows app theme.
pub fn system_dark() -> bool {
    let mut v = 1u32;
    let mut n = 4u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as _),
            Some(&mut n),
        );
    }
    v == 0
}
pub fn high_contrast() -> Option<Theme> {
    unsafe {
        let mut h = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            h.cbSize,
            Some(&mut h as *mut _ as _),
            Default::default(),
        )
        .ok()?;
        if !h.dwFlags.contains(HCF_HIGHCONTRASTON) {
            return None;
        }
        let c = |i| {
            let v = GetSysColor(i);
            rgb((v & 255) << 16 | (v & 0xff00) | v >> 16 & 255)
        };
        Some(Theme::contrast(
            c(COLOR_WINDOW),
            c(COLOR_WINDOWTEXT),
            c(COLOR_HIGHLIGHT),
            c(COLOR_HIGHLIGHTTEXT),
        ))
    }
}
pub fn reduced_motion() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut _ as _),
            Default::default(),
        );
    }
    !on.as_bool()
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximized: bool,
}
impl Window {
    /// Creates and shows a window. A saved position is used only when it is still on a monitor.
    pub fn open(app: Box<dyn App>, at: Option<Placement>, show: bool) -> Option<Rc<Window>> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let hwnd = CreateWindowExW(
                WS_EX_ACCEPTFILES,
                &class(),
                w!("Warraq"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ok()?;
            let me = Rc::new(Window {
                hwnd,
                app: RefCell::new(Some(app)),
                mem: RefCell::new({
                    let mut m = Mem::default();
                    m.reduced_motion = reduced_motion();
                    m.pos = pt(-1., -1.);
                    m
                }),
                surface: RefCell::new(None),
                access: RefCell::new(Some(SubclassingAdapter::new(
                    hwnd,
                    Activate(hwnd.0 as isize),
                    Act(hwnd.0 as isize),
                ))),
                input: RefCell::new(Input {
                    clicks: 0,
                    last_click: (Instant::now(), pt(-99., -99.), Button::Middle),
                    high: None,
                    fingers: vec![],
                    touch: Touch::Idle,
                    velocity: pt(0., 0.),
                    last_pan: Instant::now(),
                }),
                move_pending: Cell::new(false),
                tracking: Cell::new(false),
                fullscreen: Cell::new(None),
                painted: Cell::new(false),
                missed: Cell::new(false),
                messages: RefCell::default(),
                releasing: Cell::new(false),
                alt: Cell::new(false),
            });
            WINDOWS.with(|w| w.borrow_mut().push(me.clone()));
            let _ = DwmExtendFrameIntoClientArea(
                hwnd,
                &MARGINS {
                    cyTopHeight: 1,
                    ..Default::default()
                },
            );
            me.style_frame();
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let at = at.filter(|p| {
                let r = RECT {
                    left: p.x + 40,
                    top: p.y,
                    right: p.x + p.w - 40,
                    bottom: p.y + 40,
                };
                p.w >= 200 && p.h >= 200 && !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid()
            });
            let (x, y);
            let (w, h) = match at {
                Some(p) => {
                    (x, y) = (p.x, p.y);
                    (p.w, p.h)
                }
                None => {
                    let mut mi = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    let mut c = POINT::default();
                    let _ = GetCursorPos(&mut c);
                    let _ = GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTOPRIMARY), &mut mi);
                    let a = mi.rcWork;
                    let w = (1240 * dpi / 96).min((a.right - a.left) * 94 / 100);
                    let h = (820 * dpi / 96).min((a.bottom - a.top) * 94 / 100);
                    let n = 24 * ((WINDOWS.with(|w| w.borrow().len()) as i32 - 1) % 6);
                    x = (a.left + (a.right - a.left - w) / 2 + n)
                        .min(a.right - w)
                        .max(a.left);
                    y = (a.top + (a.bottom - a.top - h) / 2 + n)
                        .min(a.bottom - h)
                        .max(a.top);
                    (w, h)
                }
            };
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            if show {
                // Paint once while hidden so the first visible frame is complete.
                me.dispatch(Event::None);
                let _ = ShowWindow(
                    hwnd,
                    if at.is_some_and(|p| p.maximized) {
                        SW_SHOWMAXIMIZED
                    } else {
                        SW_SHOW
                    },
                );
                let _ = SetForegroundWindow(hwnd);
            }
            SetTimer(Some(hwnd), 2, 1000, None);
            Some(me)
        }
    }
    fn style_frame(&self) {
        let dark = self
            .app
            .try_borrow()
            .ok()
            .and_then(|a| a.as_ref().map(|a| a.theme().dark))
            .unwrap_or(false);
        let v = BOOL(dark as i32);
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &v as *const _ as _,
                4,
            );
        }
    }
    pub fn scale(&self) -> f32 {
        let z = self
            .app
            .try_borrow()
            .ok()
            .and_then(|a| a.as_ref().map(|a| a.zoom()))
            .unwrap_or(1.);
        self.scale_with(z)
    }
    fn scale_with(&self, zoom: f32) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96. * zoom }
    }
    pub fn maximized(&self) -> bool {
        unsafe { IsZoomed(self.hwnd).as_bool() }
    }
    pub fn focused(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd }
    }
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen.get().is_some()
    }
    pub fn minimize(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
        }
    }
    pub fn toggle_max(&self) {
        unsafe {
            let _ = ShowWindow(
                self.hwnd,
                if self.maximized() {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                },
            );
        }
    }
    pub fn activate(&self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }
    pub fn set_title(&self, s: &str) {
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(s));
        }
    }
    pub fn request_close(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    pub fn repaint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
    pub fn placement(&self) -> Placement {
        let mut p = self.fullscreen.get().unwrap_or(WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        });
        if self.fullscreen.get().is_none() {
            unsafe {
                let _ = GetWindowPlacement(self.hwnd, &mut p);
            }
        }
        let r = p.rcNormalPosition;
        Placement {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
            maximized: p.showCmd == SW_SHOWMAXIMIZED.0 as u32,
        }
    }
    /// Covers the monitor the window is on, without a frame.
    pub fn set_fullscreen(&self, on: bool) {
        unsafe {
            let style = GetWindowLongW(self.hwnd, GWL_STYLE) as u32;
            if on && self.fullscreen.get().is_none() {
                let mut p = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetWindowPlacement(self.hwnd, &mut p).is_ok()
                    && GetMonitorInfoW(
                        MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST),
                        &mut mi,
                    )
                    .as_bool()
                {
                    self.fullscreen.set(Some(p));
                    SetWindowLongW(
                        self.hwnd,
                        GWL_STYLE,
                        (style & !WS_OVERLAPPEDWINDOW.0) as i32,
                    );
                    let r = mi.rcMonitor;
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOP),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                    );
                }
            } else if !on {
                if let Some(p) = self.fullscreen.take() {
                    SetWindowLongW(self.hwnd, GWL_STYLE, (style | WS_OVERLAPPEDWINDOW.0) as i32);
                    let _ = SetWindowPlacement(self.hwnd, &p);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
                    );
                }
            }
        }
    }
    /// Runs `f` with the application unless it is already running.
    pub fn with_app<R>(&self, f: impl FnOnce(&mut dyn App) -> R) -> Option<R> {
        let mut a = self.app.try_borrow_mut().ok()?;
        Some(f(a.as_mut()?.as_mut()))
    }
    fn client(&self) -> (u32, u32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        (r.right.max(0) as u32, r.bottom.max(0) as u32)
    }
    /// Handles one event, painting as many follow-up frames as the interface asks for.
    pub fn dispatch(&self, ev: Event) {
        let Ok(mut slot) = self.app.try_borrow_mut() else {
            // A native dialog is running its own message loop inside `after`.
            self.missed.set(true);
            return;
        };
        let Some(app) = slot.as_mut() else { return };
        let Ok(mut mem) = self.mem.try_borrow_mut() else {
            return;
        };
        let mut ev = ev;
        let mut rounds = 0;
        loop {
            let size = self.client();
            if size.0 == 0 || size.1 == 0 {
                break;
            }
            let k = self.scale_with(app.zoom());
            let (t, ar) = (app.theme(), app.arabic());
            let view = rect(0., 0., size.0 as f32 / k, size.1 as f32 / k);
            let e = std::mem::replace(&mut ev, Event::None);
            let mut ran = false;
            let mut paint = |e: Event, ran: &mut bool| {
                Surface::paint(&mut self.surface.borrow_mut(), self.hwnd, size, k, |p| {
                    *ran = true;
                    p.clear(t.paper);
                    Ui::frame(p, &mut mem, t, ar, view, e, |ui| app.frame(ui))
                })
            };
            if paint(e.clone(), &mut ran).is_err() {
                // The device was lost. Do not repeat an event that already ran.
                let e = if ran { Event::None } else { e };
                let _ = paint(e, &mut ran);
            }
            self.painted.set(true);
            app.after(self);
            if self.fullscreen.get().is_none() && find(self.hwnd).is_none() {
                return;
            }
            rounds += 1;
            if !mem.again || rounds > 6 {
                break;
            }
        }
        if self.missed.replace(false) {
            self.repaint()
        }
        if let Some(ms) = mem.wake {
            unsafe {
                SetTimer(Some(self.hwnd), 1, ms.max(10), None);
            }
        }
        let (focus, title) = (mem.focus, "Warraq");
        let nodes = &mem.access;
        let k = self.scale_with(app.zoom());
        let ar = app.arabic();
        drop(slot);
        if let Ok(mut a) = self.access.try_borrow_mut() {
            let q = a
                .as_mut()
                .and_then(|a| a.update_if_active(|| tree(nodes, focus, k, title, ar)));
            drop(a);
            if let Some(q) = q {
                q.raise()
            }
        }
        if let Some(r) = mem.ime {
            self.place_ime(r, k)
        }
    }
    fn place_ime(&self, r: Rect, k: f32) {
        unsafe {
            let c = ImmGetContext(self.hwnd);
            if !c.is_invalid() {
                let p = POINT {
                    x: (r.x * k) as i32,
                    y: (r.y * k) as i32,
                };
                let area = RECT {
                    left: p.x,
                    top: p.y,
                    right: p.x + 2,
                    bottom: (r.bottom() * k) as i32,
                };
                let _ = ImmSetCandidateWindow(
                    c,
                    &CANDIDATEFORM {
                        dwIndex: 0,
                        dwStyle: CFS_EXCLUDE,
                        ptCurrentPos: p,
                        rcArea: area,
                    },
                );
                let _ = ImmReleaseContext(self.hwnd, c);
            }
        }
    }
    fn set_pos(&self, p: Point) {
        if let Ok(mut m) = self.mem.try_borrow_mut() {
            m.pos = p;
            m.mods = mods();
        }
    }
    fn point(&self, l: LPARAM) -> Point {
        let k = self.scale();
        pt(
            (l.0 & 0xffff) as i16 as f32 / k,
            (l.0 >> 16 & 0xffff) as i16 as f32 / k,
        )
    }
    fn screen_point(&self, l: LPARAM) -> Point {
        let mut p = POINT {
            x: (l.0 & 0xffff) as i16 as i32,
            y: (l.0 >> 16 & 0xffff) as i16 as i32,
        };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        let k = self.scale();
        pt(p.x as f32 / k, p.y as f32 / k)
    }
    fn press(&self, button: Button, p: Point, touch: bool) {
        self.set_pos(p);
        let clicks = {
            let mut i = self.input.borrow_mut();
            let (t, q, b) = i.last_click;
            let near = (p.x - q.x).abs() < 5. && (p.y - q.y).abs() < 5.;
            let quick = t.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128;
            i.clicks = if near && quick && b == button {
                i.clicks % 3 + 1
            } else {
                1
            };
            i.last_click = (Instant::now(), p, button);
            i.clicks
        };
        self.dispatch(Event::Down {
            button,
            clicks,
            touch,
        });
    }
    fn hit_test(&self, l: LPARAM) -> u32 {
        if self.is_fullscreen() {
            return HTCLIENT;
        }
        let p = self.screen_point(l);
        let mut win = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut win);
        }
        let w = self.client().0 as f32 / self.scale();
        if !self.maximized() && p.y >= 0. && p.y < 5. {
            return if p.x < 10. {
                HTTOPLEFT
            } else if p.x > w - 10. {
                HTTOPRIGHT
            } else {
                HTTOP
            };
        }
        let covered = self.mem.try_borrow().is_ok_and(|m| m.covered(p));
        if covered {
            return HTCLIENT;
        }
        self.app
            .try_borrow()
            .ok()
            .and_then(|a| {
                let a = a.as_ref()?;
                if a.max_button().contains(p) {
                    return Some(HTMAXBUTTON);
                }
                let (c, holes) = a.caption();
                (c.contains(p) && !holes.iter().any(|h| h.contains(p))).then_some(HTCAPTION)
            })
            .unwrap_or(HTCLIENT)
    }
    // Touch: tap = click, quick move = pan, hold then move = drag, long press = right click, two fingers = zoom.
    fn touch(&self, m: u32, w: WPARAM, l: LPARAM) -> bool {
        let id = (w.0 & 0xffff) as u32;
        let mut kind = POINTER_INPUT_TYPE::default();
        if unsafe { GetPointerType(id, &mut kind) }.is_err() || kind != PT_TOUCH {
            return false;
        }
        let p = self.screen_point(l);
        enum Do {
            Nothing,
            Tap(Point),
            Pan(f32, f32),
            Zoom(f32, Point, f32, f32),
            Drag(Point),
            DragMove,
            DragEnd,
            Cancel,
        }
        let act = {
            let mut i = self.input.borrow_mut();
            match m {
                WM_POINTERDOWN => {
                    i.fingers.push(Finger {
                        id,
                        start: p,
                        pos: p,
                    });
                    i.velocity = pt(0., 0.);
                    if i.fingers.len() == 1 {
                        i.touch = Touch::Wait(Instant::now());
                        unsafe {
                            SetTimer(Some(self.hwnd), 3, 520, None);
                        }
                        Do::Nothing
                    } else {
                        let was = i.touch;
                        i.touch = Touch::Pinch;
                        if was == Touch::Drag {
                            Do::Cancel
                        } else {
                            Do::Nothing
                        }
                    }
                }
                WM_POINTERUPDATE => {
                    let Some(n) = i.fingers.iter().position(|f| f.id == id) else {
                        return true;
                    };
                    let old = i.fingers[n].pos;
                    i.fingers[n].pos = p;
                    let start = i.fingers[n].start;
                    match i.touch {
                        Touch::Wait(t) => {
                            let far = (p.x - start.x).hypot(p.y - start.y) > 9.;
                            if !far {
                                Do::Nothing
                            } else if t.elapsed().as_millis() < 220 {
                                i.touch = Touch::Pan;
                                i.last_pan = Instant::now();
                                Do::Pan(p.x - start.x, p.y - start.y)
                            } else {
                                i.touch = Touch::Drag;
                                Do::Drag(start)
                            }
                        }
                        Touch::Pan => {
                            let dt = i.last_pan.elapsed().as_secs_f32().max(0.001);
                            i.last_pan = Instant::now();
                            let (dx, dy) = (p.x - old.x, p.y - old.y);
                            i.velocity = pt(
                                i.velocity.x * 0.6 + dx / dt * 0.4,
                                i.velocity.y * 0.6 + dy / dt * 0.4,
                            );
                            Do::Pan(dx, dy)
                        }
                        Touch::Drag => Do::DragMove,
                        Touch::Pinch if i.fingers.len() >= 2 => {
                            let o = i.fingers[if n == 0 { 1 } else { 0 }].pos;
                            let d0 = (old.x - o.x).hypot(old.y - o.y).max(1.);
                            let d1 = (p.x - o.x).hypot(p.y - o.y).max(1.);
                            Do::Zoom(
                                d1 / d0,
                                pt((p.x + o.x) / 2., (p.y + o.y) / 2.),
                                (p.x - old.x) / 2.,
                                (p.y - old.y) / 2.,
                            )
                        }
                        _ => Do::Nothing,
                    }
                }
                _ => {
                    i.fingers.retain(|f| f.id != id);
                    let t = i.touch;
                    if i.fingers.is_empty() {
                        i.touch = Touch::Idle
                    }
                    match t {
                        Touch::Wait(_) if m == WM_POINTERUP => Do::Tap(p),
                        Touch::Drag if m == WM_POINTERUP => Do::DragEnd,
                        Touch::Drag => Do::Cancel,
                        Touch::Pan => {
                            if i.last_pan.elapsed().as_millis() < 60
                                && i.velocity.x.hypot(i.velocity.y) > 120.
                            {
                                unsafe {
                                    SetTimer(Some(self.hwnd), 4, 14, None);
                                }
                            }
                            Do::Nothing
                        }
                        _ => Do::Nothing,
                    }
                }
            }
        };
        match act {
            Do::Nothing => {}
            Do::Tap(p) => {
                self.press(Button::Left, p, true);
                self.dispatch(Event::Up {
                    button: Button::Left,
                });
                // Leave no hover behind.
                self.set_pos(pt(-1., -1.));
                self.dispatch(Event::Move)
            }
            Do::Pan(dx, dy) => {
                self.set_pos(p);
                self.dispatch(Event::Wheel { dx, dy })
            }
            Do::Zoom(k, c, dx, dy) => {
                self.set_pos(c);
                self.dispatch(Event::Zoom(k));
                self.dispatch(Event::Wheel { dx, dy })
            }
            Do::Drag(s) => {
                self.press(Button::Left, s, true);
                self.set_pos(p);
                self.dispatch(Event::Move)
            }
            Do::DragMove => {
                self.set_pos(p);
                self.dispatch(Event::Move)
            }
            Do::DragEnd => {
                self.set_pos(p);
                self.dispatch(Event::Up {
                    button: Button::Left,
                })
            }
            Do::Cancel => self.dispatch(Event::Cancel),
        }
        true
    }
    fn timer(&self, id: usize) {
        unsafe {
            match id {
                1 => {
                    let _ = KillTimer(Some(self.hwnd), 1);
                    self.dispatch(Event::Tick)
                }
                2 => {
                    if !self.messages.borrow().is_empty() {
                        self.waker().wake()
                    }
                    if self.with_app(|a| a.second(self)) == Some(true) {
                        self.dispatch(Event::None)
                    }
                }
                3 => {
                    let _ = KillTimer(Some(self.hwnd), 3);
                    let p = {
                        let mut i = self.input.borrow_mut();
                        if !matches!(i.touch, Touch::Wait(_)) || i.fingers.len() != 1 {
                            return;
                        }
                        i.touch = Touch::Done;
                        i.fingers[0].pos
                    };
                    self.press(Button::Right, p, true);
                    self.dispatch(Event::Up {
                        button: Button::Right,
                    })
                }
                4 => {
                    let v = {
                        let mut i = self.input.borrow_mut();
                        let v = i.velocity;
                        i.velocity = pt(v.x * 0.94, v.y * 0.94);
                        if v.x.hypot(v.y) < 30. || i.touch != Touch::Idle {
                            let _ = KillTimer(Some(self.hwnd), 4);
                            return;
                        }
                        v
                    };
                    self.dispatch(Event::Wheel {
                        dx: v.x * 0.014,
                        dy: v.y * 0.014,
                    })
                }
                _ => {}
            }
        }
    }
    fn on_message(&self, m: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        unsafe {
            match m {
                WM_NCCALCSIZE if w.0 != 0 => {
                    if self.is_fullscreen() {
                        return Some(0);
                    }
                    let r = &mut *(l.0 as *mut RECT);
                    let top = r.top;
                    DefWindowProcW(self.hwnd, m, w, l);
                    r.top = top;
                    if self.maximized() {
                        let dpi = GetDpiForWindow(self.hwnd);
                        r.top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                            + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    }
                    Some(0)
                }
                WM_NCHITTEST => {
                    let d = DefWindowProcW(self.hwnd, m, w, l).0;
                    if matches!(
                        d as u32,
                        HTLEFT | HTRIGHT | HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT
                    ) {
                        return Some(d);
                    }
                    Some(self.hit_test(l) as isize)
                }
                WM_NCMOUSEMOVE => {
                    self.set_pos(self.screen_point(l));
                    self.move_pending.set(true);
                    self.repaint();
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut t);
                    None
                }
                WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                    self.tracking.set(false);
                    self.set_pos(pt(-1., -1.));
                    self.dispatch(Event::Move);
                    None
                }
                WM_NCLBUTTONDOWN if w.0 as u32 == HTMAXBUTTON => Some(0),
                WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
                    self.toggle_max();
                    Some(0)
                }
                WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
                    // Dragging the title bar closes open menus.
                    if self.mem.try_borrow().is_ok_and(|m| m.popup_open()) {
                        self.mem.borrow_mut().close_popups();
                        self.dispatch(Event::None)
                    }
                    None
                }
                WM_NCRBUTTONUP if w.0 as u32 == HTCAPTION => {
                    let menu = GetSystemMenu(self.hwnd, false);
                    let (x, y) = (
                        (l.0 & 0xffff) as i16 as i32,
                        (l.0 >> 16 & 0xffff) as i16 as i32,
                    );
                    let c = TrackPopupMenu(menu, TPM_RETURNCMD, x, y, None, self.hwnd, None);
                    if c.0 != 0 {
                        let _ = PostMessageW(
                            Some(self.hwnd),
                            WM_SYSCOMMAND,
                            WPARAM(c.0 as usize),
                            LPARAM(0),
                        );
                    }
                    Some(0)
                }
                WM_ERASEBKGND => Some(1),
                WM_PAINT => {
                    let _ = ValidateRect(Some(self.hwnd), None);
                    let e = if self.move_pending.replace(false) {
                        Event::Move
                    } else {
                        Event::None
                    };
                    self.dispatch(e);
                    Some(0)
                }
                WM_SIZE => {
                    if w.0 != 1 && self.painted.get() {
                        self.dispatch(Event::None)
                    }
                    Some(0)
                }
                WM_GETMINMAXINFO => {
                    let k = self.scale();
                    let i = &mut *(l.0 as *mut MINMAXINFO);
                    i.ptMinTrackSize = POINT {
                        x: (420. * k) as i32,
                        y: (320. * k) as i32,
                    };
                    Some(0)
                }
                WM_DPICHANGED => {
                    let r = &*(l.0 as *const RECT);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    self.repaint();
                    Some(0)
                }
                WM_MOUSEMOVE => {
                    if !self.tracking.replace(true) {
                        let mut t = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut t);
                    }
                    let p = self.point(l);
                    let same = self.mem.try_borrow().is_ok_and(|m| m.pos == p);
                    if !same {
                        self.set_pos(p);
                        self.move_pending.set(true);
                        self.repaint();
                    }
                    Some(0)
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                    let _ = SetFocus(Some(self.hwnd));
                    SetCapture(self.hwnd);
                    let b = match m {
                        WM_LBUTTONDOWN => Button::Left,
                        WM_RBUTTONDOWN => Button::Right,
                        _ => Button::Middle,
                    };
                    self.press(b, self.point(l), false);
                    Some(0)
                }
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                    self.set_pos(self.point(l));
                    let button = match m {
                        WM_LBUTTONUP => Button::Left,
                        WM_RBUTTONUP => Button::Right,
                        _ => Button::Middle,
                    };
                    if self.move_pending.replace(false) {
                        self.dispatch(Event::Move)
                    }
                    // Release first: the click may open a native dialog.
                    if w.0 & 0x13 == 0 {
                        self.releasing.set(true);
                        let _ = ReleaseCapture();
                        self.releasing.set(false);
                    }
                    self.dispatch(Event::Up { button });
                    Some(0)
                }
                WM_CAPTURECHANGED => {
                    if !self.releasing.get() && self.mem.try_borrow().is_ok_and(|m| m.captured()) {
                        self.dispatch(Event::Cancel)
                    }
                    Some(0)
                }
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    self.set_pos(self.screen_point(l));
                    let d = (w.0 >> 16 & 0xffff) as i16 as f32 / 120.;
                    let md = mods();
                    if m == WM_MOUSEWHEEL && md.ctrl {
                        self.dispatch(Event::Zoom(1.1f32.powf(d)));
                        return Some(0);
                    }
                    let mut lines = 3u32;
                    let _ = SystemParametersInfoW(
                        SPI_GETWHEELSCROLLLINES,
                        0,
                        Some(&mut lines as *mut u32 as _),
                        Default::default(),
                    );
                    let v = d * if lines > 30 { 400. } else { lines as f32 * 33. };
                    self.dispatch(match (m, md.shift) {
                        (WM_MOUSEHWHEEL, _) => Event::Wheel { dx: -v, dy: 0. },
                        (_, true) => Event::Wheel { dx: v, dy: 0. },
                        _ => Event::Wheel { dx: 0., dy: v },
                    });
                    Some(0)
                }
                WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED => {
                    self.touch(m, w, l).then_some(0)
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let k = w.0 as u16;
                    self.alt.set(m == WM_SYSKEYDOWN && k == 18);
                    if matches!(k, 16 | 17 | 18 | 0xe5)
                        || (m == WM_SYSKEYDOWN && matches!(k, 0x73 | 0x20))
                    {
                        if let Ok(mut mm) = self.mem.try_borrow_mut() {
                            mm.mods = mods()
                        }
                        return None;
                    }
                    if let Ok(mut mm) = self.mem.try_borrow_mut() {
                        mm.mods = mods()
                    }
                    self.dispatch(Event::Key(k));
                    Some(0)
                }
                // Alt on its own opens the menu bar, like F10.
                WM_SYSKEYUP if w.0 == 18 => {
                    if self.alt.replace(false) {
                        if let Ok(mut mm) = self.mem.try_borrow_mut() {
                            mm.mods = Mods::default()
                        }
                        self.dispatch(Event::Key(key::F10))
                    }
                    Some(0)
                }
                WM_KEYUP => {
                    if let Ok(mut mm) = self.mem.try_borrow_mut() {
                        mm.mods = mods()
                    }
                    // Ctrl and Shift change drag modifiers live.
                    if matches!(w.0, 16 | 17) && self.mem.try_borrow().is_ok_and(|m| m.captured()) {
                        self.dispatch(Event::Move)
                    }
                    Some(0)
                }
                WM_SYSCHAR => (w.0 != 32).then_some(0),
                WM_CHAR => {
                    let u = w.0 as u16;
                    let s = {
                        let mut i = self.input.borrow_mut();
                        if (0xd800..0xdc00).contains(&u) {
                            i.high = Some(u);
                            return Some(0);
                        }
                        String::from_utf16_lossy(&match i.high.take() {
                            Some(h) => vec![h, u],
                            None => vec![u],
                        })
                    };
                    if !s.starts_with(|c: char| c.is_control()) {
                        self.dispatch(Event::Text(s))
                    }
                    Some(0)
                }
                WM_IME_SETCONTEXT => Some(
                    DefWindowProcW(
                        self.hwnd,
                        m,
                        w,
                        LPARAM(l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize)),
                    )
                    .0,
                ),
                WM_IME_STARTCOMPOSITION => Some(0),
                WM_IME_COMPOSITION => {
                    let c = ImmGetContext(self.hwnd);
                    let get = |kind| {
                        let n = ImmGetCompositionStringW(c, kind, None, 0);
                        let mut v = vec![0u16; n.max(0) as usize / 2];
                        ImmGetCompositionStringW(
                            c,
                            kind,
                            Some(v.as_mut_ptr() as _),
                            n.max(0) as u32,
                        );
                        String::from_utf16_lossy(&v)
                    };
                    let done = (l.0 as u32 & GCS_RESULTSTR.0 != 0).then(|| get(GCS_RESULTSTR));
                    let part = (l.0 as u32 & GCS_COMPSTR.0 != 0).then(|| get(GCS_COMPSTR));
                    let _ = ImmReleaseContext(self.hwnd, c);
                    if let Some(s) = done {
                        self.dispatch(Event::Compose(String::new()));
                        self.dispatch(Event::Text(s))
                    }
                    if let Some(s) = part {
                        self.dispatch(Event::Compose(s))
                    }
                    Some(0)
                }
                WM_IME_ENDCOMPOSITION => {
                    self.dispatch(Event::Compose(String::new()));
                    Some(0)
                }
                WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                    let c = self.mem.try_borrow().map_or(Cursor::Wait, |m| m.cursor);
                    let id = match c {
                        Cursor::Arrow => IDC_ARROW,
                        Cursor::Hand => IDC_HAND,
                        Cursor::Text => IDC_IBEAM,
                        Cursor::Cross => IDC_CROSS,
                        Cursor::Move => IDC_SIZEALL,
                        Cursor::SizeWE => IDC_SIZEWE,
                        Cursor::SizeNS => IDC_SIZENS,
                        Cursor::SizeNWSE => IDC_SIZENWSE,
                        Cursor::SizeNESW => IDC_SIZENESW,
                        Cursor::No => IDC_NO,
                        Cursor::Wait => IDC_WAIT,
                    };
                    SetCursor(LoadCursorW(None, id).ok());
                    Some(1)
                }
                WM_ACTIVATE | WM_SETFOCUS | WM_KILLFOCUS => {
                    if m == WM_ACTIVATE
                        && w.0 & 0xffff == 0
                        && self.mem.try_borrow().is_ok_and(|m| m.popup_open())
                    {
                        self.mem.borrow_mut().close_popups();
                    }
                    if let Ok(mut mm) = self.mem.try_borrow_mut() {
                        mm.mods = Mods::default()
                    }
                    self.repaint();
                    None
                }
                WM_DROPFILES => {
                    let h = HDROP(w.0 as _);
                    let files = crate::clipboard::drop_files(h);
                    let mut p = POINT::default();
                    let _ = DragQueryPoint(h, &mut p);
                    DragFinish(h);
                    let k = self.scale();
                    self.set_pos(pt(p.x as f32 / k, p.y as f32 / k));
                    self.with_app(|a| a.drop_files(files, self));
                    self.activate();
                    self.dispatch(Event::None);
                    Some(0)
                }
                WM_COPYDATA => {
                    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
                    let c = &*(l.0 as *const COPYDATASTRUCT);
                    if c.dwData != 0x5741_5251 || c.cbData > 1 << 20 || c.lpData.is_null() {
                        return Some(0);
                    }
                    let s = String::from_utf8_lossy(std::slice::from_raw_parts(
                        c.lpData as *const u8,
                        c.cbData as usize,
                    ))
                    .into_owned();
                    self.messages.borrow_mut().push(s);
                    self.activate();
                    self.waker().wake();
                    Some(1)
                }
                WM_WAKE => {
                    let news = !self.messages.borrow().is_empty();
                    let more = self.with_app(|a| {
                        for s in self.messages.take() {
                            a.message(&s, self)
                        }
                        a.wake(self)
                    });
                    if more.unwrap_or(false) || (news && more.is_some()) || w.0 == 1 {
                        self.dispatch(Event::None)
                    }
                    Some(0)
                }
                WM_ACCESS => {
                    let r = *Box::from_raw(l.0 as *mut ActionRequest);
                    let id = r.target_node.0;
                    let e = match (r.action, r.data) {
                        (Action::Click | Action::Expand, _) => Event::Activate(id),
                        (Action::Focus, _) => Event::FocusOn(id),
                        (Action::SetValue, Some(ActionData::Value(v))) => {
                            Event::SetValue(id, v.into())
                        }
                        _ => return Some(0),
                    };
                    self.dispatch(e);
                    Some(0)
                }
                WM_TIMER => {
                    self.timer(w.0);
                    Some(0)
                }
                WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                    if let Ok(mut mm) = self.mem.try_borrow_mut() {
                        mm.reduced_motion = reduced_motion()
                    }
                    self.with_app(|a| a.system_changed());
                    self.style_frame();
                    self.repaint();
                    None
                }
                WM_CLOSE => {
                    if self.with_app(|a| a.close(self)) == Some(true) {
                        let _ = DestroyWindow(self.hwnd);
                    } else {
                        self.dispatch(Event::None)
                    }
                    Some(0)
                }
                WM_QUERYENDSESSION => Some(1),
                WM_ENDSESSION => {
                    if w.0 != 0 {
                        self.with_app(|a| a.end_session());
                    }
                    Some(0)
                }
                _ => None,
            }
        }
    }
    pub fn refresh_frame(&self) {
        self.style_frame()
    }
}
fn mods() -> Mods {
    let k = |v: VIRTUAL_KEY| unsafe { GetKeyState(v.0 as i32) } < 0;
    Mods {
        ctrl: k(VK_CONTROL),
        shift: k(VK_SHIFT),
        alt: k(VK_MENU),
    }
}
fn tree(nodes: &[Access], focus: u64, k: f32, title: &str, ar: bool) -> TreeUpdate {
    const ROOT: NodeId = NodeId(0);
    let mut root = Node::new(Role::Window);
    root.set_label(title);
    root.set_language(if ar { "ar" } else { "en" });
    let mut out = Vec::with_capacity(nodes.len() + 1);
    let mut seen = std::collections::HashSet::new();
    let mut has_focus = false;
    for a in nodes {
        if a.id == 0 || !seen.insert(a.id) {
            continue;
        }
        has_focus |= a.id == focus;
        let mut n = Node::new(a.role);
        n.set_label(a.label.as_str());
        if let Some(v) = &a.value {
            n.set_value(v.as_str())
        }
        if let Some(on) = a.on {
            if matches!(a.role, Role::Tab | Role::ListBoxOption) {
                n.set_selected(on)
            } else {
                n.set_toggled(if on { Toggled::True } else { Toggled::False })
            }
        }
        n.set_bounds(accesskit::Rect {
            x0: (a.rect.x * k) as f64,
            y0: (a.rect.y * k) as f64,
            x1: (a.rect.right() * k) as f64,
            y1: (a.rect.bottom() * k) as f64,
        });
        if !a.enabled {
            n.set_disabled()
        } else if a.focusable {
            n.add_action(Action::Focus);
            if matches!(a.role, Role::TextInput | Role::MultilineTextInput) {
                n.add_action(Action::SetValue)
            } else {
                n.add_action(Action::Click);
                if a.role == Role::ComboBox {
                    n.add_action(Action::Expand)
                }
            }
        }
        out.push((NodeId(a.id), n));
    }
    root.set_children(out.iter().map(|n| n.0).collect::<Vec<_>>());
    out.push((ROOT, root));
    TreeUpdate {
        nodes: out,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: if has_focus { NodeId(focus) } else { ROOT },
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(win) = find(h) else {
        return DefWindowProcW(h, m, w, l);
    };
    if m == WM_DESTROY {
        // Unhook UI Automation while the window procedure can still be restored.
        let a = win.access.take();
        drop(a);
        return LRESULT(0);
    }
    if m == WM_NCDESTROY {
        win.surface.replace(None);
        if let Ok(mut a) = win.app.try_borrow_mut() {
            a.take();
        }
        let left = WINDOWS.with(|v| {
            let mut v = v.borrow_mut();
            v.retain(|x| x.hwnd != h);
            v.len()
        });
        if left == 0 {
            PostQuitMessage(0)
        }
        return DefWindowProcW(h, m, w, l);
    }
    match win.on_message(m, w, l) {
        Some(r) => LRESULT(r),
        None => DefWindowProcW(h, m, w, l),
    }
}
/// Runs until the last window closes.
pub fn run() {
    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
/// Posts [`App::wake`] from any thread.
#[derive(Clone, Copy)]
pub struct Waker(isize);
impl Waker {
    pub fn wake(&self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as _)), WM_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}
impl Window {
    pub fn waker(&self) -> Waker {
        Waker(self.hwnd.0 as isize)
    }
}
