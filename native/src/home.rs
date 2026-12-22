//! Warraq start surface. Real button controls retain keyboard and UI Automation support.
use std::ptr::null_mut as nil;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{BST_HOT, DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
};
const IDS: [i32; 12] = [3, 103, 2, 13, 14, 1, 12, 70, 71, 72, 73, 74];
const TOOLS: [(&str, &str, &str, &str, u32); 4] = [
    ("Qalam", "قلم", "Open PDF", "فتح PDF", 0xbf3b24),
    (
        "Daftar",
        "دفتر",
        "New spreadsheet",
        "جديد · جدول بيانات",
        0x1b7a53,
    ),
    ("Midad", "مداد", "New document", "جديد · مستند", 0x2d5fa8),
    (
        "Minbar",
        "منبر",
        "New presentation",
        "جديد · عرض تقديمي",
        0xb8620a,
    ),
];
const PAPER: u32 = 0xfbf8f1;
const INK: u32 = 0x17262e;
const LINE: u32 = 0xdedad0;
const SUB: u32 = 0x4b5b63;
fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn label(id: i32, ar: bool) -> String {
    match id {
        70..=74 => String::new(),
        3 => if ar { "فتح ملف" } else { "Open file" }.into(),
        1 => if ar { "نص جديد" } else { "New text" }.into(),
        12 => if ar { "English" } else { "العربية" }.into(),
        _ => {
            let t = TOOLS[IDS.iter().position(|&v| v == id).unwrap_or(1) - 1];
            if ar {
                format!("{} · {}", t.1, t.3)
            } else {
                format!("{} · {}", t.0, t.2)
            }
        }
    }
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
struct Layout {
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    width: i32,
    top: i32,
    bottom: i32,
    cols: i32,
    scale: f32,
    ar: bool,
    recent: bool,
}
impl Layout {
    fn new(w: i32, h: i32, dpi: u32, ar: bool) -> Self {
        let scale = (dpi as f32 / 96.)
            .min(w as f32 / 300.)
            .min(h as f32 / 212.)
            .max(0.25);
        let u = |v: i32| (v as f32 * scale).round() as i32;
        let width = (w - w / 10).min(u(1100));
        let x = (w - width) / 2;
        let y = (h / 20).clamp(u(10), u(64));
        let cols = if w > u(820) { 4 } else { 2 };
        let compact = h < u(350);
        let top = y + if compact { u(52) } else { u(84) };
        let bottom = top
            + if compact {
                u(94)
            } else if cols == 4 {
                u(100)
            } else {
                u(166)
            };
        Self {
            w,
            h,
            x,
            y,
            width,
            top,
            bottom,
            cols,
            scale,
            ar,
            recent: false,
        }
    }
    fn u(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    fn area(&self, offset: i32, y: i32, w: i32, h: i32) -> RECT {
        rect(
            if self.ar {
                self.w - self.x - offset - w
            } else {
                self.x + offset
            },
            y,
            w,
            h,
        )
    }
    fn fits(&self, i: i32) -> bool {
        i < 7
            || (self.h >= self.bottom + self.u(184)
                && self.item(i).bottom <= self.h - self.y - self.u(35))
    }
    fn item(&self, i: i32) -> RECT {
        let small = self.w < self.u(540);
        let btn = if small { self.u(88) } else { self.u(124) };
        let h = self.u(40);
        match i {
            7..=11 => self.area(
                0,
                self.bottom + self.u(108 + (i - 7) * 42),
                self.width,
                self.u(40),
            ),
            0 => self.area(self.width - btn, self.y, btn, h),
            5 => self.area(0, self.bottom + self.u(9), btn, h),
            6 => self.area(self.width - btn, self.bottom + self.u(9), btn, h),
            _ => {
                let w = self.width / self.cols;
                let h = (self.bottom - self.top) / (4 / self.cols);
                let gap = if h < self.u(60) {
                    self.u(2)
                } else {
                    self.u(10)
                };
                self.area(
                    (i - 1) % self.cols * w,
                    self.top + (i - 1) / self.cols * h + gap,
                    w - self.u(3),
                    h - 2 * gap,
                )
            }
        }
    }
}
unsafe fn layout(h: HWND) -> Layout {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let mut l = Layout::new(
        r.right,
        r.bottom,
        GetDpiForWindow(h),
        GetWindowLongPtrW(h, GWLP_USERDATA) != 0,
    );
    l.recent = GetWindowTextLengthW(GetDlgItem(h, 70)) > 0;
    l
}
unsafe fn arrange(h: HWND) {
    let l = layout(h);
    for (i, id) in IDS.iter().enumerate() {
        let r = l.item(i as i32);
        if i >= 7 {
            let button = GetDlgItem(h, *id);
            ShowWindow(
                button,
                if l.fits(i as i32) && GetWindowTextLengthW(button) > 0 {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
        }
        MoveWindow(
            GetDlgItem(h, *id),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            1,
        );
    }
    InvalidateRect(h, nil(), 0);
}
unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    let brush = CreateSolidBrush(color(c));
    FillRect(dc, &r, brush);
    DeleteObject(brush);
}
unsafe fn panel(dc: HDC, r: RECT, background: u32, edge: u32, radius: i32) {
    let pen = CreatePen(PS_SOLID, 1, color(edge));
    let brush = CreateSolidBrush(color(background));
    let old = SelectObject(dc, pen);
    let prior = SelectObject(dc, brush);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, prior);
    SelectObject(dc, old);
    DeleteObject(brush);
    DeleteObject(pen);
}
unsafe fn line(dc: HDC, c: u32, width: i32, points: &[(i32, i32)]) {
    let pen = CreatePen(PS_SOLID, width.max(1), color(c));
    let old = SelectObject(dc, pen);
    let p: Vec<_> = points.iter().map(|&(x, y)| POINT { x, y }).collect();
    Polyline(dc, p.as_ptr(), p.len() as i32);
    SelectObject(dc, old);
    DeleteObject(pen);
}
unsafe fn text(dc: HDC, mut r: RECT, s: &str, size: i32, weight: i32, c: u32, flags: u32) {
    let face = match s {
        "وَرَّاق" => w!("Amiri"),
        "Warraq" => w!("Tinos"),
        _ if weight == 600 => w!("IBM Plex Sans Arabic SemiBold"),
        _ => w!("IBM Plex Sans Arabic"),
    };
    let f = CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        face,
    );
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color(c));
    let mut s = wide(s);
    DrawTextW(
        dc,
        s.as_mut_ptr(),
        -1,
        &mut r,
        DT_NOPREFIX | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | flags,
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
unsafe fn paint_home(dc: HDC, l: &Layout) {
    let u = |v| l.u(v);
    fill(dc, rect(0, 0, l.w, l.h), PAPER);
    let align = if l.ar { DT_RTLREADING | DT_RIGHT } else { 0 };
    let r = l.area(0, l.y, u(28), u(40));
    line(
        dc,
        INK,
        u(4),
        &[
            (r.left + u(3), r.top + u(27)),
            (r.left + u(14), r.top + u(12)),
            (r.left + u(25), r.top + u(27)),
        ],
    );
    text(
        dc,
        l.area(u(40), l.y - u(10), l.width - u(140), u(60)),
        if l.ar { "وَرَّاق" } else { "Warraq" },
        u(if l.w < u(540) { 30 } else { 40 }),
        400,
        INK,
        align,
    );
    for y in [l.top, l.bottom] {
        fill(dc, l.area(0, y, l.width, 1), LINE)
    }
    if l.recent && l.h >= l.bottom + u(184) {
        text(
            dc,
            l.area(0, l.bottom + u(65), l.width, u(34)),
            if l.ar {
                "الملفات الأخيرة"
            } else {
                "Recent files"
            },
            u(18),
            600,
            INK,
            align,
        );
    } else if l.h >= l.bottom + u(139) {
        let y = l.bottom + u(80);
        text(
            dc,
            l.area(0, y, l.width, u(28)),
            if l.ar {
                "اسحب الملفات إلى النافذة لفتحها"
            } else {
                "Drop files here to open them"
            },
            u(17),
            600,
            INK,
            align,
        );
        text(
            dc,
            l.area(0, y + u(30), l.width, u(26)),
            "PDF   ·   DOCX   ·   XLSX   ·   PPTX   ·   RTF   ·   CSV   ·   TXT",
            u(13),
            400,
            SUB,
            if l.ar { DT_RIGHT } else { 0 },
        );
    }
    if l.h >= l.bottom + u(210) {
        let y = l.h - l.y - u(25);
        text(
            dc,
            l.area(0, y, l.width, u(25)),
            if l.ar {
                "فتح ملف  Ctrl+O      ·      نص جديد  Ctrl+N      ·      جدول بيانات  Ctrl+Shift+N"
            } else {
                "Ctrl+O   Open file       ·       Ctrl+N   New text       ·       Ctrl+Shift+N   New spreadsheet"
            },
            u(13),
            400,
            SUB,
            align,
        );
    }
}
unsafe fn icon(dc: HDC, id: i32, x: i32, y: i32, size: i32, c: u32) {
    let u = |v| v * size / 32;
    let white = 0xffffff;
    panel(dc, rect(x, y, size, size), c, c, u(13));
    let stroke = |points: &[(i32, i32)], weight: i32, color| {
        line(
            dc,
            color,
            u(weight),
            &points
                .iter()
                .map(|&(a, b)| (x + u(a), y + u(b)))
                .collect::<Vec<_>>(),
        )
    };
    match id {
        103 => {
            stroke(&[(10, 22), (23, 9)], 7, white);
            stroke(&[(8, 20), (6, 26), (12, 24)], 1, white);
            stroke(&[(17, 9), (23, 15)], 2, c);
        }
        2 => {
            stroke(&[(6, 6), (26, 6), (26, 26), (6, 26), (6, 6)], 2, white);
            fill(dc, rect(x + u(6), y + u(6), u(20), u(6)), white);
            stroke(&[(13, 12), (13, 26)], 2, white);
            stroke(&[(6, 19), (26, 19)], 2, white);
        }
        13 => {
            stroke(
                &[(8, 6), (19, 6), (25, 12), (25, 26), (8, 26), (8, 6)],
                2,
                white,
            );
            stroke(&[(19, 6), (19, 12), (25, 12)], 2, white);
            for b in [16, 21] {
                stroke(&[(12, b), (21, b)], 2, white)
            }
        }
        _ => {
            stroke(&[(6, 7), (26, 7), (26, 21), (6, 21), (6, 7)], 2, white);
            stroke(&[(16, 21), (16, 26)], 2, white);
            stroke(&[(11, 26), (21, 26)], 2, white);
            stroke(&[(10, 12), (17, 12)], 2, white);
            stroke(&[(10, 16), (22, 16)], 2, white);
        }
    }
}
unsafe fn draw(h: HWND, item: &DRAWITEMSTRUCT) {
    let l = layout(h);
    let dc = item.hDC;
    let r = item.rcItem;
    let id = item.CtlID as i32;
    let u = |v| l.u(v);
    let hot = item.itemState & ODS_SELECTED != 0
        || SendMessageW(item.hwndItem, BM_GETSTATE, 0, 0) as u32 & BST_HOT != 0;
    let focus = item.itemState & ODS_FOCUS != 0 || GetFocus() == item.hwndItem;
    let bg = if id == 3 {
        INK
    } else if hot {
        0xf1ece0
    } else {
        PAPER
    };
    fill(dc, r, PAPER);
    let edge = if focus {
        INK
    } else if matches!(id, 1 | 12) {
        LINE
    } else {
        bg
    };
    panel(dc, r, bg, edge, u(12));
    if id == 3 && focus {
        panel(
            dc,
            rect(u(3), u(3), r.right - u(6), r.bottom - u(6)),
            bg,
            PAPER,
            u(8),
        )
    }
    if (70..=74).contains(&id) {
        let path = super::get(item.hwndItem);
        let p = std::path::Path::new(&path);
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        let tag = super::ext(p).to_ascii_uppercase();
        let c = match tag.as_str() {
            "PDF" => TOOLS[0].4,
            "CSV" | "TSV" | "XLSX" => TOOLS[1].4,
            "PPTX" | "MINBAR" => TOOLS[3].4,
            _ => TOOLS[2].4,
        };
        let x = if l.ar { r.right - u(77) } else { u(6) };
        text(
            dc,
            rect(x, 0, u(70), r.bottom),
            &tag,
            u(12),
            700,
            c,
            DT_CENTER,
        );
        let offset = if l.ar { u(8) } else { u(84) };
        let space = r.right - u(95);
        let width = if space > u(560) { space / 2 } else { space };
        let flags = if l.ar { DT_RIGHT } else { 0 };
        text(
            dc,
            rect(
                if l.ar { offset + space - width } else { offset },
                0,
                width,
                r.bottom,
            ),
            &name,
            u(15),
            600,
            INK,
            flags,
        );
        if width < space {
            text(
                dc,
                rect(
                    if l.ar { offset } else { offset + width + u(14) },
                    0,
                    space - width - u(14),
                    r.bottom,
                ),
                &p.parent()
                    .unwrap_or(std::path::Path::new(""))
                    .to_string_lossy(),
                u(13),
                400,
                SUB,
                flags,
            );
        }
        return;
    }
    if matches!(id, 1 | 3 | 12) {
        text(
            dc,
            r,
            &label(id, l.ar),
            u(15),
            600,
            if id == 3 { PAPER } else { INK },
            DT_CENTER,
        );
        return;
    }
    let Some(index) = IDS[1..5].iter().position(|&v| v == id) else {
        return;
    };
    let (en, ar, sub, sub_ar, c) = TOOLS[index];
    let small = l.w < u(540) || r.bottom < u(55);
    let size = if l.cols == 2 { u(30) } else { u(40) };
    let pad = if small { u(6) } else { u(12) };
    icon(
        dc,
        id,
        if l.ar { r.right - pad - size } else { pad },
        (r.bottom - size) / 2,
        size,
        c,
    );
    let start = size + pad * 2;
    let flags = if l.ar { DT_RIGHT | DT_RTLREADING } else { 0 };
    let area = |y, h| rect(if l.ar { pad } else { start }, y, r.right - start - pad, h);
    let mid = r.bottom / 2;
    text(
        dc,
        area(mid - u(if small { 16 } else { 26 }), u(32)),
        if l.ar { ar } else { en },
        u(if small { 16 } else { 19 }),
        700,
        c,
        flags,
    );
    if !small {
        text(
            dc,
            area(mid + u(2), u(24)),
            if l.ar { sub_ar } else { sub },
            u(13),
            400,
            SUB,
            flags,
        )
    }
}
unsafe extern "system" fn key(h: HWND, m: u32, w: usize, l: isize, _: usize, i: usize) -> isize {
    if m == WM_KEYDOWN {
        let parent = GetParent(h);
        let g = layout(parent);
        let dir = if g.ar { -1 } else { 1 };
        let step = match w as u16 {
            VK_TAB => {
                if GetKeyState(VK_SHIFT as i32) < 0 {
                    -1
                } else {
                    1
                }
            }
            VK_LEFT => -dir,
            VK_RIGHT => dir,
            VK_UP | VK_DOWN => {
                let n = if (1..=4).contains(&i) { g.cols } else { 1 };
                if w == VK_UP as usize {
                    -n
                } else {
                    n
                }
            }
            VK_RETURN => {
                SendMessageW(h, BM_CLICK, 0, 0);
                return 0;
            }
            _ => return DefSubclassProc(h, m, w, l),
        };
        let mut next = i as i32;
        for _ in 0..IDS.len() {
            next = (next + step).rem_euclid(IDS.len() as i32);
            let b = GetDlgItem(parent, IDS[next as usize]);
            if GetWindowLongW(b, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                SetFocus(b);
                break;
            }
        }
        return 0;
    }
    DefSubclassProc(h, m, w, l)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_ERASEBKGND => return 1,
        WM_SIZE | WM_DPICHANGED_AFTERPARENT => arrange(h),
        WM_SETFOCUS => {
            SetFocus(GetDlgItem(h, 3));
        }
        WM_COMMAND if w >> 16 == 0 => {
            let id = w as i32;
            if IDS.contains(&id) {
                PostMessageW(GetParent(h), WM_COMMAND, if id == 103 { 3 } else { w }, 0);
            }
        }
        WM_DRAWITEM if l != 0 => {
            draw(h, &*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_PRINTCLIENT => paint_home(w as HDC, &layout(h)),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            paint_home(dc, &layout(h));
            EndPaint(h, &ps);
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
pub unsafe fn recent(h: HWND, paths: &[std::path::PathBuf]) {
    for (i, id) in IDS[7..].iter().enumerate() {
        super::set(
            GetDlgItem(h, *id),
            paths.get(i).and_then(|p| p.to_str()).unwrap_or(""),
        )
    }
    arrange(h);
}
pub unsafe fn language(h: HWND, ar: bool) {
    if h.is_null() {
        return;
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, ar as isize);
    for id in IDS[..7].iter().copied() {
        let child = GetDlgItem(h, id);
        SetWindowTextW(child, wide(&label(id, ar)).as_ptr());
        InvalidateRect(child, nil(), 0);
    }
    arrange(h);
}
/// Process-private font registrations live until Windows tears down the app.
/// Windows copies the font bytes, and no user fonts or files are changed.
pub unsafe fn fonts() {
    static REGISTER: std::sync::Once = std::sync::Once::new();
    REGISTER.call_once(|| {
        let faces: &[&[u8]] = &[
            include_bytes!("../../fonts/plexar-400.ttf"),
            include_bytes!("../../fonts/plexar-600.ttf"),
            include_bytes!("../../fonts/plexar-700.ttf"),
            include_bytes!("../../fonts/tinos-400.ttf"),
            include_bytes!("../../fonts/amiri-400.ttf"),
        ];
        for face in faces {
            let mut count = 0u32;
            let handle = AddFontMemResourceEx(
                face.as_ptr().cast(),
                face.len() as u32,
                nil(),
                &raw mut count,
            );
            debug_assert!(!handle.is_null() && count > 0);
        }
    });
}
pub unsafe fn create(parent: HWND, ar: bool) -> HWND {
    let instance = GetModuleHandleW(nil());
    let class = w!("Warraq.Home");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(nil(), IDC_ARROW),
        lpszClassName: class,
        ..Default::default()
    });
    let h = CreateWindowExW(
        0,
        class,
        w!("Warraq"),
        WS_CHILD | WS_CLIPCHILDREN,
        0,
        0,
        0,
        0,
        parent,
        nil(),
        instance,
        nil(),
    );
    if h.is_null() {
        return h;
    }
    for (i, id) in IDS.iter().enumerate() {
        let b = CreateWindowExW(
            0,
            w!("BUTTON"),
            nil(),
            WS_VISIBLE | WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
            0,
            0,
            0,
            0,
            h,
            *id as HMENU,
            instance,
            nil(),
        );
        if b.is_null() {
            DestroyWindow(h);
            return nil();
        }
        SetWindowSubclass(b, Some(key), 1, i);
    }
    language(h, ar);
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buttons_fit_and_mirror() {
        for dpi in [96, 120, 144, 192] {
            for (w, h) in [
                (320, 240),
                (360, 640),
                (580, 240),
                (768, 460),
                (1280, 800),
                (1920, 1080),
            ] {
                let l = Layout::new(w, h, dpi, false);
                let r = Layout::new(w, h, dpi, true);
                for i in 0..IDS.len() as i32 {
                    assert_eq!(l.fits(i), r.fits(i));
                    if !l.fits(i) {
                        assert!(i >= 7);
                        continue;
                    }
                    let a = l.item(i);
                    let b = r.item(i);
                    assert_eq!(a.left, w - b.right);
                    assert_eq!(a.right, w - b.left);
                    assert!(a.left >= 0 && a.right <= w && a.top >= 0 && a.bottom <= h);
                    for j in 0..i {
                        let c = l.item(j);
                        assert!(
                            a.left >= c.right
                                || a.right <= c.left
                                || a.top >= c.bottom
                                || a.bottom <= c.top
                        );
                    }
                }
            }
        }
    }
}
