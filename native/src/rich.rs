//! Windows Rich Edit streaming. Windows SDK Richedit.h uses four-byte packing.
use super::*;
#[repr(C, packed(4))]
struct Stream {
    cookie: usize,
    error: u32,
    callback: unsafe extern "system" fn(usize, *mut u8, i32, *mut i32) -> u32,
}
#[repr(C)]
#[derive(Default)]
struct Format {
    size: u32,
    mask: u32,
    effects: u32,
    height: i32,
    offset: i32,
    color: u32,
    charset: u8,
    pitch: u8,
    face: [u16; 32],
}
unsafe extern "system" fn output(cookie: usize, data: *mut u8, len: i32, n: *mut i32) -> u32 {
    let buf = &mut *(cookie as *mut Vec<u8>);
    *n = 0;
    if len <= 0 {
        return 0;
    }
    if buf.len() + len as usize > document::LIMIT {
        return 1;
    }
    buf.extend_from_slice(std::slice::from_raw_parts(data, len as usize));
    *n = len;
    0
}
unsafe extern "system" fn input(cookie: usize, data: *mut u8, len: i32, n: *mut i32) -> u32 {
    let buf = &mut *(cookie as *mut &[u8]);
    let count = buf.len().min(len.max(0) as usize);
    if count != 0 {
        std::ptr::copy_nonoverlapping(buf.as_ptr(), data, count);
    }
    *buf = &buf[count..];
    *n = count as i32;
    0
}
pub unsafe fn bytes(view: HWND) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let mut stream = Stream {
        cookie: std::ptr::addr_of_mut!(buf) as usize,
        error: 0,
        callback: output,
    };
    SendMessageW(
        view,
        WM_USER + 74,
        3,
        std::ptr::addr_of_mut!(stream) as isize,
    );
    if buf.last() == Some(&0) {
        buf.pop();
    }
    (stream.error == 0 && valid(&buf)).then_some(buf)
}
// Accept the text-only subset. Objects, links to external content, embedded
// images and binary payloads cannot be round-tripped by this editor.
fn valid(data: &[u8]) -> bool {
    if !data.starts_with(b"{\\rtf1") || data.len() > document::LIMIT || data.contains(&0) {
        return false;
    }
    let mut depth = 0u16;
    let mut i = 0;
    while i < data.len() {
        match data[i] {
            b'{' => {
                depth += 1;
                if depth > 128 {
                    return false;
                }
            }
            b'}' => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
                if depth == 0 {
                    return data[i + 1..].iter().all(u8::is_ascii_whitespace);
                }
            }
            b'\\' => {
                i += 1;
                let first = i;
                while data.get(i).is_some_and(u8::is_ascii_alphabetic) {
                    i += 1;
                }
                if i > first {
                    if i - first > 64
                        || [
                            b"object".as_slice(),
                            b"objdata",
                            b"pict",
                            b"field",
                            b"bin",
                            b"filetbl",
                            b"datastore",
                            b"fontemb",
                            b"shp",
                        ]
                        .iter()
                        .any(|word| data[first..i].eq_ignore_ascii_case(word))
                    {
                        return false;
                    }
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}
pub unsafe fn load(view: HWND, mut data: &[u8]) -> bool {
    if !valid(data) {
        return false;
    }
    let mut stream = Stream {
        cookie: std::ptr::addr_of_mut!(data) as usize,
        error: 0,
        callback: input,
    };
    SendMessageW(
        view,
        WM_USER + 73,
        2,
        std::ptr::addr_of_mut!(stream) as isize,
    );
    stream.error == 0
}
pub unsafe fn style(view: HWND, id: usize) {
    let mut f = Format {
        size: size_of::<Format>() as u32,
        ..Default::default()
    };
    let p = std::ptr::addr_of_mut!(f) as isize;
    SendMessageW(view, WM_USER + 58, 1, p);
    if id <= 32 {
        let bit = 1 << (id - 30);
        f.effects = if f.mask & bit != 0 && f.effects & bit != 0 {
            0
        } else {
            bit
        };
        f.mask = bit;
    } else {
        f.mask = 0x80000000;
        f.height = f
            .height
            .saturating_add(if id == 33 { 40 } else { -40 })
            .clamp(120, 2880);
    }
    SendMessageW(view, WM_USER + 68, 1, std::ptr::addr_of_mut!(f) as isize);
    SetFocus(view);
}
#[test]
fn reject_active_content() {
    assert!(valid(br"{\rtf1 hello \{world\}}"));
    assert!(!valid(br"{\rtf1 {\object junk}}"));
    assert!(!valid(br"{\rtf1 {\FiELD junk}}"));
    assert!(!valid(br"{\rtf1"));
}
#[test]
fn rich_round_trip() {
    let _guard = crate::WINDOWS_UI_TEST.lock().unwrap();
    unsafe {
        assert!(!LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null());
        let v = CreateWindowExW(
            0,
            wide("RICHEDIT50W").as_ptr(),
            nil(),
            WS_POPUP | ES_MULTILINE as u32,
            0,
            0,
            600,
            200,
            nil(),
            nil(),
            GetModuleHandleW(nil()),
            nil(),
        );
        assert!(!v.is_null());
        set(v, "Warraq وَرَّاق");
        SendMessageW(v, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
        style(v, 30);
        let data = bytes(v).unwrap();
        set(v, "");
        assert!(load(v, &data));
        assert_eq!(get(v), "Warraq وَرَّاق");
        let mut f = Format {
            size: size_of::<Format>() as u32,
            ..Default::default()
        };
        SendMessageW(v, WM_USER + 58, 1, std::ptr::addr_of_mut!(f) as isize);
        assert_eq!(f.effects & 1, 1);
        DestroyWindow(v);
    }
}
