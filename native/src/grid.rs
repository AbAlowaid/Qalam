//! Native Daftar text grid. Numeric formulas are opt-in per window.
#![allow(unsafe_op_in_unsafe_fn)]
#[path = "formula.rs"]
mod formula;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ptr::null_mut,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{SetScrollInfo, EM_GETMODIFY, EM_SETLIMITTEXT, EM_SETSEL},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
};
type Cell = (i32, i32);
const ROWS: i32 = 100_000;
const COLS: i32 = 256;
const MK_CONTROL: usize = 8;
struct Change {
    at: Cell,
    value: Option<String>,
    rev: u64,
}
#[derive(Default)]
struct Sheet {
    rows: Vec<Vec<String>>,
    edits: BTreeMap<Cell, String>,
    history: Vec<Change>,
    redo: Vec<Change>,
    rev: u64,
    next: u64,
    saved: u64,
    delim: char,
    eol: String,
    trailing: bool,
    bom: bool,
}
impl Sheet {
    fn parse(input: &str, sep: u8) -> Option<Self> {
        if !matches!(sep, b',' | b'\t' | b';') || input.contains('\0') || input.len() > 32 << 20 {
            return None;
        }
        let mut s = Self {
            delim: sep as char,
            bom: input.starts_with('\u{feff}'),
            ..Default::default()
        };
        let src = input.strip_prefix('\u{feff}').unwrap_or(input).as_bytes();
        let mut row = vec![];
        let mut pos = 0;
        let mut fields = 0;
        while pos < src.len() {
            loop {
                fields += 1;
                if fields > 2_000_000 || row.len() >= COLS as usize {
                    return None;
                }
                let start = pos;
                let field = if src.get(pos) == Some(&b'"') {
                    pos += 1;
                    loop {
                        match *src.get(pos)? {
                            b'"' if src.get(pos + 1) == Some(&b'"') => pos += 2,
                            b'"' => {
                                pos += 1;
                                break;
                            }
                            _ => pos += 1,
                        }
                    }
                    std::str::from_utf8(&src[start + 1..pos - 1])
                        .ok()?
                        .replace("\"\"", "\"")
                } else {
                    while pos < src.len() && src[pos] != sep && !matches!(src[pos], b'\r' | b'\n') {
                        pos += 1
                    }
                    std::str::from_utf8(&src[start..pos]).ok()?.to_owned()
                };
                row.push(field);
                if src.get(pos) != Some(&sep) {
                    break;
                }
                pos += 1;
            }
            if s.rows.len() >= ROWS as usize {
                return None;
            }
            s.rows.push(std::mem::take(&mut row));
            if pos < src.len() {
                let start = pos;
                match src[pos] {
                    b'\r' if src.get(pos + 1) == Some(&b'\n') => pos += 2,
                    b'\r' | b'\n' => pos += 1,
                    _ => return None,
                }
                if s.eol.is_empty() {
                    s.eol = std::str::from_utf8(&src[start..pos]).ok()?.to_owned()
                }
                s.trailing = pos == src.len();
            }
        }
        if s.eol.is_empty() {
            s.eol = "\r\n".into()
        }
        Some(s)
    }
    fn base(&self, (r, c): Cell) -> &str {
        self.rows
            .get(r as usize)
            .and_then(|v| v.get(c as usize))
            .map_or("", String::as_str)
    }
    fn value(&self, at: Cell) -> &str {
        self.edits
            .get(&at)
            .map_or_else(|| self.base(at), String::as_str)
    }
    fn output(&self) -> String {
        let mut out = String::new();
        if self.bom {
            out.push('\u{feff}')
        }
        let height = self.rows.len().max(
            self.edits
                .keys()
                .next_back()
                .map_or(0, |k| k.0 as usize + 1),
        );
        for r in 0..height as i32 {
            if r > 0 {
                out.push_str(&self.eol)
            }
            let cols = self.rows.get(r as usize).map_or(1, Vec::len).max(
                self.edits
                    .range((r, 0)..(r, COLS))
                    .next_back()
                    .map_or(0, |(k, _)| k.1 as usize + 1),
            );
            for c in 0..cols as i32 {
                if c > 0 {
                    out.push(self.delim)
                }
                let v = self.value((r, c));
                if v.contains([self.delim, '"', '\r', '\n']) || (v.is_empty() && cols == 1) {
                    out.push('"');
                    out.push_str(&v.replace('"', "\"\""));
                    out.push('"')
                } else {
                    out.push_str(v)
                }
            }
        }
        if self.trailing {
            out.push_str(&self.eol)
        }
        out
    }
    fn apply(&mut self, change: Change) -> Change {
        let at = change.at;
        let value = match change.value {
            Some(val) => self.edits.insert(at, val),
            None => self.edits.remove(&at),
        };
        Change {
            at,
            value,
            rev: std::mem::replace(&mut self.rev, change.rev),
        }
    }
    fn edit(&mut self, at: Cell, v: String) {
        if self.value(at) == v {
            return;
        }
        self.next += 1;
        let value = (self.base(at) != v).then_some(v);
        let inverse = self.apply(Change {
            at,
            value,
            rev: self.next,
        });
        self.history.push(inverse);
        if self.history.len() > 500 {
            self.history.remove(0);
        }
        self.redo.clear();
    }
    fn undo(&mut self, redo: bool) -> Option<Cell> {
        let change = if redo {
            self.redo.pop()?
        } else {
            self.history.pop()?
        };
        let at = change.at;
        let inverse = self.apply(change);
        if redo {
            self.history.push(inverse)
        } else {
            self.redo.push(inverse)
        }
        Some(at)
    }
}
#[derive(Clone, Copy, Default)]
struct View {
    percent: i32,
    at: Cell,
    top: i32,
    left: i32,
    w: i32,
    h: i32,
    num: i32,
    cols: i32,
    rows: i32,
    ar: bool,
    width: i32,
}
impl View {
    fn offset(self, p: POINT) -> Cell {
        let x = if self.ar { self.width - p.x - 1 } else { p.x };
        (
            (p.y - self.h).max(0) / self.h,
            (x - self.num).max(0) / self.w,
        )
    }
    fn rect(self, r: i32, c: i32) -> RECT {
        let x = if c < 0 { 0 } else { self.num + self.w * c };
        let width = if c < 0 { self.num } else { self.w };
        let left = if self.ar { self.width - x - width } else { x };
        let top = (r + 1) * self.h;
        RECT {
            left,
            top,
            right: left + width,
            bottom: top + self.h,
        }
    }
    fn reveal(&mut self) {
        self.at.0 = self.at.0.clamp(0, ROWS - 1);
        self.at.1 = self.at.1.clamp(0, COLS - 1);
        self.top = self.top.clamp(self.at.0 - self.rows + 1, self.at.0).max(0);
        self.left = self.left.clamp(self.at.1 - self.cols + 1, self.at.1).max(0);
    }
}
struct Grid {
    calculator: Option<formula::Calculator>,
    sheet: Sheet,
    v: View,
    edit: HWND,
    font: HFONT,
}
thread_local! {static GRIDS:RefCell<HashMap<usize,Grid>>=RefCell::new(HashMap::new());}
// No callback into Windows while holding the mutable borrow.
fn with<R>(h: HWND, f: impl FnOnce(&mut Grid) -> R) -> R {
    GRIDS.with(|g| f(g.borrow_mut().get_mut(&(h as usize)).expect("live grid")))
}
fn wide(v: &str) -> Vec<u16> {
    v.encode_utf16().chain([0]).collect()
}
unsafe fn refresh(h: HWND) {
    let v = with(h, |g| g.v);
    for (bar, max, page, pos) in [
        (SB_HORZ, COLS, v.cols, v.left),
        (SB_VERT, ROWS, v.rows, v.top),
    ] {
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_PAGE | SIF_POS | SIF_RANGE,
            nMax: max - 1,
            nPage: page as u32,
            nPos: pos,
            ..Default::default()
        };
        SetScrollInfo(h, bar, &info, 1);
    }
    InvalidateRect(h, null_mut(), 0);
}
unsafe fn layout(h: HWND, direction: Option<i32>, anchor: Option<POINT>) {
    let dpi = GetDpiForWindow(h).max(96) as i32;
    let mut rc = RECT::default();
    GetClientRect(h, &mut rc);
    let (v, edit) = with(h, |g| {
        let v = &mut g.v;
        let prior = anchor.map(|p| v.offset(p));
        v.percent = match direction {
            Some(0) => 100,
            Some(delta) => (v.percent + 10 * delta).clamp(60, 300),
            None => v.percent,
        };
        let scaled = |base| (base * dpi * v.percent + 4800) / 9600;
        v.width = rc.right;
        v.w = scaled(132);
        v.h = scaled(32);
        v.num = scaled(72);
        v.cols = ((rc.right - v.num) / v.w).max(1);
        v.rows = (rc.bottom / v.h - 1).max(1);
        if let (Some(p), Some((r, c))) = (anchor, prior) {
            let after = v.offset(p);
            v.left = (v.left + c - after.1).clamp(0, (COLS - v.cols).max(0));
            v.top = (v.top + r - after.0).clamp(0, (ROWS - v.rows).max(0));
        }
        if anchor.is_none() || !g.edit.is_null() {
            v.reveal()
        }
        (*v, g.edit)
    });
    let font = CreateFontW(
        -(v.h / 2),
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
        w!("IBM Plex Sans Arabic"),
    );
    let old = with(h, |g| std::mem::replace(&mut g.font, font));
    if !edit.is_null() {
        let r = v.rect(v.at.0 - v.top, v.at.1 - v.left);
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        MoveWindow(edit, r.left, r.top, v.w, v.h, 1);
    }
    DeleteObject(old);
    refresh(h)
}
/// Zoom around the selection. Zero resets the view to 100%.
/// # Safety
/// The caller must own this live grid on the UI thread.
pub unsafe fn zoom(view: HWND, direction: i32) {
    layout(view, Some(direction.signum()), None);
}
// Serialize the active cell without moving focus or changing undo history.
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn snapshot(h: HWND) -> String {
    let e = with(h, |g| g.edit);
    if e.is_null() || SendMessageW(e, EM_GETMODIFY, 0, 0) == 0 {
        return with(h, |g| g.sheet.output());
    }
    let mut buf = vec![0; GetWindowTextLengthW(e) as usize + 1];
    let n = GetWindowTextW(e, buf.as_mut_ptr(), buf.len() as i32);
    let value = String::from_utf16_lossy(&buf[..n as usize]);
    with(h, |g| {
        let at = g.v.at;
        let prior = g.sheet.edits.insert(at, value);
        let out = g.sheet.output();
        if let Some(v) = prior {
            g.sheet.edits.insert(at, v);
        } else {
            g.sheet.edits.remove(&at);
        }
        out
    })
}
unsafe fn finish(h: HWND, commit: bool) {
    let e = with(h, |g| std::mem::take(&mut g.edit));
    if e.is_null() {
        return;
    }
    if commit && SendMessageW(e, EM_GETMODIFY, 0, 0) != 0 {
        let mut buf = vec![0; GetWindowTextLengthW(e) as usize + 1];
        let n = GetWindowTextW(e, buf.as_mut_ptr(), buf.len() as i32);
        let val = String::from_utf16_lossy(&buf[..n as usize]);
        with(h, |g| g.sheet.edit(g.v.at, val));
    }
    DestroyWindow(e);
    InvalidateRect(h, null_mut(), 0);
}
unsafe extern "system" fn edit_proc(
    e: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    if msg == WM_MOUSEWHEEL && w & MK_CONTROL != 0 {
        return SendMessageW(data as HWND, msg, w, l);
    }
    if msg == WM_KEYDOWN && matches!(w as u16, VK_RETURN | VK_TAB | VK_ESCAPE) {
        let h = data as HWND;
        finish(h, w as u16 != VK_ESCAPE);
        SetFocus(h);
        if w as u16 != VK_ESCAPE {
            SendMessageW(h, WM_KEYDOWN, w, l);
        }
        return 0;
    }
    DefSubclassProc(e, msg, w, l)
}
unsafe fn begin(h: HWND, first: usize) {
    let (v, value, font) = with(h, |g| {
        g.v.reveal();
        (g.v, wide(g.sheet.value(g.v.at)), g.font)
    });
    refresh(h);
    let r = v.rect(v.at.0 - v.top, v.at.1 - v.left);
    let e = CreateWindowExW(
        0,
        w!("EDIT"),
        value.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_BORDER | (ES_AUTOHSCROLL | ES_MULTILINE) as u32,
        r.left,
        r.top,
        v.w,
        v.h,
        h,
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    if e.is_null() {
        return;
    }
    with(h, |g| g.edit = e);
    SetWindowSubclass(e, Some(edit_proc), 1, h as usize);
    SendMessageW(e, WM_SETFONT, font as usize, 1);
    SendMessageW(e, EM_SETLIMITTEXT, 32 << 20, 0);
    SendMessageW(e, EM_SETSEL, 0, -1);
    SetFocus(e);
    if first != 0 {
        SendMessageW(e, WM_CHAR, first, 0);
    }
}
fn column(mut c: i32) -> String {
    let mut label = String::new();
    loop {
        label.insert(0, (b'A' + (c % 26) as u8) as char);
        c = c / 26 - 1;
        if c < 0 {
            return label;
        }
    }
}
unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    let (v, font) = with(h, |g| {
        if let Some(calc) = &mut g.calculator {
            calc.begin(&g.sheet)
        }
        (g.v, g.font)
    });
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, 0xd9dfe3);
    FillRect(dc, &ps.rcPaint, brush);
    for r in -1..=v.rows {
        for c in -1..=v.cols {
            let mut rect = v.rect(r, c);
            if rect.left >= ps.rcPaint.right
                || rect.top >= ps.rcPaint.bottom
                || rect.right <= ps.rcPaint.left
                || rect.bottom <= ps.rcPaint.top
            {
                continue;
            }
            let at = (r + v.top, c + v.left);
            let header = r < 0 || c < 0;
            let selected = !header && at == v.at;
            if at.0 >= ROWS || at.1 >= COLS {
                continue;
            }
            rect.right -= 1;
            rect.bottom -= 1;
            let highlighted = header && ((c >= 0 && at.1 == v.at.1) || (r >= 0 && at.0 == v.at.0));
            SetDCBrushColor(
                dc,
                if selected {
                    0x537a1b
                } else if highlighted {
                    0xe1efe1
                } else if header {
                    0xe7eff3
                } else {
                    0xf7fcfe
                },
            );
            FillRect(dc, &rect, brush);
            let label: Vec<u16> = if header {
                if r < 0 && c < 0 {
                    String::new()
                } else if r < 0 {
                    column(at.1)
                } else {
                    (at.0 + 1).to_string()
                }
                .encode_utf16()
                .collect()
            } else {
                with(h, |g| {
                    let raw = g.sheet.value(at);
                    if let Some(calc) = &mut g.calculator {
                        if raw.starts_with('=') {
                            return calc.display(&g.sheet, at).encode_utf16().collect();
                        }
                    }
                    raw.encode_utf16().take(1024).collect()
                })
            };
            if !label.is_empty() {
                SetTextColor(
                    dc,
                    if selected {
                        0xffffff
                    } else if highlighted {
                        0x385812
                    } else {
                        0x202328
                    },
                );
                rect.left += 6;
                rect.right -= 6;
                DrawTextW(
                    dc,
                    label.as_ptr(),
                    label.len() as i32,
                    &mut rect,
                    DT_SINGLELINE
                        | DT_VCENTER
                        | DT_NOPREFIX
                        | DT_END_ELLIPSIS
                        | if header {
                            DT_CENTER
                        } else if v.ar {
                            DT_RIGHT
                        } else {
                            0
                        },
                );
            }
        }
    }
    SelectObject(dc, old);
    EndPaint(h, &ps);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if !GRIDS.with(|g| g.borrow().contains_key(&(h as usize))) {
        return DefWindowProcW(h, msg, w, l);
    }
    match msg {
        WM_NCDESTROY => {
            if let Some(g) = GRIDS.with(|all| all.borrow_mut().remove(&(h as usize))) {
                DeleteObject(g.font);
            }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_SIZE | WM_DPICHANGED_AFTERPARENT => layout(h, None, None),
        WM_MOUSEWHEEL if w & MK_CONTROL != 0 => {
            let mut pt = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut pt);
            let direction = ((w >> 16) as i16 as i32).signum();
            if direction != 0 {
                layout(h, Some(direction), Some(pt))
            }
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => paint(h),
        WM_GETDLGCODE => return DLGC_WANTALLKEYS as isize,
        WM_COMMAND if (w >> 16) as u32 == EN_KILLFOCUS => finish(h, true),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(h);
            let v = with(h, |g| g.v);
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            let x = if v.ar { v.width - x - 1 } else { x };
            if x >= v.num && y >= v.h {
                with(h, |g| {
                    g.v.at = (v.top + y / v.h - 1, v.left + (x - v.num) / v.w);
                    g.v.reveal()
                });
                refresh(h);
                if msg == WM_LBUTTONDBLCLK {
                    begin(h, 0)
                }
            }
        }
        WM_HSCROLL | WM_VSCROLL | WM_MOUSEWHEEL => {
            finish(h, true);
            let horizontal = msg == WM_HSCROLL;
            let mut info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_TRACKPOS,
                ..Default::default()
            };
            GetScrollInfo(h, if horizontal { SB_HORZ } else { SB_VERT }, &mut info);
            with(h, |g| {
                let v = &mut g.v;
                let (pos, page, max) = if horizontal {
                    (&mut v.left, v.cols, COLS)
                } else {
                    (&mut v.top, v.rows, ROWS)
                };
                *pos = if msg == WM_MOUSEWHEEL {
                    *pos - 3 * ((w >> 16) as i16 as i32).signum()
                } else {
                    match w as u16 as i32 {
                        SB_LINELEFT => *pos - 1,
                        SB_LINERIGHT => *pos + 1,
                        SB_PAGELEFT => *pos - page,
                        SB_PAGERIGHT => *pos + page,
                        SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
                        SB_LEFT => 0,
                        SB_RIGHT => max,
                        _ => *pos,
                    }
                }
                .clamp(0, (max - page).max(0));
            });
            refresh(h)
        }
        WM_KEYDOWN => {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let key = w as u16;
            if key == VK_F2 {
                begin(h, 0);
                return 0;
            }
            with(h, |g| {
                let v = &mut g.v;
                let d = if shift { -1 } else { 1 };
                let dx = if v.ar { -1 } else { 1 };
                match key {
                    VK_LEFT => v.at.1 -= dx,
                    VK_RIGHT => v.at.1 += dx,
                    VK_UP => v.at.0 -= 1,
                    VK_DOWN => v.at.0 += 1,
                    VK_RETURN => v.at.0 += d,
                    VK_TAB => v.at.1 += d,
                    VK_NEXT => v.at.0 += v.rows,
                    VK_PRIOR => v.at.0 -= v.rows,
                    VK_HOME => {
                        v.at.1 = 0;
                        if ctrl {
                            v.at.0 = 0
                        }
                    }
                    VK_END => {
                        if ctrl {
                            v.at.0 = (g.sheet.rows.len() as i32 - 1).max(0)
                        }
                        v.at.1 = g
                            .sheet
                            .rows
                            .get(v.at.0 as usize)
                            .map_or(0, |r| r.len() as i32 - 1)
                    }
                    VK_DELETE | VK_BACK => g.sheet.edit(v.at, String::new()),
                    VK_Z | VK_Y if ctrl => {
                        if let Some(at) = g.sheet.undo(key == VK_Y || shift) {
                            v.at = at
                        }
                    }
                    _ => return,
                }
                v.reveal()
            });
            refresh(h);
        }
        WM_CHAR if w >= 32 && w != 127 => begin(h, w),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
/// Returns a hidden child or a null handle on invalid input or allocation failure.
/// # Safety
/// The caller must own the live parent window on this UI thread.
pub unsafe fn create(parent: HWND, csv: &str, delimiter: u8, ar: bool) -> HWND {
    let Some(sheet) = Sheet::parse(csv, delimiter) else {
        return null_mut();
    };
    let instance = GetModuleHandleW(null_mut());
    let class = w!("WarraqDaftarGrid");
    let wc = WNDCLASSW {
        hInstance: instance,
        lpszClassName: class,
        style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        class,
        if ar { w!("دفتر") } else { w!("Daftar") },
        WS_CHILD | WS_VSCROLL | WS_HSCROLL | WS_TABSTOP | WS_CLIPCHILDREN,
        0,
        0,
        1,
        1,
        parent,
        null_mut(),
        instance,
        null_mut(),
    );
    if !h.is_null() {
        GRIDS.with(|all| {
            all.borrow_mut().insert(
                h as usize,
                Grid {
                    calculator: None,
                    sheet,
                    v: View {
                        percent: 100,
                        ar,
                        ..Default::default()
                    },
                    font: null_mut(),
                    edit: null_mut(),
                },
            )
        });
        SendMessageW(h, WM_SIZE, 0, 0);
    }
    h
}
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn formulas(h: HWND) -> bool {
    with(h, |g| g.calculator.is_some())
}
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn toggle_formulas(h: HWND) -> bool {
    finish(h, true);
    let enabled = with(h, |g| {
        g.calculator = if g.calculator.is_some() {
            None
        } else {
            Some(Default::default())
        };
        g.calculator.is_some()
    });
    InvalidateRect(h, null_mut(), 0);
    enabled
}
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn rows(h: HWND) -> Option<Vec<Vec<String>>> {
    finish(h, true);
    with(h, |g| {
        let mut data = g.sheet.rows.clone();
        let mut fields = data.iter().map(Vec::len).sum::<usize>();
        for (&(r, c), value) in &g.sheet.edits {
            let (r, c) = (r as usize, c as usize);
            if r >= data.len() {
                data.resize_with(r + 1, Vec::new)
            }
            let row = &mut data[r];
            if c >= row.len() {
                fields += c + 1 - row.len();
                if fields > 2_000_000 {
                    return None;
                }
                row.resize_with(c + 1, String::new);
            }
            row[c] = value.clone();
        }
        Some(data)
    })
}
pub fn tsv_to_csv(input: &str) -> Option<String> {
    let mut sheet = Sheet::parse(input, b'\t')?;
    sheet.delim = ',';
    Some(sheet.output())
}
/// Commit any pending edit and serialize the sheet.
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn text(h: HWND) -> String {
    let editing = with(h, |g| g.edit);
    let focused = !editing.is_null() && GetFocus() == editing;
    finish(h, true);
    if focused {
        SetFocus(h);
    }
    with(h, |g| g.sheet.output())
}
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn dirty(h: HWND) -> bool {
    let (rev, e) = with(h, |g| (g.sheet.saved != g.sheet.rev, g.edit));
    rev || (!e.is_null() && SendMessageW(e, EM_GETMODIFY, 0, 0) != 0)
}
/// # Safety
/// The grid handle must be live and owned by this UI thread.
pub unsafe fn saved(h: HWND) {
    with(h, |g| g.sheet.saved = g.sheet.rev)
}
#[test]
fn roundtrip() {
    assert_eq!(tsv_to_csv("one,two\tthree").unwrap(), "\"one,two\",three");
    let src = "\u{feff}name,العربية,\r\n\"x,\"\"y\"\"\",\"a\r\nb\",42\r\n";
    let mut s = Sheet::parse(src, b',').unwrap();
    assert_eq!(s.output(), src);
    s.edit((1, 2), "1,2".into());
    assert_eq!(
        Sheet::parse(&s.output(), b',').unwrap().value((1, 2)),
        "1,2"
    );
    s.undo(false);
    assert_eq!(s.output(), src);
    s.undo(true);
    assert_eq!(s.value((1, 2)), "1,2");
    assert!(Sheet::parse("\"broken", b',').is_none());
    assert_eq!(column(26), "AA");
    assert_eq!(Sheet::parse("a\tb\t", b'\t').unwrap().output(), "a\tb\t");
}
#[test]
fn grid_control() {
    unsafe {
        let parent = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("grid test"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            800,
            600,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        assert!(!parent.is_null());
        for rtl in [false, true] {
            let h = create(parent, "a,b", b',', rtl);
            assert!(!h.is_null());
            MoveWindow(h, 0, 0, 780, 540, 1);
            ShowWindow(h, SW_SHOW);
            assert!(!dirty(h));
            SendMessageW(h, WM_KEYDOWN, VK_TAB as usize, 0);
            SendMessageW(h, WM_CHAR, 'ع' as usize, 0);
            assert!(dirty(h));
            let edit = with(h, |g| g.edit);
            let original = with(h, |g| g.v);
            zoom(h, 1);
            with(h, |g| {
                assert!(g.v.w > original.w);
                assert_eq!(g.v.at, original.at);
                assert_eq!(g.edit, edit);
                assert_eq!(g.sheet.rev, 0);
            });
            zoom(h, 0);
            SendMessageW(edit, WM_KEYDOWN, VK_RETURN as usize, 0);
            assert_eq!(text(h), "a,ع");
            saved(h);
            assert!(!dirty(h));
            SendMessageW(h, WM_CHAR, 'x' as usize, 0);
            let edit = with(h, |g| g.edit);
            SendMessageW(edit, WM_KEYDOWN, VK_ESCAPE as usize, 0);
            assert_eq!(text(h), "a,ع");
            SendMessageW(h, WM_MOUSEWHEEL, 120 << 16, 0);
            assert!(!formulas(h));
            assert!(toggle_formulas(h));
            with(h, |g| {
                g.sheet.edit(g.v.at, "=2*3".into());
                let calc = g.calculator.as_mut().unwrap();
                calc.begin(&g.sheet);
                assert_eq!(calc.display(&g.sheet, g.v.at), "6");
            });
            SendMessageW(h, WM_KEYDOWN, VK_F2 as usize, 0);
            let edit = with(h, |g| g.edit);
            assert_eq!(GetWindowTextLengthW(edit), 4);
            assert_eq!(rows(h).unwrap()[1][1], "=2*3");
            assert!(text(h).contains("=2*3"));
            assert!(!toggle_formulas(h));
            let point = POINT {
                x: if rtl { original.width - 350 } else { 350 },
                y: 380,
            };
            let cell = |v: View| {
                let (r, c) = v.offset(point);
                (v.top + r, v.left + c)
            };
            let before = with(h, |g| (cell(g.v), g.v.at, g.sheet.rev));
            let mut screen = point;
            ClientToScreen(h, &mut screen);
            let l = (screen.x as u16 as isize) | ((screen.y as u16 as isize) << 16);
            SendMessageW(h, WM_MOUSEWHEEL, (120 << 16) | MK_CONTROL, l);
            with(h, |g| {
                assert_eq!(g.v.percent, 110);
                assert_eq!(before, (cell(g.v), g.v.at, g.sheet.rev));
            });
            zoom(h, -1);
            assert_eq!(with(h, |g| g.v.percent), 100);
            DestroyWindow(h);
        }
        DestroyWindow(parent);
    }
}
