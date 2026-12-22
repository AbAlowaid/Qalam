//! Modal Minbar slideshow. Only the current slide is shaped and painted.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::Cell, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

struct Show<'a> {
    slides: &'a [String],
    index: Cell<usize>,
    ar: bool,
    done: Cell<bool>,
}
impl Show<'_> {
    fn key(&self, key: u16) {
        let i = self.index.get();
        let last = self.slides.len() - 1;
        let next = match key {
            VK_HOME => 0,
            VK_END => last,
            VK_ESCAPE => {
                self.done.set(true);
                i
            }
            VK_LEFT | VK_RIGHT if (key == VK_LEFT) != self.ar => i.saturating_sub(1),
            VK_PRIOR | VK_UP | VK_BACK => i.saturating_sub(1),
            VK_LEFT | VK_RIGHT | VK_NEXT | VK_DOWN | VK_RETURN | VK_SPACE => {
                if i == last {
                    self.done.set(true)
                }
                (i + 1).min(last)
            }
            _ => i,
        };
        self.index.set(next);
    }
}
unsafe fn monitor(h: HWND) -> Option<RECT> {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) != 0)
        .then_some(m.rcMonitor)
}
unsafe fn fill(dc: HDC, rc: RECT, color: COLORREF) {
    SetDCBrushColor(dc, color);
    FillRect(dc, &rc, GetStockObject(DC_BRUSH));
}
unsafe fn label(dc: HDC, s: &[u16], mut r: RECT, size: i32, flags: u32, bold: bool) -> i32 {
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        if bold { 600 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w!("Segoe UI"),
    );
    let old = SelectObject(dc, font);
    let n = DrawTextW(dc, s.as_ptr(), s.len() as i32, &mut r, flags | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(font);
    n
}
fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
unsafe fn footer(h: HWND, height: i32) -> i32 {
    (56 * GetDpiForWindow(h).max(96) as i32 / 96)
        .min(height / 5)
        .max(1)
}
unsafe fn render(h: HWND, dc: HDC, s: &Show, r: RECT) {
    let (w, hgt) = (r.right, r.bottom);
    let bar = footer(h, hgt);
    let i = s.index.get();
    let n = s.slides.len();
    let amber = 0x0a62b8;
    fill(dc, r, 0xf1f8fb);
    SetBkMode(dc, TRANSPARENT as i32);
    let x = w / 11;
    let y = (hgt - bar) / 10;
    let mut body = rect(x, y, w - x, hgt - bar - y);
    let content = &s.slides[i];
    let text: Vec<_> = content.encode_utf16().take(65535).collect();
    let rtl = content.chars().find(|c| c.is_alphabetic()).map_or(
        s.ar,
        |c| matches!(c as u32,0x590..=0x8ff|0xfb1d..=0xfdff|0xfe70..=0xfeff),
    );
    let flags = DT_WORDBREAK
        | DT_EDITCONTROL
        | if rtl {
            DT_RTLREADING | DT_RIGHT
        } else {
            DT_LEFT
        };
    let mut low = (bar / 4).max(10);
    let mut high = ((hgt - bar) / 10).min(w / 13).max(low);
    let bold = text.len() < 100;
    while high > low {
        let mid = (low + high + 1) / 2;
        let mut bounds = body;
        let font = CreateFontW(
            -mid,
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut bounds,
            flags | DT_CALCRECT | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        DeleteObject(font);
        if bounds.bottom <= body.bottom && bounds.right - bounds.left <= body.right - body.left {
            low = mid
        } else {
            high = mid - 1
        }
    }
    let used = label(dc, &text, body, low, flags | DT_CALCRECT, bold);
    body.top += ((body.bottom - body.top - used) / 2).max(0);
    let marker = if rtl { body.right - w / 15 } else { body.left };
    fill(
        dc,
        rect(
            marker,
            body.top - y / 2,
            marker + w / 15,
            body.top - y / 2 + (bar / 10).max(2),
        ),
        amber,
    );
    SetTextColor(dc, 0x202328);
    label(dc, &text, body, low, flags | DT_END_ELLIPSIS, bold);
    let top = hgt - bar;
    fill(dc, rect(0, top, w, hgt), 0x232629);
    let length = (w as i64 * (i + 1) as i64 / n as i64) as i32;
    let left = if s.ar { w - length } else { 0 };
    fill(
        dc,
        rect(left, top, left + length, top + (bar / 14).max(2)),
        0x4aa2f0,
    );
    SetTextColor(dc, 0xffffff);
    let labels = if s.ar {
        [
            "التالي  ←".to_owned(),
            format!("خروج   ·   {} / {}", i + 1, n),
            "→  السابق".to_owned(),
        ]
    } else {
        [
            "←  Previous".to_owned(),
            format!("{} / {}   ·   Exit", i + 1, n),
            "Next  →".to_owned(),
        ]
    };
    for (j, label_text) in labels.iter().enumerate() {
        let k = j as i32;
        label(
            dc,
            &label_text.encode_utf16().collect::<Vec<_>>(),
            rect(w * k / 3, top, w * (k + 1) / 3, hgt),
            bar / 3,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | if s.ar { DT_RTLREADING } else { 0 },
            false,
        );
    }
}
unsafe fn paint(h: HWND, s: &Show) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    if r.right > 0 && r.bottom > 0 {
        let buffer = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, r.right, r.bottom);
        if buffer.is_null() || bitmap.is_null() {
            render(h, dc, s, r)
        } else {
            let old = SelectObject(buffer, bitmap);
            render(h, buffer, s, r);
            BitBlt(dc, 0, 0, r.right, r.bottom, buffer, 0, 0, SRCCOPY);
            SelectObject(buffer, old);
        }
        DeleteObject(bitmap);
        DeleteDC(buffer);
    }
    EndPaint(h, &ps);
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Show<'_>;
    if ptr.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    // present() owns this state and detaches it before returning.
    let s = &*ptr;
    let prior = s.index.get();
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => paint(h, s),
        WM_CLOSE | WM_DESTROY => s.done.set(true),
        WM_KEYDOWN => s.key(w as u16),
        WM_RBUTTONUP => s.key(VK_PRIOR),
        WM_LBUTTONUP => {
            let mut rc = RECT::default();
            GetClientRect(h, &mut rc);
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            let zone = x * 3 / rc.right.max(1);
            let key = if y >= rc.bottom - footer(h, rc.bottom) && zone == 1 {
                VK_ESCAPE
            } else if zone == if s.ar { 2 } else { 0 } {
                VK_PRIOR
            } else {
                VK_NEXT
            };
            s.key(key);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if let Some(r) = monitor(h) {
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            InvalidateRect(h, null_mut(), 0);
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    if s.done.get() {
        // A synchronous WM_CLOSE can arrive inside a blocked GetMessageW.
        PostMessageW(h, WM_NULL, 0, 0);
    } else if prior != s.index.get() {
        InvalidateRect(h, null_mut(), 0);
    }
    0
}
/// Run a full-screen presentation on the owner's monitor.
/// # Safety
/// The calling UI thread must own the live owner window.
pub unsafe fn present(owner: HWND, slides: &[String], initial: usize, ar: bool) -> usize {
    if slides.is_empty() {
        return 0;
    }
    let start = initial.min(slides.len() - 1);
    let Some(r) = monitor(owner) else {
        return start;
    };
    let state = Show {
        slides,
        index: Cell::new(start),
        ar,
        done: Cell::new(false),
    };
    let instance = GetModuleHandleW(null_mut());
    let class = w!("WarraqMinbarShow");
    RegisterClassW(&WNDCLASSW {
        hInstance: instance,
        lpszClassName: class,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpfnWndProc: Some(proc),
        style: CS_HREDRAW | CS_VREDRAW,
        ..Default::default()
    });
    let focus = GetFocus();
    let h = CreateWindowExW(
        0,
        class,
        if ar {
            w!("منبر · وَرَّاق")
        } else {
            w!("Minbar · Warraq")
        },
        WS_POPUP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        owner,
        null_mut(),
        instance,
        null_mut(),
    );
    if h.is_null() {
        return start;
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, &state as *const _ as isize);
    let enabled = IsWindowEnabled(owner) != 0;
    if enabled {
        EnableWindow(owner, 0);
    }
    ShowWindow(h, SW_SHOW);
    SetFocus(h);
    let mut msg = MSG::default();
    let mut deferred = vec![];
    let mut quit = None;
    while !state.done.get() && IsWindow(h) != 0 {
        let status = GetMessageW(&mut msg, null_mut(), 0, 0);
        if status <= 0 {
            if status == 0 {
                quit = Some(msg.wParam as i32)
            }
            break;
        }
        // The outer loop owns asynchronous document loads, layout, and file drops.
        if msg.hwnd == owner {
            if msg.message >= WM_APP || msg.message == WM_DROPFILES {
                deferred.push(msg);
                continue;
            }
            if msg.message == WM_TIMER {
                continue;
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if enabled {
        EnableWindow(owner, 1);
    }
    if IsWindow(h) != 0 {
        SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        DestroyWindow(h);
    }
    if IsWindow(owner) != 0 {
        SetActiveWindow(owner);
        SetFocus(if IsWindow(focus) != 0 { focus } else { owner });
        for m in deferred {
            PostMessageW(owner, m.message, m.wParam, m.lParam);
        }
    }
    if let Some(code) = quit {
        PostQuitMessage(code)
    }
    state.index.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directions_and_end() {
        let slides = ["One".to_owned(), "اثنان".to_owned(), "Three".to_owned()];
        for ar in [false, true] {
            let s = Show {
                slides: &slides,
                index: Cell::new(0),
                ar,
                done: Cell::new(false),
            };
            s.key(if ar { VK_LEFT } else { VK_RIGHT });
            assert_eq!(s.index.get(), 1);
            s.key(VK_PRIOR);
            assert_eq!(s.index.get(), 0);
            s.key(VK_END);
            assert_eq!(s.index.get(), 2);
            s.key(VK_HOME);
            assert_eq!(s.index.get(), 0);
            s.key(VK_SPACE);
            s.key(VK_RETURN);
            s.key(VK_NEXT);
            assert_eq!(s.index.get(), 2);
            assert!(s.done.get());
        }
    }
    #[test]
    fn modal_preserves_quit() {
        unsafe {
            let owner = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("owner"),
                WS_POPUP,
                0,
                0,
                640,
                480,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert!(!owner.is_null());
            let slides = ["One".to_owned(), "وَرَّاق".to_owned()];
            assert_ne!(PostMessageW(owner, WM_APP + 3, 123, 0), 0);
            PostQuitMessage(17);
            assert_eq!(present(owner, &slides, 1, true), 1);
            assert_ne!(IsWindowEnabled(owner), 0);
            let mut msg = MSG::default();
            // PostQuitMessage is synthesized only once higher-priority
            // messages have drained. Pump the actual thread queue, including
            // focus and paint traffic left behind by destroying the popup.
            let start = std::time::Instant::now();
            let (mut ready, mut quit) = (None, None);
            while (ready.is_none() || quit.is_none()) && start.elapsed().as_secs() < 2 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                } else if msg.message == WM_QUIT {
                    quit = Some(msg.wParam);
                } else if msg.hwnd == owner && msg.message == WM_APP + 3 {
                    ready = Some(msg.wParam);
                } else {
                    DispatchMessageW(&msg);
                }
            }
            DestroyWindow(owner);
            assert_eq!((ready, quit), (Some(123), Some(17)));
        }
    }
}
