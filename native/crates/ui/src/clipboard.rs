//! Windows clipboard: Unicode text, registered formats such as HTML and RTF, PNG images and file lists.
use crate::gfx::{gfx, Image};
use std::path::PathBuf;
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::{HANDLE, HGLOBAL},
        System::{DataExchange::*, Memory::*},
        UI::Shell::{DragQueryFileW, HDROP},
    },
};
struct Open;
impl Open {
    fn new() -> Option<Open> {
        // Other programs may hold the clipboard briefly.
        for _ in 0..8 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
const UNICODE: u32 = 13;
const DIB: u32 = 8;
const HDROP_FORMAT: u32 = 15;
fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}
fn read(id: u32) -> Option<Vec<u8>> {
    unsafe {
        let h = HGLOBAL(GetClipboardData(id).ok()?.0);
        let p = GlobalLock(h);
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p as *const u8, GlobalSize(h)).to_vec();
        let _ = GlobalUnlock(h);
        Some(v)
    }
}
fn write(id: u32, data: &[u8]) {
    unsafe {
        let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)) else {
            return;
        };
        let p = GlobalLock(h);
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
            let _ = GlobalUnlock(h);
            // Ownership passes to the system on success.
            let _ = SetClipboardData(id, Some(HANDLE(h.0)));
        }
    }
}
/// What to place on the clipboard. Every present form is offered at once.
#[derive(Default)]
pub struct Data {
    pub text: Option<String>,
    /// An HTML fragment without the clipboard header.
    pub html: Option<String>,
    pub rtf: Option<Vec<u8>>,
    pub png: Option<Vec<u8>>,
    /// Private lossless form for this suite, tagged by name.
    pub custom: Option<(&'static str, Vec<u8>)>,
}
pub fn set(d: Data) {
    let Some(_o) = Open::new() else { return };
    unsafe {
        let _ = EmptyClipboard();
    }
    if let Some((name, v)) = &d.custom {
        write(format(name), v)
    }
    if let Some(s) = &d.html {
        write(format("HTML Format"), html_envelope(s).as_bytes())
    }
    if let Some(v) = &d.rtf {
        write(format("Rich Text Format"), v)
    }
    if let Some(v) = &d.png {
        write(format("PNG"), v)
    }
    if let Some(s) = &d.text {
        let v: Vec<u8> = s
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        write(UNICODE, &v)
    }
}
pub fn set_text(s: &str) {
    set(Data {
        text: Some(s.into()),
        ..Default::default()
    })
}
pub fn text() -> Option<String> {
    let _o = Open::new()?;
    let v = read(UNICODE)?;
    let u: Vec<u16> = v
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|c| *c != 0)
        .collect();
    Some(String::from_utf16_lossy(&u).replace("\r\n", "\n"))
}
/// The copied HTML fragment, if any.
pub fn html() -> Option<String> {
    let _o = Open::new()?;
    let s = String::from_utf8_lossy(&read(format("HTML Format"))?).into_owned();
    let a = s.find("<!--StartFragment-->").map(|i| i + 20)?;
    let b = s[a..].find("<!--EndFragment-->")? + a;
    Some(s[a..b].to_owned())
}
pub fn custom(name: &str) -> Option<Vec<u8>> {
    let _o = Open::new()?;
    read(format(name))
}
/// PNG bytes from an image on the clipboard.
pub fn png() -> Option<Vec<u8>> {
    let _o = Open::new()?;
    if let Some(v) = read(format("PNG")) {
        return Some(v);
    }
    // A DIB lacks only the 14-byte file header.
    let dib = read(DIB)?;
    if dib.len() < 40 {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes(dib[i..i + 4].try_into().unwrap());
    let (head, bits, comp, used) = (
        u32_at(0),
        u16::from_le_bytes([dib[14], dib[15]]),
        u32_at(16),
        u32_at(32),
    );
    let table = if used > 0 {
        used
    } else if bits <= 8 {
        1 << bits
    } else {
        0
    } * 4
        + if comp == 3 && head == 40 { 12 } else { 0 };
    let mut bmp = b"BM".to_vec();
    bmp.extend((dib.len() as u32 + 14).to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend((14u32.checked_add(head)?.checked_add(table)?).to_le_bytes());
    bmp.extend(&dib);
    let i = Image::decode(&bmp, 8192)?;
    let (w, h) = i.size();
    gfx().encode(w as u32, h as u32, i.pixels(), false).ok()
}
pub fn files() -> Vec<PathBuf> {
    let Some(_o) = Open::new() else { return vec![] };
    unsafe {
        let Ok(h) = GetClipboardData(HDROP_FORMAT) else {
            return vec![];
        };
        drop_files(HDROP(h.0))
    }
}
/// # Safety
/// `h` must be a valid drop handle.
pub unsafe fn drop_files(h: HDROP) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let n = DragQueryFileW(h, u32::MAX, None);
    (0..n.min(64))
        .map(|i| {
            let mut b = vec![0; DragQueryFileW(h, i, None) as usize + 1];
            let n = DragQueryFileW(h, i, Some(&mut b));
            std::ffi::OsString::from_wide(&b[..n as usize]).into()
        })
        .collect()
}
fn html_envelope(fragment: &str) -> String {
    let head = |a, b, c, d| {
        format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n")
    };
    let (open, close) = (
        "<html><body><!--StartFragment-->",
        "<!--EndFragment--></body></html>",
    );
    let h = head(0, 0, 0, 0).len();
    let c = h + open.len();
    let d = c + fragment.len();
    format!("{}{open}{fragment}{close}", head(h, d + close.len(), c, d))
}
#[allow(unused)]
const _: windows::core::PCWSTR = w!("");
#[test]
fn html_offsets() {
    let s = html_envelope("<b>وَ</b>");
    let n = |k: &str| {
        let i = s.find(k).unwrap() + k.len() + 1;
        s[i..i + 10].parse::<usize>().unwrap()
    };
    assert_eq!(&s[n("StartFragment")..n("EndFragment")], "<b>وَ</b>");
    assert_eq!(n("EndHTML"), s.len());
}
