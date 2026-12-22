//! Draw the real controls into a memory DC without showing a test window.
use super::*;
#[test]
fn workspace_frames() {
    let _guard = crate::WINDOWS_UI_TEST.lock().unwrap();
    unsafe {
        let instance = GetModuleHandleW(nil());
        let name = wide("Warraq.LayoutTest");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            hbrBackground: CreateSolidBrush(chrome::PAPER),
            ..Default::default()
        });
        let h = CreateWindowExW(
            0,
            name.as_ptr(),
            nil(),
            WS_POPUP,
            0,
            0,
            1100,
            700,
            nil(),
            nil(),
            instance,
            nil(),
        );
        home::fonts();
        let page = home::create(h, false);
        assert!(!page.is_null());
        home::recent(
            page,
            &[
                PathBuf::from(r"C:\Documents\Annual report.docx"),
                PathBuf::from(r"C:\Projects\ميزانية.xlsx"),
                PathBuf::from(r"C:\Documents\Field notes.pdf"),
            ],
        );
        for (w, height) in [(1100, 700), (580, 420)] {
            MoveWindow(h, 0, 0, w, height, 0);
            MoveWindow(page, 0, 0, w, height, 0);
            ShowWindow(page, SW_SHOWNA);
            for ar in [false, true] {
                home::language(page, ar);
                let dc = CreateCompatibleDC(nil());
                let mut info = BITMAPINFO::default();
                info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w;
                info.bmiHeader.biHeight = height;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                let mut bits = nil();
                let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, nil(), 0);
                assert!(!bmp.is_null());
                let old = SelectObject(dc, bmp);
                SendMessageW(
                    page,
                    WM_PRINT,
                    dc as usize,
                    (PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize,
                );
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits as *const u32, (w * height) as usize);
                if let Ok(dir) = std::env::var("WARRAQ_RENDER_DIR") {
                    let mut bytes = b"BM".to_vec();
                    bytes.extend((54 + 4 * w * height).to_le_bytes());
                    bytes.extend([0; 4]);
                    bytes.extend(54i32.to_le_bytes());
                    bytes.extend(std::slice::from_raw_parts(
                        std::ptr::addr_of!(info.bmiHeader).cast::<u8>(),
                        40,
                    ));
                    bytes.extend(std::slice::from_raw_parts(
                        bits.cast::<u8>(),
                        pixels.len() * 4,
                    ));
                    std::fs::write(Path::new(&dir).join(format!("home-{w}-{ar}.bmp")), bytes)
                        .unwrap();
                }
                assert!(
                    pixels.iter().filter(|&&c| c & 0xffffff == 0xfbf8f1).count() > pixels.len() / 2
                );
                assert!(pixels.iter().filter(|&&c| c & 0xffffff == 0x17262e).count() > 100);
                SelectObject(dc, old);
                DeleteObject(bmp);
                DeleteDC(dc);
            }
        }
        DestroyWindow(h);
    }
}
