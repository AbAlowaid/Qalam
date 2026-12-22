//! Qalam's page viewport. The worker owns rasterisation. This child keeps one
//! top-down BGRA buffer and paints directly from it without a second GDI copy.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::pdf::Bitmap;
use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

struct Canvas {
    bitmap: Bitmap,
    factor: f64,
    // Page coordinates at the viewport center, independent of window DPI.
    center: [f64; 2],
    drag: Option<POINT>,
}
thread_local! {
    static VIEWS: RefCell<HashMap<usize, Canvas>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy)]
struct Area {
    size: [f64; 2],
    margin: f64,
}

impl Area {
    unsafe fn of(h: HWND) -> Self {
        let mut rect = RECT::default();
        GetClientRect(h, &mut rect);
        Self {
            size: [rect.right as f64, rect.bottom as f64],
            margin: (GetDpiForWindow(h) as f64 / 6.).round(),
        }
    }
}

impl Canvas {
    fn dimensions(&self, area: Area) -> [f64; 2] {
        let [w, h] = [self.bitmap.width as f64, self.bitmap.height as f64];
        let [a, b] = area.size.map(|size| (size - 2. * area.margin).max(1.));
        let scale = (a / w).min(b / h) * self.factor;
        [w, h].map(|v| (v * scale).round().max(1.))
    }
    fn constrain(&mut self, area: Area) {
        for (i, length) in self.dimensions(area).into_iter().enumerate() {
            let edge = ((area.size[i] * 0.5 - area.margin).max(0.) / length).min(0.5);
            self.center[i] = self.center[i].clamp(edge, 1. - edge);
        }
    }
    fn pan(&mut self, area: Area, delta: [f64; 2]) {
        for (i, length) in self.dimensions(area).into_iter().enumerate() {
            self.center[i] -= delta[i] / length;
        }
        self.constrain(area);
    }
    fn scale(&mut self, area: Area, steps: f64, anchor: Option<POINT>) {
        let before = self.dimensions(area);
        if steps == 0. {
            self.factor = 1.;
            self.center = [0.5; 2];
        } else {
            self.factor = (self.factor * 1.25_f64.powf(steps)).clamp(0.5, 8.);
            if let Some(p) = anchor {
                let after = self.dimensions(area);
                for (i, v) in [p.x, p.y].into_iter().enumerate() {
                    let offset = v as f64 - area.size[i] * 0.5;
                    self.center[i] += offset * (1. / before[i] - 1. / after[i]);
                }
            }
        }
        self.constrain(area);
    }
    unsafe fn draw(&self, dc: HDC, area: Area) {
        let size = self.dimensions(area);
        let [x, y] = [0, 1].map(|i| (area.size[i] * 0.5 - self.center[i] * size[i]).round() as i32);
        let [width, height] = size.map(|n| n as i32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.bitmap.width,
                biHeight: -self.bitmap.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
        let lines = StretchDIBits(
            dc,
            x,
            y,
            width,
            height,
            0,
            0,
            self.bitmap.width,
            self.bitmap.height,
            self.bitmap.pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if lines > 0 {
            // Paint each pixel once, including during drag. Exclude the page
            // before filling its border, shallow shadow and remaining desk.
            ExcludeClipRect(dc, x, y, x + width, y + height);
            for (d, color) in [(1, 0xc2cbd2), (3, 0xd1dbe1)] {
                let rect = RECT {
                    left: x - 1,
                    top: y - 1,
                    right: x + width + d,
                    bottom: y + height + d,
                };
                SetDCBrushColor(dc, color);
                FillRect(dc, &rect, GetStockObject(DC_BRUSH));
                ExcludeClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
            }
        }
    }
}

unsafe fn update(h: HWND, change: impl FnOnce(&mut Canvas, Area)) {
    let area = Area::of(h);
    VIEWS.with(|views| {
        if let Some(c) = views.borrow_mut().get_mut(&(h as usize)) {
            change(c, area);
        }
    });
    InvalidateRect(h, null_mut(), 0);
}

fn point(l: LPARAM) -> POINT {
    POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let saved = SaveDC(dc);
            let area = Area::of(h);
            VIEWS.with(|views| {
                if let Some(c) = views.borrow().get(&(h as usize)) {
                    c.draw(dc, area);
                }
            });
            SetDCBrushColor(dc, 0xdfe6eb);
            FillRect(dc, &ps.rcPaint, GetStockObject(DC_BRUSH));
            RestoreDC(dc, saved);
            EndPaint(h, &ps);
        }
        WM_SIZE => update(h, Canvas::constrain),
        WM_MOUSEWHEEL => {
            let ticks = (wp >> 16) as i16 as f64 / 120.;
            let mut p = point(lp);
            ScreenToClient(h, &mut p);
            if wp & 8 != 0 && ticks != 0. {
                update(h, |c, a| c.scale(a, ticks, Some(p)));
            } else {
                let dy = ticks * GetDpiForWindow(h) as f64 * 0.75;
                update(h, |c, a| {
                    c.pan(a, if wp & 4 != 0 { [dy, 0.] } else { [0., dy] })
                });
            }
        }
        WM_LBUTTONDOWN => {
            SetFocus(h);
            SetCapture(h);
            update(h, |c, _| c.drag = Some(point(lp)));
        }
        WM_MOUSEMOVE if GetCapture() == h => {
            let p = point(lp);
            update(h, |c, a| {
                if let Some(prev) = c.drag.replace(p) {
                    c.pan(a, [(p.x - prev.x) as f64, (p.y - prev.y) as f64]);
                }
            });
        }
        WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED => {
            update(h, |c, _| c.drag = None);
            if msg != WM_CAPTURECHANGED && GetCapture() == h {
                ReleaseCapture();
            }
        }
        WM_KEYDOWN => {
            let distance = GetDpiForWindow(h) as f64 * 0.5;
            match wp as u16 {
                VK_LEFT => update(h, |c, a| c.pan(a, [distance, 0.])),
                VK_RIGHT => update(h, |c, a| c.pan(a, [-distance, 0.])),
                VK_UP => update(h, |c, a| c.pan(a, [0., distance])),
                VK_DOWN => update(h, |c, a| c.pan(a, [0., -distance])),
                VK_ESCAPE if GetCapture() == h => {
                    ReleaseCapture();
                }
                VK_ADD | VK_OEM_PLUS => zoom(h, 1),
                VK_SUBTRACT | VK_OEM_MINUS => zoom(h, -1),
                VK_0 | VK_NUMPAD0 => zoom(h, 0),
                _ => return DefWindowProcW(h, msg, wp, lp),
            }
        }
        WM_NCDESTROY => {
            VIEWS.with(|views| views.borrow_mut().remove(&(h as usize)));
            return DefWindowProcW(h, msg, wp, lp);
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}

/// # Safety
/// The parent must be a live window on this UI thread.
pub unsafe fn create(parent: HWND) -> HWND {
    let instance = GetModuleHandleW(null_mut());
    let name = w!("WarraqPdfCanvas");
    RegisterClassW(&WNDCLASSW {
        hInstance: instance,
        lpszClassName: name,
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(null_mut(), IDC_HAND),
        ..Default::default()
    });
    CreateWindowExW(
        WS_EX_NOINHERITLAYOUT,
        name,
        w!("PDF"),
        WS_CHILD | WS_TABSTOP,
        0,
        0,
        1,
        1,
        parent,
        null_mut(),
        instance,
        null_mut(),
    )
}

/// # Safety
/// The canvas must be live on the calling UI thread.
pub unsafe fn set(view: HWND, b: Bitmap) {
    if view.is_null()
        || !(1..=8192).contains(&b.width)
        || !(1..=16384).contains(&b.height)
        || b.pixels.len() != b.width as usize * b.height as usize * 4
    {
        return;
    }
    let area = Area::of(view);
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        let factor = views.get(&(view as usize)).map_or(1., |c| c.factor);
        let mut canvas = Canvas {
            bitmap: b,
            factor,
            center: [0.5, 0.],
            drag: None,
        };
        canvas.constrain(area);
        views.insert(view as usize, canvas);
    });
    InvalidateRect(view, null_mut(), 0);
}

/// # Safety
/// The canvas must be live on the calling UI thread.
pub unsafe fn zoom(view: HWND, direction: i32) {
    if !view.is_null() {
        update(view, |c, a| c.scale(a, direction.signum() as f64, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Bitmap {
        Bitmap {
            width: 2,
            height: 2,
            pixels: [0, 0, 255, 255].repeat(4),
        }
    }

    #[test]
    fn fit_and_anchor() {
        let area = Area {
            size: [600., 600.],
            margin: 16.,
        };
        let mut c = Canvas {
            bitmap: page(),
            factor: 1.,
            center: [0.5; 2],
            drag: None,
        };
        let p = POINT { x: 260, y: 390 };
        let under = |c: &Canvas| {
            let [w, h] = c.dimensions(area);
            [c.center[0] - 40. / w, c.center[1] + 90. / h]
        };
        let original = under(&c);
        c.scale(area, 2., Some(p));
        for (a, b) in original.into_iter().zip(under(&c)) {
            assert!((a - b).abs() < 1e-8)
        }
        c.pan(area, [2000., 2000.]);
        assert!(c.center[0] > 0. && c.center[0] < 0.5);
        c.scale(area, 0., None);
        assert_eq!(c.center, [0.5; 2]);
        assert_eq!(c.dimensions(area), [568.; 2]);
    }

    #[test]
    fn child_paints_and_releases() {
        unsafe {
            let parent = CreateWindowExW(
                0,
                w!("STATIC"),
                null_mut(),
                WS_POPUP,
                0,
                0,
                500,
                500,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert!(!parent.is_null());
            let h = create(parent);
            assert!(!h.is_null());
            MoveWindow(h, 0, 0, 400, 400, 0);
            set(h, page());
            zoom(h, 1);
            SendMessageW(h, WM_LBUTTONDOWN, 1, 100 | 100 << 16);
            SendMessageW(h, WM_MOUSEMOVE, 1, 120 | 120 << 16);
            SendMessageW(h, WM_LBUTTONUP, 0, 120 | 120 << 16);
            assert_ne!(GetCapture(), h);
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 400, 400);
            let previous = SelectObject(dc, bitmap);
            let saved = SaveDC(dc);
            VIEWS.with(|views| {
                let views = views.borrow();
                let c = &views[&(h as usize)];
                assert!(c.center[0] < 0.5);
                c.draw(dc, Area::of(h));
            });
            RestoreDC(dc, saved);
            let color = GetPixel(dc, 200, 200);
            SelectObject(dc, previous);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            DestroyWindow(parent);
            assert_eq!(color, 0xff);
            VIEWS.with(|views| assert!(views.borrow().is_empty()));
        }
    }
}
