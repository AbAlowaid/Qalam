use crate::*;
use std::path::PathBuf;
use warraq_ui::{
    gfx::*,
    text::{Align, Para, Style, TextLayout},
    theme::*,
    ui::{Event, Harness, Ui},
};
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::*,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_numerics::Vector2;

pub const ARABIC: &str = "بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ، هذا نصٌّ عربيّ لا يُكسر.";
pub const MIXED: &str = "تقرير Q4 لعام 2026 عن Warraq جاهز";
pub fn folder() -> PathBuf {
    let d = std::path::absolute(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/output-check"
    ))
    .unwrap();
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn para(w: f32, rtl: bool) -> Para {
    Para {
        width: w,
        wrap: true,
        rtl,
        ..Default::default()
    }
}
fn line(p: &Painter, s: &str, st: &Style, x: f32, y: f32, w: f32, rtl: bool) {
    p.text(
        &TextLayout::plain(s, st, &para(w, rtl)),
        pt(x, y),
        Color::BLACK,
    )
}
fn picture(alpha: bool) -> Image {
    let mut v = vec![];
    for y in 0..64u32 {
        for x in 0..64u32 {
            let a = if alpha { x * 4 } else { 255 };
            let k = |c: u32| (c * a / 255) as u8;
            v.extend([k(y * 4), k(80), k(255 - y * 3), a as u8])
        }
    }
    Image::from_bgra(64, 64, v)
}
fn noise() -> Image {
    let (mut v, mut s) = (vec![], 7u32);
    for y in 0..200u32 {
        for x in 0..200u32 {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = s >> 28;
            v.extend([(x + n) as u8, (y + n) as u8, (128 + n * 2) as u8, 255])
        }
    }
    Image::from_bgra(200, 200, v)
}
/// One page per area of risk, so a failure points at its cause.
pub struct Sample(Image, Image, Image);
impl Sample {
    pub fn new() -> Sample {
        Sample(picture(false), picture(true), noise())
    }
}
impl Pages for Sample {
    fn count(&self) -> usize {
        6
    }
    fn size(&self, i: usize) -> (f32, f32) {
        if i == 5 {
            (960., 540.)
        } else {
            (600., 400.)
        }
    }
    fn paint(&self, i: usize, p: &Painter) {
        let red = rgb(0xBF3B24);
        match i {
            0 => {
                line(p, ARABIC, &Style::new("Amiri", 24.), 20., 20., 560., true);
                line(
                    p,
                    MIXED,
                    &Style::new("IBM Plex Sans Arabic", 20.),
                    20.,
                    110.,
                    560.,
                    true,
                );
                line(
                    p,
                    "Office affine text: fi, AV, Tomorrow.",
                    &Style::new("Tinos", 22.),
                    20.,
                    160.,
                    560.,
                    false,
                );
                line(
                    p,
                    "حروف نستعليق ونسخ",
                    &Style::new("Noto Naskh Arabic", 26.),
                    20.,
                    200.,
                    560.,
                    true,
                );
                line(
                    p,
                    "English inside حروف عربية sentence",
                    &Style::new("Cairo", 18.),
                    20.,
                    260.,
                    560.,
                    false,
                );
                line(
                    p,
                    "Segoe UI Variable شكل",
                    &Style::new("Segoe UI Variable", 18.),
                    20.,
                    300.,
                    560.,
                    false,
                );
                line(
                    p,
                    "Bahnschrift 0123",
                    &Style::new("Bahnschrift", 18.),
                    20.,
                    340.,
                    560.,
                    false,
                );
            }
            1 => {
                for (k, (bold, italic)) in
                    [(false, false), (true, false), (false, true), (true, true)]
                        .into_iter()
                        .enumerate()
                {
                    for (j, f) in ["Tinos", "Lateef", "Caveat"].into_iter().enumerate() {
                        let st = Style {
                            weight: if bold { 700 } else { 400 },
                            italic,
                            underline: k == 3,
                            ..Style::new(f, 26.)
                        };
                        line(
                            p,
                            "Heading عنوان",
                            &st,
                            20. + 190. * j as f32,
                            20. + 60. * k as f32,
                            180.,
                            false,
                        );
                    }
                }
                p.with(rotate(30., pt(300., 300.)), |p| {
                    line(
                        p,
                        "Rotated مائل",
                        &Style::new("Amiri", 28.),
                        250.,
                        280.,
                        300.,
                        false,
                    )
                });
                p.with(scale(-1., 1.), |p| {
                    line(
                        p,
                        "Mirror",
                        &Style::new("Tinos", 28.),
                        -580.,
                        300.,
                        300.,
                        false,
                    )
                });
            }
            2 => {
                p.clip(rect(20., 20., 150., 100.), |p| {
                    p.ellipse(rect(0., 0., 200., 160.), red);
                    p.with(rotate(20., pt(90., 70.)), |p| {
                        p.fill(rect(60., 40., 80., 30.), Color::BLACK.alpha(0.5))
                    })
                });
                let star = "M100 10 L40 180 L190 60 L10 60 L160 180 Z";
                p.with(translate(200., 10.), |p| {
                    p.group(1., Some(&gfx().path(star)), |p| {
                        p.fill(rect(0., 0., 200., 200.), rgb(0x2D5FA8))
                    })
                });
                p.group(0.4, None, |p| {
                    p.fill(rect(420., 20., 100., 100.), red);
                    p.fill(rect(460., 60., 100., 100.), rgb(0x1B7A53));
                });
                for (k, d) in [
                    Dash::Solid,
                    Dash::Dash,
                    Dash::Dot,
                    Dash::DashDot,
                    Dash::LongDash,
                ]
                .into_iter()
                .enumerate()
                {
                    p.line_dash(
                        pt(20., 230. + 20. * k as f32),
                        pt(300., 230. + 20. * k as f32),
                        red,
                        1. + k as f32,
                        d,
                    )
                }
                p.round_dash(
                    rect(330., 220., 120., 80.),
                    16.,
                    Color::BLACK,
                    3.,
                    Dash::Dash,
                );
                p.with(scale(2., 0.5), |p| {
                    p.path(
                        "M240 440 C260 400 280 520 290 460",
                        None,
                        Some((red, 6., Dash::Solid)),
                    )
                });
                p.icon("print", rect(330., 320., 60., 60.), 48., Color::BLACK);
            }
            3 => {
                let g = |angle| Gradient {
                    stops: vec![(0., red), (0.4, rgb(0xF0A24A)), (1., rgb(0x2D5FA8))],
                    angle,
                };
                p.fill_gradient(rect(20., 20., 160., 100.), &g(0.), None);
                p.fill_gradient(rect(200., 20., 160., 100.), &g(45.), None);
                p.with(rotate(15., pt(460., 70.)), |p| {
                    p.fill_gradient(rect(380., 20., 160., 100.), &g(90.), None)
                });
                let fade = Gradient {
                    stops: vec![(0., red), (1., red.alpha(0.))],
                    angle: 0.,
                };
                p.fill(rect(20., 190., 160., 10.), Color::BLACK);
                p.fill_gradient(rect(20., 150., 160., 100.), &fade, None);
                p.group(0.5, None, |p| {
                    p.fill_gradient(
                        rect(200., 150., 160., 100.),
                        &g(90.),
                        Some(&gfx().path("M200 250 L280 150 L360 250 Z")),
                    )
                });
                p.shadow(
                    rect(400., 170., 140., 80.),
                    8.,
                    16.,
                    Color::BLACK.alpha(0.3),
                );
                p.round(rect(400., 170., 140., 80.), 8., Color::WHITE);
            }
            4 => {
                p.fill(rect(10., 80., 580., 30.), rgb(0xF0A24A));
                p.image(&self.0, rect(20., 20., 128., 128.));
                p.image(&self.1, rect(170., 20., 128., 128.));
                p.image_part(&self.0, rect(320., 20., 128., 128.), None, 0.5);
                p.image_part(
                    &self.0,
                    rect(460., 20., 100., 60.),
                    Some(rect(0., 32., 32., 32.)),
                    1.,
                );
                p.with(rotate(-20., pt(100., 280.)), |p| {
                    p.image(&self.2, rect(30., 200., 160., 160.))
                });
                p.image(&self.0, rect(300., 200., 100., 100.));
            }
            _ => {
                p.clear(rgb(0x17262E));
                p.text(
                    &TextLayout::plain(
                        "عرض تقديمي",
                        &Style {
                            weight: 700,
                            ..Style::new("Cairo", 64.)
                        },
                        &Para {
                            width: 960.,
                            align: Align::Center,
                            rtl: true,
                            ..Default::default()
                        },
                    ),
                    pt(0., 200.),
                    Color::WHITE,
                )
            }
        }
    }
}
pub struct Raster {
    doc: PdfDocument,
}
impl Raster {
    pub fn open(bytes: &[u8]) -> Raster {
        // Windows.Data.Pdf frees a cached device while the process exits, and DXGI raises an exception
        // there if nothing else holds it. Only these tests use that library.
        std::mem::forget(gfx());
        let s = InMemoryRandomAccessStream::new().unwrap();
        let w = DataWriter::CreateDataWriter(&s).unwrap();
        w.WriteBytes(bytes).unwrap();
        w.StoreAsync().unwrap().join().unwrap();
        w.DetachStream().unwrap();
        s.Seek(0).unwrap();
        Raster {
            doc: PdfDocument::LoadFromStreamAsync(&s)
                .unwrap()
                .join()
                .unwrap(),
        }
    }
    /// BGRA pixels at the requested size.
    pub fn page(&self, i: u32, w: u32, h: u32) -> Vec<u8> {
        let page = self.doc.GetPage(i).unwrap();
        let o = PdfPageRenderOptions::new().unwrap();
        o.SetDestinationWidth(w).unwrap();
        o.SetDestinationHeight(h).unwrap();
        let s = InMemoryRandomAccessStream::new().unwrap();
        page.RenderWithOptionsToStreamAsync(&s, &o)
            .unwrap()
            .join()
            .unwrap();
        s.Seek(0).unwrap();
        let d = BitmapDecoder::CreateAsync(&s).unwrap().join().unwrap();
        let t = BitmapTransform::new().unwrap();
        t.SetScaledWidth(w).unwrap();
        t.SetScaledHeight(h).unwrap();
        d.GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .unwrap()
        .join()
        .unwrap()
        .DetachPixelData()
        .unwrap()
        .to_vec()
    }
}
/// Averages 4 x 4 blocks.
fn shrink(px: &[u8], w: u32) -> Vec<u8> {
    let (w, h) = (w as usize, px.len() / 4 / w as usize);
    let mut o = vec![];
    for y in 0..h / 4 {
        for x in 0..w / 4 {
            for c in 0..4 {
                let s: u32 = (0..16)
                    .map(|i| px[((y * 4 + i / 4) * w + x * 4 + i % 4) * 4 + c] as u32)
                    .sum();
                o.push((s / 16) as u8)
            }
        }
    }
    o
}
/// Mean difference per channel over the pixels either side marked, on a 0..255 scale, and the
/// difference of the average ink.
pub fn difference(a: &[u8], b: &[u8]) -> (f32, f32) {
    assert_eq!(a.len(), b.len());
    let (mut d, mut n, mut ia, mut ib) = (0u64, 0u64, 0u64, 0u64);
    for (x, y) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        if x[..3] != [255; 3] || y[..3] != [255; 3] {
            n += 3;
            for i in 0..3 {
                d += x[i].abs_diff(y[i]) as u64;
                ia += 255 - x[i] as u64;
                ib += 255 - y[i] as u64;
            }
        }
    }
    let n = n.max(1) as f32;
    (d as f32 / n, (ia as f32 - ib as f32).abs() / n)
}
#[test]
fn looks_like_the_painter() {
    let pages = Sample::new();
    let meta = Meta {
        title: "عيّنة Sample".into(),
        author: "وَرَّاق".into(),
        language: "ar".into(),
    };
    let data = pdf(&pages, &meta).unwrap();
    let dir = folder();
    std::fs::write(dir.join("sample.pdf"), &data).unwrap();
    // Structure, as an independent parser sees it.
    let d = lopdf::Document::load_mem(&data).unwrap();
    assert_eq!(d.get_pages().len(), 6);
    for (n, id) in d.get_pages() {
        let ops = lopdf::content::Content::decode(&d.get_page_content(id)).unwrap();
        assert!(!ops.operations.is_empty(), "page {n}");
        let mut depth = 0i32;
        for o in &ops.operations {
            match o.operator.as_str() {
                "q" => depth += 1,
                "Q" => depth -= 1,
                _ => {}
            }
            assert!(depth >= 0)
        }
        assert_eq!(depth, 0);
        let b = d.get_dictionary(id).unwrap().get(b"MediaBox").unwrap();
        let w = b.as_array().unwrap()[2].as_float().unwrap();
        assert_eq!(w, pages.size(n as usize - 1).0 * 0.75);
    }
    // The repeated picture is stored once: opaque, translucent with its mask, and the photo.
    let images = d
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .filter(|s| s.dict.get(b"Subtype").and_then(|v| v.as_name()).ok() == Some(b"Image"))
        .count();
    assert_eq!(images, 4);
    let r = Raster::open(&data);
    let mut bad = vec![];
    for i in 0..pages.count() {
        let (w, h) = pages.size(i);
        let (pw, ph, want) = gfx()
            .render(w, h, 4., |p| {
                p.clear(Color::WHITE);
                pages.paint(i, p)
            })
            .unwrap();
        let got = r.page(i as u32, pw, ph);
        let both = [&want[..], &got[..]].concat();
        std::fs::write(
            dir.join(format!("page{i}.png")),
            gfx().encode(pw, ph * 2, &both, false).unwrap(),
        )
        .unwrap();
        // Windows draws PDF glyphs without smoothing, so compare averages at 1x. Text shifted by a
        // quarter of a DIP already differs by more than 40.
        let (diff, ink) = difference(&shrink(&want, pw), &shrink(&got, pw));
        println!("page {i}: difference {diff:.2}, ink {ink:.2}");
        if diff > 26. || ink > 3. {
            bad.push((i, diff, ink))
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
/// Prints through "Microsoft Print to PDF" into a file. Never touches another printer.
#[test]
fn prints_to_a_file() {
    const NAME: &str = "Microsoft Print to PDF";
    if !printer::printers().iter().any(|p| p.name == NAME) {
        println!("page printing unverified: {NAME} is not installed");
        return;
    }
    let caps = printer::capabilities(NAME);
    assert!(!caps.papers.is_empty() && caps.paper.is_some());
    println!(
        "page caps: {} papers, copies {}, collate {}, color {}, duplex {}, margin {:?}",
        caps.papers.len(),
        caps.copies,
        caps.collate,
        caps.color,
        caps.two_sided,
        caps.paper.as_ref().unwrap().margin
    );
    let out = folder().join("printed.pdf");
    let _ = std::fs::remove_file(&out);
    let o = PrintOptions {
        printer: NAME.into(),
        pages: Some(vec![0, 5]),
        copies: 2,
        output: Some(out.clone()),
        ..Default::default()
    };
    print(Default::default(), "Warraq test", &Sample::new(), &o).unwrap();
    // The spooler finishes the file shortly after the job is accepted.
    let mut data = vec![];
    for _ in 0..100 {
        data = std::fs::read(&out).unwrap_or_default();
        if data.len() > 1000 && data.trim_ascii_end().ends_with(b"%%EOF") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let d = lopdf::Document::load_mem(&data).unwrap();
    let boxes: Vec<_> = d
        .get_pages()
        .values()
        .map(|id| {
            d.get_dictionary(*id)
                .unwrap()
                .get(b"MediaBox")
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_float().unwrap() as i32)
                .collect::<Vec<_>>()
        })
        .collect();
    println!("page printed {} bytes, {boxes:?}", data.len());
    assert_eq!(boxes.len(), 4);
    // The paper shows what the preview promises.
    let pages = Sample::new();
    let sheets = Sheets::new(&pages, &o, &caps.papers, caps.paper.as_ref());
    let (w, h) = sheets.size(0);
    let (pw, ph, want) = gfx()
        .render(w, h, 4., |p| {
            p.clear(Color::WHITE);
            sheets.paint(0, p)
        })
        .unwrap();
    let got = Raster::open(&data).page(2, pw, ph);
    let (diff, ink) = difference(&shrink(&want, pw), &shrink(&got, pw));
    println!("page print: difference {diff:.2}, ink {ink:.2}");
    std::fs::write(
        folder().join("printed.png"),
        gfx().encode(pw, ph, &got, false).unwrap(),
    )
    .unwrap();
    assert!(diff < 40. && ink < 4.);
}
/// Independent readers. Runs when MIDAD_PYTHON names a Python with the packages.
#[test]
fn text_survives_in_other_readers() {
    let meta = Meta {
        title: "عيّنة Sample".into(),
        author: "وَرَّاق".into(),
        language: "ar".into(),
    };
    let data = pdf(&Sample::new(), &meta).unwrap();
    let d = lopdf::Document::load_mem(&data).unwrap();
    let text = d.extract_text(&[1]).unwrap();
    assert!(
        text.contains("Office affine text: fi, AV, Tomorrow."),
        "{text}"
    );
    // The file keeps visual order. Reading backwards gives the original characters.
    let back: String = text.chars().rev().collect();
    for w in ["الرَّحْمَٰنِ", "نصٌّ", "لا", "نستعليق"] {
        assert!(back.contains(w), "{w} in {back}")
    }
    let Some(python) = std::env::var_os("MIDAD_PYTHON") else {
        println!("page text: MIDAD_PYTHON is not set, other readers skipped");
        return;
    };
    let path = folder().join("text.pdf");
    std::fs::write(&path, &data).unwrap();
    let out = std::process::Command::new(python)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/tools/check-pdf.py"
        ))
        .arg(&path)
        .output()
        .unwrap();
    println!("page {}", String::from_utf8_lossy(&out.stdout));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn face(path: &std::path::Path) -> IDWriteFontFace {
    unsafe {
        let dw: IDWriteFactory = gfx().dw.cast().unwrap();
        let f = dw
            .CreateFontFileReference(&HSTRING::from(path.as_os_str()), None)
            .unwrap();
        let (mut ok, mut kind, mut face, mut n) = Default::default();
        f.Analyze(&mut ok, &mut kind, Some(&mut face), &mut n)
            .unwrap();
        dw.CreateFontFace(face, &[Some(f)], 0, DWRITE_FONT_SIMULATIONS_NONE)
            .unwrap()
    }
}
/// Draws "Warraq 2026" with a face that is not in any collection, plus a repeating picture brush.
struct Raw(IDWriteFontFace, Image);
impl Pages for Raw {
    fn count(&self) -> usize {
        1
    }
    fn size(&self, _: usize) -> (f32, f32) {
        (400., 160.)
    }
    fn paint(&self, _: usize, p: &Painter) {
        let text: Vec<u16> = "Warraq 2026".encode_utf16().collect();
        let code: Vec<u32> = text.iter().map(|c| *c as u32).collect();
        let mut g = vec![0u16; code.len()];
        let map: Vec<u16> = (0..code.len() as u16).collect();
        unsafe {
            self.0
                .GetGlyphIndices(code.as_ptr(), code.len() as u32, g.as_mut_ptr())
                .unwrap();
            let run = DWRITE_GLYPH_RUN {
                fontFace: std::mem::ManuallyDrop::new(Some(self.0.clone())),
                fontEmSize: 48.,
                glyphCount: g.len() as u32,
                glyphIndices: g.as_ptr(),
                ..Default::default()
            };
            let about = DWRITE_GLYPH_RUN_DESCRIPTION {
                string: PCWSTR(text.as_ptr()),
                stringLength: text.len() as u32,
                clusterMap: map.as_ptr(),
                ..Default::default()
            };
            let c = p
                .ctx
                .CreateSolidColorBrush(&Default::default(), None)
                .unwrap();
            c.SetColor(&D2D1_COLOR_F {
                r: 0.,
                g: 0.,
                b: 0.,
                a: 1.,
            });
            p.ctx.DrawGlyphRun(
                Vector2 { X: 20., Y: 70. },
                &run,
                Some(&about),
                &c,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            std::mem::ManuallyDrop::into_inner(run.fontFace);
            // A tiled brush, which the painter itself does not offer.
            let size = D2D_SIZE_U {
                width: 64,
                height: 64,
            };
            let b = p
                .ctx
                .CreateBitmap(
                    size,
                    Some(self.1.pixels().as_ptr() as _),
                    256,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 192.,
                        dpiY: 192.,
                        ..Default::default()
                    },
                )
                .unwrap();
            let rt: ID2D1RenderTarget = p.ctx.cast().unwrap();
            let brush = rt
                .CreateBitmapBrush(
                    &b,
                    Some(&D2D1_BITMAP_BRUSH_PROPERTIES {
                        extendModeX: D2D1_EXTEND_MODE_WRAP,
                        extendModeY: D2D1_EXTEND_MODE_MIRROR,
                        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    }),
                    None,
                )
                .unwrap();
            p.ctx.FillRectangle(
                &D2D_RECT_F {
                    left: 20.,
                    top: 90.,
                    right: 380.,
                    bottom: 150.,
                },
                &brush,
            );
        }
    }
}
#[test]
fn cff_and_restricted_fonts() {
    let dir = folder();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    // The same typeface with a license that forbids embedding.
    let mut f = std::fs::read(root.join("../../../fonts/lato-700.ttf")).unwrap();
    let at = |f: &[u8], i: usize| u32::from_be_bytes(f[i..i + 4].try_into().unwrap()) as usize;
    let os2 = (0..f[5] as usize)
        .map(|i| 12 + 16 * i)
        .find(|i| &f[*i..i + 4] == b"OS/2")
        .unwrap();
    let os2 = at(&f, os2 + 8);
    f[os2 + 8..os2 + 10].copy_from_slice(&[0, 2]);
    std::fs::write(dir.join("restricted.ttf"), f).unwrap();
    for (path, embeds) in [
        (root.join("tests/data/cff.otf"), Some("FontFile3")),
        (dir.join("restricted.ttf"), None),
    ] {
        let pages = Raw(face(&path), picture(false));
        let data = pdf(&pages, &Meta::default()).unwrap();
        std::fs::write(dir.join(format!("raw-{}.pdf", embeds.is_some())), &data).unwrap();
        let d = lopdf::Document::load_mem(&data).unwrap();
        let has = |k: &str| {
            d.objects
                .values()
                .filter_map(|o| o.as_dict().ok())
                .any(|o| o.has(k.as_bytes()))
        };
        assert_eq!(has("FontFile3"), embeds.is_some());
        assert!(!has("FontFile2"));
        assert!(d.extract_text(&[1]).unwrap().contains("Warraq 2026"));
        let (w, h, want) = gfx()
            .render(400., 160., 4., |p| {
                p.clear(Color::WHITE);
                pages.paint(0, p)
            })
            .unwrap();
        let got = Raster::open(&data).page(0, w, h);
        let both = [&want[..], &got[..]].concat();
        std::fs::write(
            dir.join(format!("raw-{}.png", embeds.is_some())),
            gfx().encode(w, h * 2, &both, false).unwrap(),
        )
        .unwrap();
        let (d, ink) = difference(&shrink(&want, w), &shrink(&got, w));
        println!("page raw {embeds:?}: difference {d:.2}, ink {ink:.2}");
        assert!(d < 8. && ink < 3.);
    }
}
/// Uses an effect, which has no vector form.
struct Blurred;
impl Pages for Blurred {
    fn count(&self) -> usize {
        1
    }
    fn size(&self, _: usize) -> (f32, f32) {
        (20_000., 300.)
    }
    fn paint(&self, _: usize, p: &Painter) {
        p.fill(rect(0., 0., 10_000., 300.), Color::BLACK);
        unsafe {
            let e = p.ctx.CreateEffect(&CLSID_D2D1Flood).unwrap();
            p.ctx.DrawImage(
                &e.GetOutput().unwrap(),
                None,
                Some(&D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: 50.,
                    bottom: 50.,
                }),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            )
        }
    }
}
#[test]
fn falls_back_to_a_picture_and_accepts_huge_pages() {
    let data = pdf(&Blurred, &Meta::default()).unwrap();
    let d = lopdf::Document::load_mem(&data).unwrap();
    let id = d.get_pages()[&1];
    let page = d.get_dictionary(id).unwrap();
    assert!(page.has(b"UserUnit"));
    let s = String::from_utf8(d.get_page_content(id)).unwrap();
    assert!(s.contains("Do") && !s.contains(" re"), "{s}");
}
#[test]
fn grey_and_layout_options() {
    struct None0;
    impl Pages for None0 {
        fn count(&self) -> usize {
            0
        }
        fn size(&self, _: usize) -> (f32, f32) {
            (0., 0.)
        }
        fn paint(&self, _: usize, _: &Painter) {}
    }
    assert!(pdf(&None0, &Meta::default()).is_err());
    let o = PrintOptions {
        color: false,
        per_sheet: 4,
        rtl: true,
        ..Default::default()
    };
    let data = pdf_with(&Sample::new(), &Meta::default(), &o).unwrap();
    std::fs::write(folder().join("grey.pdf"), &data).unwrap();
    let r = Raster::open(&data);
    let px = r.page(0, 1122, 794);
    std::fs::write(
        folder().join("grey.png"),
        gfx().encode(1122, 794, &px, false).unwrap(),
    )
    .unwrap();
    assert_eq!(
        lopdf::Document::load_mem(&data).unwrap().get_pages().len(),
        2
    );
    let tinted = px
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0].abs_diff(p[1]).max(p[1].abs_diff(p[2])) > 12)
        .count();
    assert_eq!(tinted, 0);
}
struct Book;
impl Pages for Book {
    fn count(&self) -> usize {
        100
    }
    fn size(&self, _: usize) -> (f32, f32) {
        (793.7, 1122.5)
    }
    fn paint(&self, i: usize, p: &Painter) {
        for k in 0..12 {
            let y = 60. + 84. * k as f32;
            let s = format!("{} {MIXED} {ARABIC} ", i * 12 + k).repeat(4);
            line(p, &s, &Style::new("Amiri", 16.), 60., y, 670., true);
        }
        let s = format!(
            "Page {} The quick brown fox jumps over the lazy dog.",
            i + 1
        );
        line(p, &s, &Style::new("Tinos", 14.), 60., 1080., 670., false);
    }
}
#[test]
fn hundred_pages() {
    let t = std::time::Instant::now();
    let data = pdf(&Book, &Meta::default()).unwrap();
    let ms = t.elapsed().as_millis();
    std::fs::write(folder().join("book.pdf"), &data).unwrap();
    println!("page book: 100 pages, {} KB, {ms} ms", data.len() / 1024);
    assert!(data.len() < 3 << 20 && ms < 30_000);
}
fn office_printer() -> Vec<(printer::Printer, printer::Capabilities)> {
    let a4 = Paper {
        margin: [16.; 4],
        ..Paper::a4()
    };
    let a5 = Paper {
        id: 11,
        name: "A5".into(),
        w: 559.4,
        h: 793.7,
        margin: [16.; 4],
    };
    let p = |name: &str, is_default| printer::Printer {
        name: name.into(),
        is_default,
    };
    let c = printer::Capabilities {
        papers: vec![a4.clone(), a5],
        paper: Some(a4),
        color: true,
        two_sided: true,
        collate: true,
        copies: 99,
        default_color: true,
        default_duplex: Duplex::Off,
    };
    vec![
        (p("Office LaserJet 4200", true), c.clone()),
        (
            p("Plain mono", false),
            printer::Capabilities {
                color: false,
                two_sided: false,
                papers: vec![],
                paper: None,
                ..c
            },
        ),
    ]
}
fn drive(ar: bool, dark: bool, (w, h, scale): (f32, f32, f32)) {
    let book = Book;
    let mut d = PrintDialog::with_printers(
        if ar {
            "تقرير سنوي"
        } else {
            "Annual report"
        },
        2,
        office_printer(),
    );
    let mut x = Harness::new(w, h, Tool::Midad, dark, ar);
    x.scale = scale;
    let mut got = None;
    macro_rules! ui {
        () => {
            |u: &mut Ui| {
                if let Some(a) = d.ui(u, &book) {
                    got = Some(a)
                }
            }
        };
    }
    let t = |en: &'static str, arabic: &'static str| if ar { arabic } else { en };
    let shot = format!(
        "dialog-{}-{}-{w}x{h}",
        t("en", "ar"),
        if dark { "dark" } else { "light" }
    );
    x.send(Event::None, ui!());
    x.png(&folder().join(format!("{shot}.png")), ui!());
    // Every control lies inside the window unless it can be scrolled to.
    let names: Vec<_> = x.mem.access.iter().map(|a| a.label.clone()).collect();
    for n in [
        t("Print", "طباعة"),
        t("Save as PDF", "حفظ بصيغة PDF"),
        t("Cancel", "إلغاء"),
    ] {
        let a = x
            .mem
            .access
            .iter()
            .rev()
            .find(|a| a.label == n)
            .unwrap_or_else(|| panic!("{n} in {names:?}"));
        assert!(a.rect.x >= 0. && a.rect.right() <= w && a.rect.bottom() <= h);
    }
    // Copies accept Arabic digits, and a bad value blocks printing.
    x.press(t("More copies", "نسخ أكثر"), ui!());
    x.press(t("Copies", "عدد النسخ"), ui!());
    x.key("Ctrl+A", ui!());
    x.text("x", ui!());
    x.press(t("Print", "طباعة"), ui!());
    x.key("Ctrl+A", ui!());
    x.press(t("Copies", "عدد النسخ"), ui!());
    x.key("Ctrl+A", ui!());
    x.text("٣", ui!());
    // Choose pages by keyboard: Tab from Copies skips over the stepper and Collate.
    x.press(t("Pages", "الصفحات"), ui!());
    x.press(t("Selected pages", "صفحات محددة"), ui!());
    x.text("٢-٤، 99x", ui!());
    x.png(&folder().join(format!("{shot}-error.png")), ui!());
    let on = |x: &Harness, n: &str| {
        x.mem
            .access
            .iter()
            .rev()
            .find(|a| a.label == n)
            .unwrap()
            .enabled
    };
    assert!(!on(&x, t("Print", "طباعة")));
    for _ in 0..5 {
        x.key("Backspace", ui!())
    }
    assert!(on(&x, t("Print", "طباعة")));
    // Page through the preview.
    x.press(t("Next sheet", "الورقة التالية"), ui!());
    x.press(t("Next sheet", "الورقة التالية"), ui!());
    assert!(!on(&x, t("Next sheet", "الورقة التالية")));
    let view = x
        .mem
        .access
        .iter()
        .find(|a| a.label == t("Print preview", "معاينة الطباعة"))
        .unwrap()
        .clone();
    let says = if ar {
        "الورقة ٣ من ٣"
    } else {
        "Sheet 3 of 3"
    };
    assert_eq!(view.value.as_deref(), Some(says));
    let c = view.rect.center();
    x.hover(c.x, c.y, ui!());
    x.send(Event::Wheel { dx: 0., dy: 120. }, ui!());
    x.send(Event::Zoom(4.), ui!());
    x.drag(c, pt(c.x - 40., c.y - 30.), ui!());
    x.png(&folder().join(format!("{shot}-zoom.png")), ui!());
    x.press(t("Show the whole sheet", "عرض الورقة كاملة"), ui!());
    x.press(t("Print", "طباعة"), ui!());
    let Some(PrintAction::Print(o)) = got.take() else {
        panic!("no print")
    };
    assert_eq!((o.copies, o.pages, o.rtl), (3, Some(vec![1, 2, 3]), ar));
    assert_eq!(o.printer, "Office LaserJet 4200");
}
#[test]
fn dialog_english() {
    drive(false, false, (1280., 760., 1.));
    drive(false, true, (640., 480., 1.5));
}
#[test]
fn dialog_arabic() {
    drive(true, true, (1280., 760., 1.));
    drive(true, false, (640., 480., 1.5));
}
#[test]
fn dialog_follows_the_printer_and_cancels() {
    let book = Book;
    let mut d = PrintDialog::with_printers("x", 0, office_printer());
    let mut x = Harness::new(1280., 760., Tool::Daftar, false, false);
    let mut got = None;
    macro_rules! ui {
        () => {
            |u: &mut Ui| {
                if let Some(a) = d.ui(u, &book) {
                    got = Some(a)
                }
            }
        };
    }
    x.send(Event::None, ui!());
    let whole = |x: &Harness| {
        x.mem
            .access
            .iter()
            .find(|a| a.label == "Show the whole sheet")
            .unwrap()
            .enabled
    };
    assert!(!whole(&x), "opening keeps the fitted view");
    x.press("Zoom in", ui!());
    assert!(whole(&x));
    x.press("Show the whole sheet", ui!());
    assert!(!whole(&x));
    x.press("Pages per sheet", ui!());
    x.press("4", ui!());
    x.press("Color", ui!());
    x.press("Grayscale", ui!());
    x.press("Two-sided", ui!());
    x.press("Short edge", ui!());
    x.press("Paper", ui!());
    x.press("A5", ui!());
    x.png(&folder().join("dialog-nup.png"), ui!());
    x.press("Save as PDF", ui!());
    let Some(PrintAction::ExportPdf(o)) = got.take() else {
        panic!("no export")
    };
    assert_eq!(
        (o.per_sheet, o.color, o.duplex),
        (4, false, Duplex::ShortEdge)
    );
    assert_eq!(o.paper.unwrap().id, 11);
    x.press("Printer", ui!());
    x.press("Plain mono", ui!());
    for gone in ["Color", "Two-sided", "Paper"] {
        assert!(!x.mem.access.iter().any(|a| a.label == gone), "{gone}")
    }
    // Tab stays inside the dialog and Escape leaves it, also from the preview.
    x.key("Tab", ui!());
    x.press("Print preview", ui!());
    x.key("PgDn", ui!());
    x.key("Esc", ui!());
    assert!(matches!(got, Some(PrintAction::Cancel)));
    // Nothing to print with: the PDF choice still works.
    let mut d = PrintDialog::with_printers("x", 0, vec![]);
    let mut x = Harness::new(640., 480., Tool::Daftar, false, false);
    x.send(Event::None, |u: &mut Ui| {
        d.ui(u, &book);
    });
    let on = |n: &str| {
        x.mem
            .access
            .iter()
            .rev()
            .find(|a| a.label == n)
            .unwrap()
            .enabled
    };
    assert!(!on("Print") && on("Save as PDF"));
}
