//! Vector printing through the Direct2D print control.
use crate::{pdf, printer::*, sheet::*};
use std::collections::HashMap;
use warraq_ui::{editor::Pages, gfx::gfx};
use windows::{
    core::{Error, Result as Win, HSTRING},
    Win32::{
        Foundation::{ERROR_CANCELLED, E_ABORT, E_FAIL, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Gdi::*,
            Printing::PrintTicket::*,
        },
        Storage::Xps::Printing::*,
        System::Com::{StructuredStorage::CreateStreamOnHGlobal, *},
        UI::Shell::SHCreateStreamOnFileEx,
    },
};

/// Sends the pages to a printer as vectors. Blocks until Windows has accepted the job. Canceling a
/// dialog the printer driver shows is not an error.
pub fn print(owner: HWND, title: &str, pages: &dyn Pages, o: &PrintOptions) -> Result<(), String> {
    let t = |en: &str, ar: &str| if o.rtl { ar.to_owned() } else { en.to_owned() };
    let printer = if o.printer.is_empty() {
        default_printer().ok_or_else(|| {
            t(
                "No printer is installed. Add one in Windows Settings, or save as PDF.",
                "لا توجد طابعة مثبّتة. أضِف طابعة من إعدادات ويندوز أو احفظ الملف بصيغة PDF.",
            )
        })?
    } else {
        o.printer.clone()
    };
    let caps = capabilities(&printer);
    let sheets = Sheets::new(pages, o, &caps.papers, caps.paper.as_ref());
    if sheets.list.is_empty() {
        return Err(t("There are no pages to print.", "لا توجد صفحات للطباعة."));
    }
    match run(owner, title, &sheets, o, &printer, &caps) {
        Err(e) if e.code() != ERROR_CANCELLED.to_hresult() && e.code() != E_ABORT => Err(format!(
            "{} ({})",
            t(
                "Could not print. Check that the printer is connected and try again.",
                "تعذّرت الطباعة. تأكّد من اتصال الطابعة ثم أعد المحاولة."
            ),
            e.message()
        )),
        _ => Ok(()),
    }
}
/// Sheets in output order. `None` is a blank side that keeps two-sided copies apart.
pub(crate) fn sequence(
    n: usize,
    copies: usize,
    collate: bool,
    two_sided: bool,
) -> Vec<Option<usize>> {
    let side = if two_sided { 2 } else { 1 };
    let pad = |v: &mut Vec<Option<usize>>| {
        while copies > 1 && !v.len().is_multiple_of(side) {
            v.push(None)
        }
    };
    let mut v = vec![];
    if collate {
        for _ in 0..copies {
            v.extend((0..n).map(Some));
            pad(&mut v)
        }
    } else {
        for leaf in (0..n).collect::<Vec<_>>().chunks(side) {
            for _ in 0..copies {
                v.extend(leaf.iter().copied().map(Some));
                pad(&mut v)
            }
        }
    }
    v
}
struct Provider(HPTPROVIDER);
impl Drop for Provider {
    fn drop(&mut self) {
        unsafe {
            let _ = PTCloseProvider(self.0);
        }
    }
}
fn ticket(p: &Provider, d: &DevMode, scope: EPrintTicketScope) -> Win<IStream> {
    unsafe {
        let s = CreateStreamOnHGlobal(Default::default(), true)?;
        PTConvertDevModeToPrintTicket(
            p.0,
            d.size(),
            d.get() as *const _ as *const DEVMODEA,
            scope,
            &s,
        )?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        Ok(s)
    }
}
fn run(
    owner: HWND,
    title: &str,
    sheets: &Sheets,
    o: &PrintOptions,
    printer: &str,
    caps: &Capabilities,
) -> Win<()> {
    let owner = (!owner.is_invalid()).then_some(owner);
    let copies = o.copies.clamp(1, 999);
    // Let the printer repeat pages when it can do so in the requested order.
    let native = copies <= caps.copies && (caps.collate || !o.collate || sheets.list.len() == 1);
    let two_sided = caps.two_sided && o.duplex != Duplex::Off;
    let mut mode = DevMode::load(printer, owner).ok_or_else(Error::from_thread)?;
    {
        let d = mode.set();
        d.dmFields |= DM_COPIES;
        d.Anonymous1.Anonymous1.dmCopies = if native { copies as i16 } else { 1 };
        if caps.collate {
            d.dmFields |= DM_COLLATE;
            d.dmCollate = if o.collate {
                DMCOLLATE_TRUE
            } else {
                DMCOLLATE_FALSE
            };
        }
        if caps.color {
            d.dmFields |= DM_COLOR;
            d.dmColor = if o.color {
                DMCOLOR_COLOR
            } else {
                DMCOLOR_MONOCHROME
            };
        }
        if caps.two_sided {
            d.dmFields |= DM_DUPLEX;
            d.dmDuplex = match o.duplex {
                Duplex::Off => DMDUP_SIMPLEX,
                Duplex::LongEdge => DMDUP_VERTICAL,
                Duplex::ShortEdge => DMDUP_HORIZONTAL,
            };
        }
    }
    let first = &sheets.list[0];
    mode.media(first.paper.as_ref(), first.landscape);
    mode.merge(printer, owner);
    let order = if native {
        (0..sheets.list.len()).map(Some).collect()
    } else {
        sequence(sheets.list.len(), copies as usize, o.collate, two_sided)
    };
    unsafe {
        let name = HSTRING::from(printer);
        let provider = Provider(PTOpenProvider(&name, 1)?);
        let job = ticket(&provider, &mode, kPTJobScope)?;
        let file = match &o.output {
            Some(p) => Some(SHCreateStreamOnFileEx(
                &HSTRING::from(p.as_os_str()),
                (STGM_CREATE | STGM_WRITE).0,
                0x80,
                true,
                None::<&IStream>,
            )?),
            None => None,
        };
        let factory: IPrintDocumentPackageTargetFactory = CoCreateInstance(
            &PrintDocumentPackageTargetFactory,
            None,
            CLSCTX_INPROC_SERVER,
        )?;
        let target = factory.CreateDocumentPackageTargetForPrintJob(
            &name,
            &HSTRING::from(title),
            file.as_ref(),
            &job,
        )?;
        let mut send = || -> Win<()> {
            let control = gfx().d2d_device()?.CreatePrintControl(
                gfx().wic(),
                &target,
                Some(&D2D1_PRINT_CONTROL_PROPERTIES {
                    fontSubset: D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT,
                    // Only shadows and similar effects are rasterised.
                    rasterDPI: 300.,
                    colorSpace: D2D1_COLOR_SPACE_SRGB,
                }),
            )?;
            let ctx = pdf::context()?;
            let mut tickets: HashMap<(i16, bool), IStream> = HashMap::new();
            for s in &order {
                let sheet = &sheets.list[s.unwrap_or(0)];
                let key = (sheet.paper.as_ref().map_or(0, |p| p.id), sheet.landscape);
                let page = match tickets.get(&key) {
                    Some(t) => t.clone(),
                    None => {
                        mode.media(sheet.paper.as_ref(), sheet.landscape);
                        let t = ticket(&provider, &mode, kPTPageScope)?;
                        tickets.insert(key, t.clone());
                        t
                    }
                };
                page.Seek(0, STREAM_SEEK_SET, None)?;
                let list = pdf::record(
                    &ctx,
                    if s.is_some() { sheets } else { &Blank },
                    s.unwrap_or(0),
                )?;
                control.AddPage(
                    &list,
                    D2D_SIZE_F {
                        width: sheet.w,
                        height: sheet.h,
                    },
                    &page,
                    None,
                    None,
                )?;
            }
            control.Close()
        };
        let r = send();
        if r.is_err() {
            let _ = target.Cancel();
        }
        if let Some(f) = file {
            f.Commit(STGC_DEFAULT)?;
        }
        r.map_err(|e| if e.code().is_ok() { E_FAIL.into() } else { e })
    }
}
struct Blank;
impl Pages for Blank {
    fn count(&self) -> usize {
        1
    }
    fn size(&self, _: usize) -> (f32, f32) {
        (1., 1.)
    }
    fn paint(&self, _: usize, _: &warraq_ui::gfx::Painter) {}
}
#[test]
fn copies() {
    let s = |n, c, k, d| {
        sequence(n, c, k, d)
            .iter()
            .map(|x| x.map_or("_".into(), |x| x.to_string()))
            .collect::<String>()
    };
    assert_eq!(s(3, 2, true, false), "012012");
    assert_eq!(s(3, 2, false, false), "001122");
    assert_eq!(s(3, 2, true, true), "012_012_");
    assert_eq!(s(3, 2, false, true), "01012_2_");
    assert_eq!(s(3, 1, true, true), "012");
}
