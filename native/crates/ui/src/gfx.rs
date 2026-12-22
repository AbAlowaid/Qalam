//! Direct2D device, bundled fonts, images and the painter used for windows, print and test renders.
use crate::text::TextLayout;
use crate::theme::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use windows::{
    core::{w, Interface, Result, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::{E_FAIL, HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
            Imaging::*,
        },
        System::Com::{StructuredStorage::CreateStreamOnHGlobal, *},
    },
};
pub use windows_numerics::Matrix3x2;
use windows_numerics::Vector2;

macro_rules! fonts { ($($f:literal),*) => { &[$(include_bytes!(concat!("../../../../fonts/", $f, ".ttf"))),*] } }
static UI_FONTS: &[&[u8]] = fonts!(
    "plexar-400",
    "plexar-500",
    "plexar-600",
    "plexar-700",
    "tinos-400",
    "tinos-400i",
    "tinos-700",
    "tinos-700i",
    "amiri-400",
    "amiri-400i",
    "amiri-700",
    "amiri-700i"
);
static DOC_FONTS: &[&[u8]] = fonts!(
    "almarai-400",
    "almarai-700",
    "aref-400",
    "arimo-400",
    "arimo-400i",
    "arimo-700",
    "arimo-700i",
    "cairo-400",
    "cairo-700",
    "caveat-400",
    "cousine-400",
    "cousine-400i",
    "cousine-700",
    "cousine-700i",
    "dancing-400",
    "harmattan-400",
    "harmattan-700",
    "kufi-400",
    "kufi-700",
    "lateef-400",
    "lateef-700",
    "lato-400",
    "lato-400i",
    "lato-700",
    "lato-700i",
    "naskh-400",
    "naskh-700",
    "notosansar-400",
    "notosansar-700",
    "ptserif-400",
    "ptserif-400i",
    "ptserif-700",
    "ptserif-700i",
    "scheherazade-400",
    "scheherazade-700",
    "sig-allura",
    "sig-greatvibes",
    "sig-gulzar",
    "sig-katibeh",
    "sig-mirza",
    "sig-mrdafoe",
    "sig-rakkas",
    "sig-reemkufi",
    "sig-sacramento",
    "tajawal-400",
    "tajawal-700"
);
pub const UI_FONT: &str = "IBM Plex Sans Arabic";
pub const SERIF: &str = "Tinos";
pub const NASKH: &str = "Amiri";

fn hs(s: &str) -> HSTRING {
    HSTRING::from(s)
}
struct Device {
    d3d: ID3D11Device,
    d2d: ID2D1Device,
}
struct DocFonts {
    collection: IDWriteFontCollection1,
    names: Vec<String>,
}
/// One per UI thread. Reach it with [`gfx`].
pub struct Gfx {
    pub d2d: ID2D1Factory1,
    pub dw: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
    ui_fonts: IDWriteFontCollection1,
    ui_names: Vec<String>,
    doc_fonts: RefCell<Option<Rc<DocFonts>>>,
    system: IDWriteFontCollection,
    wic: IWICImagingFactory,
    device: RefCell<Option<Rc<Device>>>,
    generation: Cell<u32>,
    pub software: Cell<bool>,
    paths: RefCell<HashMap<String, ID2D1PathGeometry>>,
    strokes: RefCell<HashMap<(u8, u8), ID2D1StrokeStyle>>,
}
/// The thread's graphics services. Creates factories only; the GPU device is created on first paint.
pub fn gfx() -> Rc<Gfx> {
    thread_local!(static G: RefCell<Option<Rc<Gfx>>> = const { RefCell::new(None) });
    G.with(|g| {
        g.borrow_mut()
            .get_or_insert_with(|| Rc::new(Gfx::new().expect("Direct2D is unavailable")))
            .clone()
    })
}
fn family_name(names: &IDWriteLocalizedStrings) -> Result<String> {
    unsafe {
        let (mut i, mut ok) = (0, BOOL(0));
        names.FindLocaleName(w!("en-us"), &mut i, &mut ok)?;
        if !ok.as_bool() {
            i = 0
        }
        let mut buf = vec![0u16; names.GetStringLength(i)? as usize + 1];
        names.GetString(i, &mut buf)?;
        Ok(String::from_utf16_lossy(&buf[..buf.len() - 1]))
    }
}
impl Drop for Gfx {
    fn drop(&mut self) {
        // This runs while a thread shuts down. Releasing the last GPU device then aborts the process
        // once Windows.Data.Pdf has rendered a page, so the system reclaims it instead.
        std::mem::forget(self.device.take())
    }
}
impl Gfx {
    fn new() -> Result<Gfx> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let loader = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&loader)?;
            let (ui_fonts, ui_names) = collection(&dw, &loader, UI_FONTS)?;
            let mut system = None;
            dw.cast::<IDWriteFactory>()?
                .GetSystemFontCollection(&mut system, false)?;
            Ok(Gfx {
                d2d,
                dw,
                loader,
                ui_fonts,
                ui_names,
                doc_fonts: RefCell::new(None),
                system: system.ok_or(E_FAIL)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                device: RefCell::new(None),
                generation: Cell::new(0),
                software: Cell::new(false),
                paths: RefCell::default(),
                strokes: RefCell::default(),
            })
        }
    }
    fn docs(&self) -> Rc<DocFonts> {
        self.doc_fonts
            .borrow_mut()
            .get_or_insert_with(|| {
                let (collection, names) =
                    collection(&self.dw, &self.loader, DOC_FONTS).expect("bundled fonts");
                Rc::new(DocFonts { collection, names })
            })
            .clone()
    }
    /// Which collection provides a family. Bundled fonts win so documents look the same everywhere.
    pub(crate) fn collection_for(&self, family: &str) -> Option<IDWriteFontCollection> {
        let has = |v: &[String]| v.iter().any(|n| n.eq_ignore_ascii_case(family));
        if has(&self.ui_names) {
            return self.ui_fonts.cast().ok();
        }
        if self.system_has(family) {
            return None;
        }
        let docs = self.docs();
        has(&docs.names)
            .then(|| docs.collection.cast().ok())
            .flatten()
    }
    fn system_has(&self, family: &str) -> bool {
        let (mut i, mut ok) = (0, BOOL(0));
        unsafe {
            self.system
                .FindFamilyName(&hs(family), &mut i, &mut ok)
                .is_ok()
                && ok.as_bool()
        }
    }
    pub fn has_font(&self, family: &str) -> bool {
        self.collection_for(family).is_some() || self.system_has(family)
    }
    /// Bundled families first, then the installed ones.
    pub fn families(&self) -> Vec<String> {
        let mut v = self.ui_names.clone();
        v.extend(self.docs().names.iter().cloned());
        v.sort();
        v.dedup();
        let mut sys = Vec::new();
        unsafe {
            for i in 0..self.system.GetFontFamilyCount() {
                if let Ok(n) = self
                    .system
                    .GetFontFamily(i)
                    .and_then(|f| f.GetFamilyNames())
                    .and_then(|n| family_name(&n))
                {
                    if !v.contains(&n) {
                        sys.push(n)
                    }
                }
            }
        }
        sys.sort();
        v.extend(sys);
        v
    }
    fn device(&self) -> Result<Rc<Device>> {
        if let Some(d) = &*self.device.borrow() {
            return Ok(d.clone());
        }
        unsafe {
            let make = |driver| -> Result<ID3D11Device> {
                let mut d3d = None;
                D3D11CreateDevice(
                    None,
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT
                        | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                    Some(&[
                        D3D_FEATURE_LEVEL_11_0,
                        D3D_FEATURE_LEVEL_10_1,
                        D3D_FEATURE_LEVEL_10_0,
                    ]),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )?;
                d3d.ok_or(E_FAIL.into())
            };
            let d3d = if self.software.get() {
                make(D3D_DRIVER_TYPE_WARP)?
            } else {
                make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))?
            };
            let d2d = self.d2d.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            // Keep the GPU cache small. Documents re-upload on demand.
            d2d.SetMaximumTextureMemory(48 << 20);
            let d = Rc::new(Device { d3d, d2d });
            *self.device.borrow_mut() = Some(d.clone());
            self.generation.set(self.generation.get() + 1);
            Ok(d)
        }
    }
    /// Drop the GPU device after loss or a software/hardware switch.
    pub fn reset_device(&self) {
        *self.device.borrow_mut() = None;
    }
    pub fn dxgi_device(&self) -> Result<IDXGIDevice> {
        self.device()?.d3d.cast()
    }
    pub fn d2d_device(&self) -> Result<ID2D1Device> {
        Ok(self.device()?.d2d.clone())
    }
    pub fn wic(&self) -> &IWICImagingFactory {
        &self.wic
    }
    /// Parses SVG path data (M L H V C S Q T A Z, absolute and relative) and caches the geometry.
    pub fn path(&self, d: &str) -> ID2D1PathGeometry {
        if let Some(g) = self.paths.borrow().get(d) {
            return g.clone();
        }
        let g = self
            .build_path(&crate::path::parse(d))
            .expect("path geometry");
        let mut cache = self.paths.borrow_mut();
        if cache.len() > 2000 {
            cache.clear()
        }
        cache.insert(d.to_owned(), g.clone());
        g
    }
    pub fn build_path(&self, segs: &[crate::path::Seg]) -> Result<ID2D1PathGeometry> {
        use crate::path::Seg::*;
        let v = |p: Point| Vector2 { X: p.x, Y: p.y };
        unsafe {
            let g: ID2D1PathGeometry = self.d2d.CreatePathGeometry()?.cast()?;
            let sink = g.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for s in segs {
                match *s {
                    Move(p) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN)
                        }
                        sink.BeginFigure(v(p), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    Line(p) if open => sink.AddLine(v(p)),
                    Cubic(a, b, c) if open => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: v(a),
                        point2: v(b),
                        point3: v(c),
                    }),
                    Close if open => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                    _ => {}
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN)
            }
            sink.Close()?;
            Ok(g)
        }
    }
    fn stroke(&self, dash: Dash, round: bool) -> ID2D1StrokeStyle {
        self.strokes
            .borrow_mut()
            .entry((dash as u8, round as u8))
            .or_insert_with(|| unsafe {
                let cap = if round {
                    D2D1_CAP_STYLE_ROUND
                } else {
                    D2D1_CAP_STYLE_FLAT
                };
                let pattern: Option<&[f32]> = match dash {
                    Dash::Solid => None,
                    Dash::Dash => Some(&[4., 3.]),
                    Dash::Dot => Some(&[1., 2.]),
                    Dash::DashDot => Some(&[4., 3., 1., 3.]),
                    Dash::LongDash => Some(&[8., 3.]),
                };
                self.d2d
                    .cast::<ID2D1Factory>()
                    .unwrap()
                    .CreateStrokeStyle(
                        &D2D1_STROKE_STYLE_PROPERTIES {
                            startCap: cap,
                            endCap: cap,
                            dashCap: D2D1_CAP_STYLE_FLAT,
                            lineJoin: if round {
                                D2D1_LINE_JOIN_ROUND
                            } else {
                                D2D1_LINE_JOIN_MITER
                            },
                            miterLimit: 10.,
                            dashStyle: if pattern.is_some() {
                                D2D1_DASH_STYLE_CUSTOM
                            } else {
                                D2D1_DASH_STYLE_SOLID
                            },
                            dashOffset: 0.,
                        },
                        pattern,
                    )
                    .unwrap()
            })
            .clone()
    }
    /// Renders at the given scale into straight BGRA pixels without a window.
    pub fn render(
        &self,
        w: f32,
        h: f32,
        scale: f32,
        f: impl FnOnce(&Painter),
    ) -> Result<(u32, u32, Vec<u8>)> {
        let (pw, ph) = (
            (w * scale).ceil().clamp(1., 16384.) as u32,
            (h * scale).ceil().clamp(1., 16384.) as u32,
        );
        unsafe {
            let ctx = self
                .device()?
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let size = D2D_SIZE_U {
                width: pw,
                height: ph,
            };
            let props = |o| D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: PREMUL,
                dpiX: 96. * scale,
                dpiY: 96. * scale,
                bitmapOptions: o,
                ..Default::default()
            };
            let target = ctx.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?;
            ctx.SetDpi(96. * scale, 96. * scale);
            ctx.SetTarget(&target);
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let p = Painter::new(ctx.clone(), scale)?;
            ctx.BeginDraw();
            f(&p);
            ctx.EndDraw(None, None)?;
            let read = ctx.CreateBitmap(
                size,
                None,
                0,
                &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
            )?;
            read.CopyFromBitmap(None, &target, None)?;
            let map = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((pw * ph * 4) as usize);
            for y in 0..ph {
                out.extend_from_slice(std::slice::from_raw_parts(
                    map.bits.add((y * map.pitch) as usize),
                    (pw * 4) as usize,
                ))
            }
            read.Unmap()?;
            Ok((pw, ph, out))
        }
    }
    /// Encodes BGRA pixels as PNG or JPEG.
    pub fn encode(&self, w: u32, h: u32, bgra: &[u8], jpeg: bool) -> Result<Vec<u8>> {
        unsafe {
            let stream = CreateStreamOnHGlobal(Default::default(), true)?;
            let enc = self.wic.CreateEncoder(
                if jpeg {
                    &GUID_ContainerFormatJpeg
                } else {
                    &GUID_ContainerFormatPng
                },
                std::ptr::null(),
            )?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut bag) = (None, None);
            enc.CreateNewFrame(&mut frame, &mut bag)?;
            let frame = frame.ok_or(E_FAIL)?;
            frame.Initialize(bag.as_ref())?;
            let src = self.wic.CreateBitmapFromMemory(
                w,
                h,
                &GUID_WICPixelFormat32bppPBGRA,
                w * 4,
                bgra,
            )?;
            let format = if jpeg {
                &GUID_WICPixelFormat24bppBGR
            } else {
                &GUID_WICPixelFormat32bppBGRA
            };
            let conv = WICConvertBitmapSource(format, &src)?;
            frame.SetSize(w, h)?;
            frame.SetPixelFormat(&mut format.clone())?;
            frame.WriteSource(&conv, std::ptr::null())?;
            frame.Commit()?;
            enc.Commit()?;
            read_stream(&stream)
        }
    }
    pub fn render_png(
        &self,
        w: f32,
        h: f32,
        scale: f32,
        f: impl FnOnce(&Painter),
    ) -> Result<Vec<u8>> {
        let (pw, ph, px) = self.render(w, h, scale, f)?;
        self.encode(pw, ph, &px, false)
    }
}
pub(crate) fn read_stream(s: &IStream) -> Result<Vec<u8>> {
    unsafe {
        let mut size = 0;
        s.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut v = vec![0; size as usize];
        let mut n = 0;
        s.Read(v.as_mut_ptr() as _, v.len() as u32, Some(&mut n))
            .ok()?;
        v.truncate(n as usize);
        Ok(v)
    }
}
fn collection(
    dw: &IDWriteFactory5,
    loader: &IDWriteInMemoryFontFileLoader,
    data: &[&'static [u8]],
) -> Result<(IDWriteFontCollection1, Vec<String>)> {
    unsafe {
        let builder = dw.CreateFontSetBuilder()?;
        for f in data {
            let file = loader.CreateInMemoryFontFileReference(
                dw,
                f.as_ptr() as _,
                f.len() as u32,
                // Any owner stops DirectWrite from copying the data, which is static.
                dw,
            )?;
            builder.AddFontFile(&file)?;
        }
        let c = dw.CreateFontCollectionFromFontSet(
            &builder.cast::<IDWriteFontSetBuilder>()?.CreateFontSet()?,
        )?;
        let mut names = Vec::new();
        for i in 0..c.GetFontFamilyCount() {
            names.push(family_name(
                &c.cast::<IDWriteFontCollection>()?
                    .GetFontFamily(i)?
                    .GetFamilyNames()?,
            )?)
        }
        Ok((c, names))
    }
}
const PREMUL: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Dash {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    LongDash,
}
/// Decoded pixels plus a lazily uploaded GPU copy. Cheap to clone. Not Send: decode on the UI
/// thread from bytes, or build from pixels produced by a worker.
#[derive(Clone)]
pub struct Image(Rc<ImageData>);
struct ImageData {
    w: u32,
    h: u32,
    pixels: Vec<u8>,
    gpu: RefCell<Option<(u32, ID2D1Bitmap1)>>,
}
impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Image({}x{})", self.0.w, self.0.h)
    }
}
impl Image {
    /// Premultiplied BGRA rows without padding.
    pub fn from_bgra(w: u32, h: u32, pixels: Vec<u8>) -> Image {
        assert_eq!(pixels.len(), w as usize * h as usize * 4);
        Image(Rc::new(ImageData {
            w,
            h,
            pixels,
            gpu: RefCell::new(None),
        }))
    }
    /// Decodes PNG, JPEG, GIF, BMP, TIFF, WebP and other WIC formats. Larger sides are reduced to `max`.
    pub fn decode(bytes: &[u8], max: u32) -> Option<Image> {
        let g = gfx();
        (|| -> Result<Image> {
            unsafe {
                let stream = g.wic.CreateStream()?;
                stream.InitializeFromMemory(bytes)?;
                let dec = g.wic.CreateDecoderFromStream(
                    &stream,
                    std::ptr::null(),
                    WICDecodeMetadataCacheOnDemand,
                )?;
                let frame: IWICBitmapSource = dec.GetFrame(0)?.cast()?;
                let (mut w, mut h) = (0, 0);
                frame.GetSize(&mut w, &mut h)?;
                if w == 0 || h == 0 || w as u64 * h as u64 > 200_000_000 {
                    return Err(E_FAIL.into());
                }
                let mut src = frame;
                if w.max(h) > max {
                    let k = max as f64 / w.max(h) as f64;
                    w = ((w as f64 * k) as u32).max(1);
                    h = ((h as f64 * k) as u32).max(1);
                    let s = g.wic.CreateBitmapScaler()?;
                    s.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
                    src = s.cast()?;
                }
                let conv = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &src)?;
                let mut px = vec![0; w as usize * h as usize * 4];
                conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
                Ok(Image::from_bgra(w, h, px))
            }
        })()
        .ok()
    }
    pub fn size(&self) -> (f32, f32) {
        (self.0.w as f32, self.0.h as f32)
    }
    pub fn pixels(&self) -> &[u8] {
        &self.0.pixels
    }
    fn upload(&self, p: &Painter) -> Option<ID2D1Bitmap1> {
        let gen = gfx().generation.get();
        let mut g = self.0.gpu.borrow_mut();
        if !g.as_ref().is_some_and(|x| x.0 == gen) {
            *g = unsafe {
                p.ctx
                    .CreateBitmap(
                        D2D_SIZE_U {
                            width: self.0.w,
                            height: self.0.h,
                        },
                        Some(self.0.pixels.as_ptr() as _),
                        self.0.w * 4,
                        &D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: PREMUL,
                            dpiX: 96.,
                            dpiY: 96.,
                            ..Default::default()
                        },
                    )
                    .ok()
                    .map(|b| (gen, b))
            }
        }
        g.as_ref().map(|x| x.1.clone())
    }
}
enum Scope {
    Clip(Rect),
    Layer,
}
/// Draws in device-independent pixels. Coordinates follow the current transform.
pub struct Painter {
    pub ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    scale: f32,
    transform: Cell<Matrix3x2>,
    scopes: RefCell<Vec<(Scope, Matrix3x2)>>,
}
fn rf(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
fn cf(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}
fn v2(p: Point) -> Vector2 {
    Vector2 { X: p.x, Y: p.y }
}
fn identity() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.,
        M12: 0.,
        M21: 0.,
        M22: 1.,
        M31: 0.,
        M32: 0.,
    }
}
/// `a` applied first, then `b`.
pub fn then(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}
pub fn translate(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 {
        M31: x,
        M32: y,
        ..identity()
    }
}
pub fn scale(sx: f32, sy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: sx,
        M22: sy,
        ..identity()
    }
}
/// Clockwise degrees about a point.
pub fn rotate(deg: f32, c: Point) -> Matrix3x2 {
    let (s, k) = deg.to_radians().sin_cos();
    then(
        then(
            translate(-c.x, -c.y),
            Matrix3x2 {
                M11: k,
                M12: s,
                M21: -s,
                M22: k,
                M31: 0.,
                M32: 0.,
            },
        ),
        translate(c.x, c.y),
    )
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Gradient {
    /// (offset 0..1, colour)
    pub stops: Vec<(f32, Color)>,
    /// Direction in clockwise degrees. 0 runs left to right, 90 top to bottom.
    pub angle: f32,
}
impl Painter {
    pub fn new(ctx: ID2D1DeviceContext, scale: f32) -> Result<Painter> {
        let brush = unsafe { ctx.CreateSolidColorBrush(&cf(Color::BLACK), None)? };
        Ok(Painter {
            ctx,
            brush,
            scale,
            transform: Cell::new(identity()),
            scopes: RefCell::default(),
        })
    }
    /// Device pixels per DIP, before transforms.
    pub fn scale(&self) -> f32 {
        self.scale
    }
    fn b(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&cf(c)) };
        &self.brush
    }
    pub fn clear(&self, c: Color) {
        unsafe { self.ctx.Clear(Some(&cf(c))) }
    }
    pub fn fill(&self, r: Rect, c: Color) {
        unsafe { self.ctx.FillRectangle(&rf(r), self.b(c)) }
    }
    pub fn stroke(&self, r: Rect, c: Color, width: f32) {
        unsafe {
            self.ctx
                .DrawRectangle(&rf(r.inset(width / 2., width / 2.)), self.b(c), width, None)
        }
    }
    pub fn round(&self, r: Rect, radius: f32, c: Color) {
        unsafe {
            self.ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rf(r),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.b(c),
            )
        }
    }
    pub fn round_stroke(&self, r: Rect, radius: f32, c: Color, width: f32) {
        self.round_dash(r, radius, c, width, Dash::Solid)
    }
    pub fn round_dash(&self, r: Rect, radius: f32, c: Color, width: f32, dash: Dash) {
        unsafe {
            self.ctx.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rf(r.inset(width / 2., width / 2.)),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.b(c),
                width,
                &gfx().stroke(dash, false),
            )
        }
    }
    pub fn ellipse(&self, r: Rect, c: Color) {
        unsafe {
            self.ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: v2(r.center()),
                    radiusX: r.w / 2.,
                    radiusY: r.h / 2.,
                },
                self.b(c),
            )
        }
    }
    pub fn line(&self, a: Point, b: Point, c: Color, width: f32) {
        self.line_dash(a, b, c, width, Dash::Solid)
    }
    pub fn line_dash(&self, a: Point, b: Point, c: Color, width: f32, dash: Dash) {
        unsafe {
            self.ctx
                .DrawLine(v2(a), v2(b), self.b(c), width, &gfx().stroke(dash, false))
        }
    }
    /// Snaps to device pixels so hairlines stay crisp at every scale factor.
    pub fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }
    /// One device pixel.
    pub fn px(&self) -> f32 {
        1. / self.scale
    }
    pub fn geometry(
        &self,
        g: &ID2D1PathGeometry,
        fill: Option<Color>,
        stroke: Option<(Color, f32, Dash)>,
    ) {
        unsafe {
            if let Some(c) = fill {
                self.ctx.FillGeometry(g, self.b(c), None)
            }
            if let Some((c, w, d)) = stroke {
                self.ctx
                    .DrawGeometry(g, self.b(c), w, &gfx().stroke(d, d == Dash::Solid))
            }
        }
    }
    /// SVG path data in current coordinates.
    pub fn path(&self, d: &str, fill: Option<Color>, stroke: Option<(Color, f32, Dash)>) {
        self.geometry(&gfx().path(d), fill, stroke)
    }
    pub fn fill_gradient(&self, bounds: Rect, g: &Gradient, geometry: Option<&ID2D1PathGeometry>) {
        let stops: Vec<_> = g
            .stops
            .iter()
            .map(|s| D2D1_GRADIENT_STOP {
                position: s.0,
                color: cf(s.1),
            })
            .collect();
        if stops.is_empty() {
            return;
        }
        let (s, k) = g.angle.to_radians().sin_cos();
        let half = (bounds.w * k.abs() + bounds.h * s.abs()) / 2.;
        let c = bounds.center();
        unsafe {
            let rt: ID2D1RenderTarget = self.ctx.cast().unwrap();
            let Ok(brush) = rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|col| {
                    rt.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: v2(pt(c.x - k * half, c.y - s * half)),
                            endPoint: v2(pt(c.x + k * half, c.y + s * half)),
                        },
                        None,
                        &col,
                    )
                })
            else {
                return;
            };
            match geometry {
                Some(g) => self.ctx.FillGeometry(g, &brush, None),
                None => self.ctx.FillRectangle(&rf(bounds), &brush),
            }
        }
    }
    /// 20 x 20 line icon centred in `r`, scaled to `size`.
    pub fn icon(&self, name: &str, r: Rect, size: f32, c: Color) {
        let Ok(i) = crate::icon_data::ICONS.binary_search_by(|x| x.0.cmp(name)) else {
            return;
        };
        let k = size / 20.;
        let o = r.center();
        self.with(
            then(scale(k, k), translate(o.x - size / 2., o.y - size / 2.)),
            |p| {
                for d in crate::icon_data::ICONS[i].1.split('|') {
                    match d.strip_prefix('!') {
                        Some(d) => p.path(d, Some(c), None),
                        None => p.path(d, None, Some((c, 1.6, Dash::Solid))),
                    }
                }
            },
        )
    }
    pub fn image(&self, img: &Image, dest: Rect) {
        self.image_part(img, dest, None, 1.)
    }
    /// `src` is in image pixels.
    pub fn image_part(&self, img: &Image, dest: Rect, src: Option<Rect>, opacity: f32) {
        if let Some(b) = img.upload(self) {
            let src = src.map(rf);
            unsafe {
                self.ctx.DrawBitmap(
                    &b,
                    Some(&rf(dest)),
                    opacity,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    src.as_ref().map(|s| s as _),
                    None,
                )
            }
        }
    }
    /// Soft shadow approximated with stacked rounded rectangles.
    pub fn shadow(&self, r: Rect, radius: f32, blur: f32, c: Color) {
        let n = blur.clamp(4., 24.) as i32;
        for i in 0..n {
            let k = i as f32 / n as f32;
            let d = blur * (1. - k);
            self.round(
                rect(r.x - d, r.y - d + blur * 0.3, r.w + 2. * d, r.h + 2. * d),
                radius + d,
                c.alpha(c.a * 1.6 / n as f32 * k),
            )
        }
    }
    pub fn text(&self, l: &TextLayout, at: Point, default: Color) {
        l.draw(self, at, default)
    }
    pub(crate) fn brush(&self, c: Color) -> &ID2D1SolidColorBrush {
        self.b(c)
    }
    pub fn transform(&self) -> Matrix3x2 {
        self.transform.get()
    }
    fn set_transform(&self, m: Matrix3x2) {
        self.transform.set(m);
        unsafe { self.ctx.SetTransform(&m) }
    }
    /// Runs `f` with `m` applied before the current transform.
    pub fn with<R>(&self, m: Matrix3x2, f: impl FnOnce(&Painter) -> R) -> R {
        let old = self.transform.get();
        self.set_transform(then(m, old));
        let r = f(self);
        self.set_transform(old);
        r
    }
    pub fn clip<R>(&self, r: Rect, f: impl FnOnce(&Painter) -> R) -> R {
        self.push_clip(r);
        let v = f(self);
        self.pop_clip();
        v
    }
    pub fn push_clip(&self, r: Rect) {
        unsafe {
            self.ctx
                .PushAxisAlignedClip(&rf(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        }
        self.scopes
            .borrow_mut()
            .push((Scope::Clip(r), self.transform.get()));
    }
    pub fn pop_clip(&self) {
        self.scopes.borrow_mut().pop();
        unsafe { self.ctx.PopAxisAlignedClip() }
    }
    /// Group opacity, optionally masked by a geometry in current coordinates.
    pub fn group<R>(
        &self,
        opacity: f32,
        mask: Option<&ID2D1PathGeometry>,
        f: impl FnOnce(&Painter) -> R,
    ) -> R {
        unsafe {
            let mut lp = D2D1_LAYER_PARAMETERS1 {
                contentBounds: D2D_RECT_F {
                    left: -1e7,
                    top: -1e7,
                    right: 1e7,
                    bottom: 1e7,
                },
                geometricMask: std::mem::ManuallyDrop::new(mask.and_then(|m| m.cast().ok())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: identity(),
                opacity,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&lp, None);
            std::mem::ManuallyDrop::drop(&mut lp.geometricMask);
            self.scopes
                .borrow_mut()
                .push((Scope::Layer, self.transform.get()));
            let r = f(self);
            self.scopes.borrow_mut().pop();
            self.ctx.PopLayer();
            r
        }
    }
    /// Records `f` untransformed and unclipped. Replay with [`Painter::replay`]. Used for popups.
    pub fn record(&self, f: impl FnOnce()) -> Option<ID2D1CommandList> {
        unsafe {
            let list = self.ctx.CreateCommandList().ok()?;
            let target = self.ctx.GetTarget().ok()?;
            let scopes = std::mem::take(&mut *self.scopes.borrow_mut());
            for s in scopes.iter().rev() {
                match s.0 {
                    Scope::Clip(_) => self.ctx.PopAxisAlignedClip(),
                    Scope::Layer => debug_assert!(false, "popup inside an opacity group"),
                }
            }
            let old = self.transform.get();
            self.ctx.SetTarget(&list);
            self.set_transform(identity());
            f();
            self.ctx.SetTarget(&target);
            let _ = list.Close();
            for s in &scopes {
                if let Scope::Clip(r) = s.0 {
                    self.ctx.SetTransform(&s.1);
                    self.ctx
                        .PushAxisAlignedClip(&rf(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                }
            }
            *self.scopes.borrow_mut() = scopes;
            self.set_transform(old);
            Some(list)
        }
    }
    pub fn replay(&self, list: &ID2D1CommandList) {
        unsafe {
            self.ctx.DrawImage(
                list,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            )
        }
    }
}
/// Flip-model swap chain bound to a window.
pub struct Surface {
    hwnd: HWND,
    generation: u32,
    chain: IDXGISwapChain1,
    ctx: ID2D1DeviceContext,
    size: (u32, u32),
}
impl Surface {
    fn new(hwnd: HWND, size: (u32, u32)) -> Result<Surface> {
        let g = gfx();
        unsafe {
            let dev = g.device()?;
            let dxgi: IDXGIDevice = dev.d3d.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(
                &dev.d3d,
                hwnd,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_NONE,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    ..Default::default()
                },
                None,
                None,
            )?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            let ctx = dev
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Surface {
                hwnd,
                generation: g.generation.get(),
                chain,
                ctx,
                size,
            })
        }
    }
    /// Paints one frame, recreating the device when it was lost.
    pub fn paint(
        slot: &mut Option<Surface>,
        hwnd: HWND,
        size: (u32, u32),
        scale: f32,
        f: impl FnOnce(&Painter),
    ) -> Result<()> {
        let g = gfx();
        let size = (size.0.max(1), size.1.max(1));
        if slot.as_ref().is_some_and(|s| {
            s.generation != g.generation.get() || s.hwnd != hwnd || g.device.borrow().is_none()
        }) {
            *slot = None
        }
        if slot.is_none() {
            *slot = Some(Surface::new(hwnd, size)?);
        }
        let s = slot.as_mut().unwrap();
        let r = s.frame(size, scale, f);
        if r.is_err() {
            *slot = None;
            g.reset_device();
        }
        r
    }
    fn frame(&mut self, size: (u32, u32), scale: f32, f: impl FnOnce(&Painter)) -> Result<()> {
        unsafe {
            if self.size != size {
                self.ctx.SetTarget(None::<&ID2D1Image>);
                self.chain.ResizeBuffers(
                    0,
                    size.0,
                    size.1,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                self.size = size;
            }
            let back: IDXGISurface = self.chain.GetBuffer(0)?;
            let target = self.ctx.CreateBitmapFromDxgiSurface(
                &back,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: 96. * scale,
                    dpiY: 96. * scale,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            self.ctx.SetDpi(96. * scale, 96. * scale);
            self.ctx.SetTarget(&target);
            let p = Painter::new(self.ctx.clone(), scale)?;
            self.ctx.BeginDraw();
            f(&p);
            let r = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(None::<&ID2D1Image>);
            r?;
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}
#[allow(unused)]
pub(crate) const NO_NAME: PCWSTR = PCWSTR::null();
