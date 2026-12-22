//! Windows RichEdit pagination. Page geometry is expressed in twips relative
//! to the printable origin, including the printer's unprintable margins.
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::Xps::*,
        UI::{
            Controls::Dialogs::*,
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE},
            WindowsAndMessaging::{SendMessageW, WM_USER},
        },
    },
};
const EM_FORMATRANGE: u32 = WM_USER + 57;
const EM_GETTEXTLENGTHEX: u32 = WM_USER + 95;
#[repr(C)]
struct FormatRange {
    dc: HDC,
    target: HDC,
    area: RECT,
    page: RECT,
    start: i32,
    end: i32,
}
struct Resources(PRINTDLGW);
impl Drop for Resources {
    fn drop(&mut self) {
        unsafe {
            if !self.0.hDC.is_null() {
                DeleteDC(self.0.hDC);
            }
            for mem in [self.0.hDevMode, self.0.hDevNames] {
                if !mem.is_null() {
                    GlobalFree(mem);
                }
            }
        }
    }
}
struct Layout(HWND);
impl Drop for Layout {
    fn drop(&mut self) {
        // RichEdit caches printer metrics until an explicit null format request.
        unsafe {
            SendMessageW(self.0, EM_FORMATRANGE, 0, 0);
        }
    }
}
struct Job(HDC);
impl Drop for Job {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                AbortDoc(self.0);
            }
        }
    }
}
fn axis(dpi: i32, offset: i32, total: i32, printable: i32) -> Result<(i32, i32, i32, i32), ()> {
    if dpi <= 0 || offset < 0 || total <= offset || printable <= 0 {
        return Err(());
    }
    let twips = |px: i32| i32::try_from(i64::from(px) * 1440 / i64::from(dpi)).map_err(|_| ());
    let first = -twips(offset)?;
    let last = twips(total - offset)?;
    let start = (first + 720).max(0);
    let end = (last - 720).min(twips(printable)?);
    if end <= start {
        return Err(());
    }
    Ok((first, last, start, end))
}
unsafe fn paper(dc: HDC) -> Result<(RECT, RECT), ()> {
    let caps = |n| unsafe { GetDeviceCaps(dc, n as i32) };
    let (x0, x1, left, right) = axis(
        caps(LOGPIXELSX),
        caps(PHYSICALOFFSETX),
        caps(PHYSICALWIDTH),
        caps(HORZRES),
    )?;
    let (y0, y1, top, bottom) = axis(
        caps(LOGPIXELSY),
        caps(PHYSICALOFFSETY),
        caps(PHYSICALHEIGHT),
        caps(VERTRES),
    )?;
    Ok((
        RECT {
            left: x0,
            top: y0,
            right: x1,
            bottom: y1,
        },
        RECT {
            left,
            right,
            top,
            bottom,
        },
    ))
}
fn failed() -> Result<(), ()> {
    if unsafe { GetLastError() } == ERROR_CANCELLED {
        Ok(())
    } else {
        Err(())
    }
}
unsafe fn paginate(view: HWND, dc: HDC, page: RECT, area: RECT, output: bool) -> Result<usize, ()> {
    let _layout = Layout(view);
    // RichEdit counts paragraphs as a single CR. GetWindowTextLengthW may
    // count CRLF pairs, which would add spurious blank pages.
    let precise_utf16 = [2u32 | 8, 1200];
    let end = i32::try_from(unsafe {
        SendMessageW(view, EM_GETTEXTLENGTHEX, precise_utf16.as_ptr() as usize, 0)
    })
    .map_err(|_| ())?;
    if end < 0 {
        return Err(());
    }
    let mut range = FormatRange {
        dc,
        target: dc,
        area,
        page,
        start: 0,
        end,
    };
    let mut pages = 0;
    while range.start < end {
        if output {
            if unsafe { GetAsyncKeyState(VK_ESCAPE as i32) } < 0 {
                return Ok(0);
            }
            if unsafe { StartPage(dc) } <= 0 {
                return failed().map(|_| 0);
            }
        }
        range.area = area;
        range.page = page;
        let next = i32::try_from(unsafe {
            SendMessageW(
                view,
                EM_FORMATRANGE,
                output as usize,
                &mut range as *mut _ as isize,
            )
        })
        .map_err(|_| ())?;
        if next <= range.start {
            return Err(());
        }
        if output && unsafe { EndPage(dc) } <= 0 {
            return failed().map(|_| 0);
        }
        range.start = next;
        pages += 1;
    }
    Ok(pages)
}
/// Print the content of the active RichEdit control. Cancellation is success.
/// # Safety
/// Both handles must identify live windows owned by the calling UI thread.
/// The view must be a RichEdit control supporting EM_FORMATRANGE.
#[allow(clippy::result_unit_err)] // The parent owns the localized print failure dialog.
pub unsafe fn text(owner: HWND, view: HWND) -> Result<(), ()> {
    let mut printer = Resources(PRINTDLGW {
        lStructSize: size_of::<PRINTDLGW>() as u32,
        hwndOwner: owner,
        Flags: PD_RETURNDC
            | PD_NOSELECTION
            | PD_NOPAGENUMS
            | PD_USEDEVMODECOPIESANDCOLLATE
            | PD_HIDEPRINTTOFILE,
        nCopies: 1,
        ..Default::default()
    });
    if unsafe { PrintDlgW(&mut printer.0) } == 0 {
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(())
        } else {
            Err(())
        };
    }
    let dc = printer.0.hDC;
    if dc.is_null() {
        return Err(());
    }
    let (page, area) = unsafe { paper(dc) }?;
    let info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: w!("Warraq"),
        ..Default::default()
    };
    if unsafe { StartDocW(dc, &info) } <= 0 {
        return failed();
    }
    let mut job = Job(dc);
    if unsafe { paginate(view, dc, page, area, true) }? == 0 {
        return Ok(());
    }
    if unsafe { EndDoc(dc) } <= 0 {
        return failed();
    }
    job.0 = std::ptr::null_mut();
    Ok(())
}

#[test]
fn margins() {
    assert_eq!(axis(300, 75, 2550, 2400), Ok((-360, 11880, 360, 11160)));
    assert_eq!(axis(300, 300, 2550, 1950), Ok((-1440, 10800, 0, 9360)));
    assert!(axis(0, 0, 0, 0).is_err());
}
#[test]
fn memory_only_pagination() {
    let _guard = crate::WINDOWS_UI_TEST.lock().unwrap();
    use std::ptr::null_mut;
    use windows_sys::Win32::{System::LibraryLoader::*, UI::WindowsAndMessaging::*};
    unsafe {
        let module = LoadLibraryW(w!("msftedit.dll"));
        assert!(!module.is_null());
        let view = CreateWindowExW(
            0,
            w!("RICHEDIT50W"),
            w!(""),
            WS_POPUP | ES_MULTILINE as u32,
            0,
            0,
            640,
            480,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        assert!(!view.is_null());
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let page = RECT {
            left: 0,
            top: 0,
            right: 12240,
            bottom: 15840,
        };
        let area = RECT {
            left: 720,
            top: 720,
            right: 11520,
            bottom: 15120,
        };
        assert_eq!(paginate(view, dc, page, area, false), Ok(0));
        SetWindowTextW(view, w!("وَرَّاق · Short text"));
        assert_eq!(paginate(view, dc, page, area, false), Ok(1));
        let long: Vec<u16> = "Arabic and English • وَرَّاق\r\n"
            .repeat(420)
            .encode_utf16()
            .chain([0])
            .collect();
        SetWindowTextW(view, long.as_ptr());
        let n = paginate(view, dc, page, area, false).unwrap();
        assert!(n > 2 && n < 100, "{n} pages");
        assert_eq!(paginate(view, dc, page, area, false), Ok(n));
        DeleteDC(dc);
        DestroyWindow(view);
        FreeLibrary(module);
    }
}
