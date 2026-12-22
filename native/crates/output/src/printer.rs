//! Installed printers, their capabilities and driver settings.
use crate::sheet::*;
use windows::Win32::Foundation::{HWND, POINT};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Graphics::{Gdi::*, Printing::*},
        Storage::Xps::*,
    },
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capabilities {
    pub papers: Vec<Paper>,
    /// Paper, colour and sides currently chosen in Windows for this printer.
    pub paper: Option<Paper>,
    pub color: bool,
    pub two_sided: bool,
    pub collate: bool,
    /// Copies the printer makes by itself. More are sent as repeated pages.
    pub copies: u16,
    pub default_color: bool,
    pub default_duplex: Duplex,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Printer {
    pub name: String,
    pub is_default: bool,
}
pub fn default_printer() -> Option<String> {
    let mut n = 0;
    unsafe {
        let _ = GetDefaultPrinterW(None, &mut n);
        if n == 0 || n > 4096 {
            return None;
        }
        let mut b = vec![0u16; n as usize];
        GetDefaultPrinterW(Some(PWSTR(b.as_mut_ptr())), &mut n)
            .as_bool()
            .then(|| utf16(&b))
    }
}
/// Local and connected printers, the default first. May wait for the print spooler.
pub fn printers() -> Vec<Printer> {
    let default = default_printer();
    let mut v = vec![];
    unsafe {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut need, mut count) = (0, 0);
        let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut need, &mut count);
        if need == 0 {
            return v;
        }
        // u64 storage keeps the structures aligned.
        let mut buf = vec![0u64; (need as usize).div_ceil(8) + 1];
        let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, need as usize);
        if EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes), &mut need, &mut count).is_err() {
            return v;
        }
        let list =
            std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, count as usize);
        for p in list {
            if let Ok(name) = p.pPrinterName.to_string() {
                let is_default = default.as_ref() == Some(&name);
                v.push(Printer { name, is_default })
            }
        }
    }
    v.sort_by_key(|p| (!p.is_default, p.name.to_lowercase()));
    v
}
fn utf16(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
/// Driver settings, including the private part that follows the public structure.
pub struct DevMode(Vec<u64>);
impl DevMode {
    pub fn load(printer: &str, owner: Option<HWND>) -> Option<DevMode> {
        let name = HSTRING::from(printer);
        unsafe {
            let mut h = PRINTER_HANDLE::default();
            OpenPrinterW(&name, &mut h, None).ok()?;
            let r = (|| {
                let n = DocumentPropertiesW(owner, h, &name, None, None, 0);
                if n < size_of::<DEVMODEW>() as i32 {
                    return None;
                }
                let mut d = DevMode(vec![0; (n as usize).div_ceil(8) + 1]);
                (DocumentPropertiesW(owner, h, &name, Some(d.raw()), None, DM_OUT_BUFFER.0) >= 0)
                    .then_some(d)
            })();
            let _ = ClosePrinter(h);
            r
        }
    }
    pub fn raw(&mut self) -> *mut DEVMODEW {
        self.0.as_mut_ptr() as _
    }
    pub fn get(&self) -> &DEVMODEW {
        // SAFETY: `load` allocates at least one aligned structure that the driver filled.
        unsafe { &*(self.0.as_ptr() as *const DEVMODEW) }
    }
    pub fn set(&mut self) -> &mut DEVMODEW {
        unsafe { &mut *self.raw() }
    }
    /// Public and private bytes, never more than were allocated.
    pub fn size(&self) -> u32 {
        let d = self.get();
        (d.dmSize as u32 + d.dmDriverExtra as u32).min(self.0.len() as u32 * 8)
    }
    /// Lets the driver check and complete changed settings.
    pub fn merge(&mut self, printer: &str, owner: Option<HWND>) {
        let name = HSTRING::from(printer);
        unsafe {
            let mut h = PRINTER_HANDLE::default();
            if OpenPrinterW(&name, &mut h, None).is_ok() {
                let p = self.raw();
                DocumentPropertiesW(
                    owner,
                    h,
                    &name,
                    Some(p),
                    Some(p),
                    DM_IN_BUFFER.0 | DM_OUT_BUFFER.0,
                );
                let _ = ClosePrinter(h);
            }
        }
    }
    pub fn media(&mut self, paper: Option<&Paper>, landscape: bool) {
        let d = self.set();
        d.dmFields |= DM_ORIENTATION;
        d.Anonymous1.Anonymous1.dmOrientation = if landscape { 2 } else { 1 };
        if let Some(p) = paper {
            if p.id > 0 {
                d.Anonymous1.Anonymous1.dmPaperSize = p.id;
                d.dmFields |= DM_PAPERSIZE;
                d.dmFields &= !(DM_PAPERLENGTH | DM_PAPERWIDTH);
            }
        }
    }
}
pub fn capabilities(printer: &str) -> Capabilities {
    let name = HSTRING::from(printer);
    let ask = |what| unsafe { DeviceCapabilitiesW(&name, PCWSTR::null(), what, None, None) };
    // DeviceCapabilities never learns the buffer size, so ask for the count first and allow slack
    // in case the driver changes between the calls.
    fn fill<T: Clone>(
        name: &HSTRING,
        what: PRINTER_DEVICE_CAPABILITIES,
        n: usize,
        zero: T,
    ) -> Vec<T> {
        let mut v = vec![zero; n + 64];
        let got = unsafe {
            DeviceCapabilitiesW(
                name,
                PCWSTR::null(),
                what,
                Some(PWSTR(v.as_mut_ptr() as _)),
                None,
            )
        };
        v.truncate(got.max(0) as usize);
        v
    }
    let mut c = Capabilities {
        color: ask(DC_COLORDEVICE) == 1,
        two_sided: ask(DC_DUPLEX) == 1,
        collate: ask(DC_COLLATE) == 1,
        copies: ask(DC_COPIES).clamp(1, 9999) as u16,
        ..Default::default()
    };
    let n = ask(DC_PAPERS).clamp(0, 2000) as usize;
    if n > 0 {
        let ids = fill(&name, DC_PAPERS, n, 0u16);
        let names = fill(&name, DC_PAPERNAMES, n, [0u16; 64]);
        let sizes = fill(&name, DC_PAPERSIZE, n, POINT::default());
        for ((id, name), s) in ids.iter().zip(&names).zip(&sizes) {
            // Tenths of a millimetre.
            let (w, h) = (s.x as f32 / 254. * 96., s.y as f32 / 254. * 96.);
            if w > 20. && h > 20. {
                c.papers.push(Paper {
                    id: *id as i16,
                    name: utf16(name),
                    w,
                    h,
                    margin: [0.; 4],
                })
            }
        }
    }
    if let Some(d) = DevMode::load(printer, None) {
        let m = d.get();
        c.default_color = c.color && m.dmColor == DMCOLOR_COLOR;
        c.default_duplex = match m.dmDuplex {
            DMDUP_VERTICAL if c.two_sided => Duplex::LongEdge,
            DMDUP_HORIZONTAL if c.two_sided => Duplex::ShortEdge,
            _ => Duplex::Off,
        };
        let margin = margins(&name, &d);
        c.papers.iter_mut().for_each(|p| p.margin = margin);
        let id = unsafe { m.Anonymous1.Anonymous1.dmPaperSize };
        c.paper = c.papers.iter().find(|p| p.id == id).cloned();
    }
    if c.paper.is_none() {
        c.paper = c
            .papers
            .iter()
            .find(|p| p.id == 9)
            .or(c.papers.first())
            .cloned()
    }
    c
}
/// Unprintable edges of the default sheet, portrait. Hardware margins rarely differ by size.
fn margins(name: &HSTRING, d: &DevMode) -> [f32; 4] {
    unsafe {
        let dc = CreateICW(PCWSTR::null(), name, PCWSTR::null(), Some(d.get()));
        if dc.is_invalid() {
            return [0.; 4];
        }
        let g = |i| GetDeviceCaps(Some(dc), i) as f32;
        let (kx, ky) = (96. / g(LOGPIXELSX).max(1.), 96. / g(LOGPIXELSY).max(1.));
        let (l, t) = (g(PHYSICALOFFSETX) * kx, g(PHYSICALOFFSETY) * ky);
        let r = g(PHYSICALWIDTH) * kx - g(HORZRES) * kx - l;
        let b = g(PHYSICALHEIGHT) * ky - g(VERTRES) * ky - t;
        let _ = DeleteDC(dc);
        let m = if d.get().Anonymous1.Anonymous1.dmOrientation == 2 {
            [b, l, t, r]
        } else {
            [l, t, r, b]
        };
        // Ignore nonsense from broken drivers.
        m.map(|v| if (0.0..150.).contains(&v) { v } else { 0. })
    }
}
