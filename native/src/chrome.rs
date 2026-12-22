//! Custom paper-and-ink chrome. The underlying buttons retain native focus, names and actions.
use super::*;
use windows_sys::Win32::UI::Controls::{
    BST_HOT, DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
};
pub const PAPER: u32 = 0xf1f8fb;
const INK: u32 = 0x2e2617;
const MUTED: u32 = 0x635b4b;
const HOVER: u32 = 0xd2e1e7;
pub fn accent(tab: &Tab) -> u32 {
    match tab.kind {
        Content::Grid(_) => 0x537a1b,
        Content::Pdf(..) => 0x243bbf,
        Content::Deck(_) => 0x0a62b8,
        Content::Pages(_) if tab.path.as_deref().is_some_and(|p| ext(p) == "pptx") => 0x0a62b8,
        Content::Pages(_) if tab.path.as_deref().is_some_and(|p| ext(p) == "xlsx") => 0x537a1b,
        _ => 0xa85f2d,
    }
}
pub unsafe fn draw(l: isize) -> isize {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let b = item.hwndItem;
    let dc = item.hDC;
    let saved = SaveDC(dc);
    let u = |v: i32| v * GetDpiForWindow(b) as i32 / 96;
    let flags = GetWindowLongPtrW(b, GWLP_USERDATA) as u32;
    let selected = flags & 0x1000000 != 0;
    let accent = flags & 0xffffff;
    let primary = item.CtlID == 4;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let hot =
        SendMessageW(b, 0xf2, 0, 0) as u32 & BST_HOT != 0 || item.itemState & ODS_SELECTED != 0;
    let mut bounds = item.rcItem;
    let brush = GetStockObject(DC_BRUSH);
    SelectObject(dc, brush);
    SelectObject(dc, GetStockObject(NULL_PEN));
    SetDCBrushColor(dc, PAPER);
    FillRect(dc, &bounds, brush);
    let bg = if disabled {
        PAPER
    } else if primary {
        if hot {
            INK
        } else {
            accent
        }
    } else if selected {
        0xffffff
    } else if hot {
        HOVER
    } else {
        PAPER
    };
    SetDCBrushColor(dc, bg);
    RoundRect(dc, 0, 0, bounds.right, bounds.bottom, u(12), u(12));
    if selected {
        SetDCBrushColor(dc, accent);
        let line = RECT {
            left: u(5),
            right: bounds.right - u(5),
            top: bounds.bottom - u(3),
            bottom: bounds.bottom,
        };
        FillRect(dc, &line, brush);
    }
    let font = SendMessageW(b, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(dc, font as _);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(
        dc,
        if disabled {
            0x818d92
        } else if primary {
            0xffffff
        } else if selected {
            accent
        } else if hot {
            INK
        } else {
            MUTED
        },
    );
    let text = wide(get(b).replace("&&", "&"));
    InflateRect(&mut bounds, -u(4), 0);
    DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut bounds,
        DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    if item.itemState & ODS_FOCUS != 0 {
        InflateRect(&mut bounds, 0, -u(3));
        DrawFocusRect(dc, &bounds);
    }
    RestoreDC(dc, saved);
    1
}
pub unsafe fn tint(b: HWND, accent: u32, active: bool) {
    let state = (accent | if active { 0x1000000 } else { 0 }) as isize;
    if SetWindowLongPtrW(b, GWLP_USERDATA, state) != state {
        InvalidateRect(b, nil(), 1);
    }
}
pub fn tools(tab: &Tab) -> &'static [(usize, &'static str, &'static str)] {
    match tab.kind {
        Content::Text => &[(15, "Export DOCX", "تصدير DOCX"), (16, "Print", "طباعة")],
        Content::Grid(_) => &[(20, "Formulas", "الصيغ"), (15, "Export XLSX", "تصدير XLSX")],
        Content::Pages(_) => &[
            (17, "Edit text copy", "تحرير نسخة نصية"),
            (16, "Print page", "طباعة الصفحة"),
        ],
        Content::Deck(_) => &[
            (40, "+ Slide", "شريحة +"),
            (45, "Present", "عرض"),
            (15, "Export PPTX", "تصدير PPTX"),
        ],
        Content::Rich => &[
            (30, "Bold", "عريض"),
            (31, "Italic", "مائل"),
            (32, "Underline", "تسطير"),
            (33, "A+", "أ+"),
            (34, "A−", "أ−"),
            (15, "Export DOCX", "تصدير DOCX"),
        ],
        Content::Pdf(..) => &[
            (50, "Rotate", "تدوير"),
            (55, "Extract", "استخراج"),
            (52, "Remove", "إزالة"),
        ],
    }
}
