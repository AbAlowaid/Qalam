//! On-demand rasterisation on a background MTA. The UI only receives owned,
//! top-down BGRA pixels suitable for a 32-bit BI_RGB DIB with negative height.
use std::path::Path;
use windows::{
    core::HSTRING,
    Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode,
    },
    Storage::{StorageFile, Streams::InMemoryRandomAccessStream},
    Win32::Foundation::{E_FAIL, E_INVALIDARG, E_OUTOFMEMORY},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

pub struct Pdf {
    document: PdfDocument,
    pages: usize,
}

pub struct Bitmap {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Only constructed after a successful RoInitialize, and held
        // in thread-local storage so this executes on that very same thread.
        unsafe { RoUninitialize() }
    }
}

fn initialize() -> Result<(), String> {
    thread_local! {
        // SAFETY: Every successful initialization gets a matching drop.
        static MTA: Result<Apartment,String> = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map(|()| Apartment).map_err(|e| e.to_string());
    }
    MTA.with(|result| result.as_ref().map(|_| ()).map_err(Clone::clone))
}

pub fn open(path: &Path) -> Result<Pdf, String> {
    initialize()?;
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
        .and_then(|op| op.join())
        .map_err(|e| e.to_string())?;
    let document = PdfDocument::LoadFromFileAsync(&file)
        .and_then(|op| op.join())
        .map_err(|e| e.to_string())?;
    let pages = document.PageCount().map_err(|e| e.to_string())? as usize;
    let pdf = Pdf { document, pages };
    if pdf.is_empty() {
        return Err("empty".into());
    }
    Ok(pdf)
}

impl Pdf {
    pub fn is_empty(&self) -> bool {
        self.pages == 0
    }

    pub fn len(&self) -> usize {
        self.pages
    }

    pub fn render(&self, index: usize, width: u32) -> Result<Bitmap, String> {
        if index >= self.pages || !(1..=8192).contains(&width) {
            return Err("range".into());
        }
        initialize()?;
        let page = self
            .document
            .GetPage(index as u32)
            .map_err(|e| e.to_string())?;
        let result = rasterize(&page, width).map_err(|e| e.to_string());
        let _ = page.Close();
        result
    }
}

fn rasterize(page: &PdfPage, width: u32) -> windows::core::Result<Bitmap> {
    let size = page.Size()?;
    let scaled = f64::from(width) * f64::from(size.Height) / f64::from(size.Width);
    // Bound the output even for PDFs with extreme aspect ratios or page boxes.
    if size.Width <= 0.0 || !(0.0..=16384.0).contains(&scaled) || scaled == 0.0 {
        return Err(windows::core::Error::from_hresult(E_INVALIDARG));
    }
    let height = (scaled.round() as u32).max(1);
    let count = width * height;
    if count > 16_777_216 {
        return Err(windows::core::Error::from_hresult(E_OUTOFMEMORY));
    }
    let stream = InMemoryRandomAccessStream::new()?;
    let opts = PdfPageRenderOptions::new()?;
    opts.SetDestinationWidth(width)?;
    opts.SetDestinationHeight(height)?;
    opts.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;

    page.RenderWithOptionsToStreamAsync(&stream, &opts)?
        .join()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    if u64::from(decoder.PixelWidth()?) * u64::from(decoder.PixelHeight()?) > 16_777_216 {
        return Err(windows::core::Error::from_hresult(E_FAIL));
    }
    // Some Windows builds render at a minimum resolution regardless of
    // DestinationWidth. Request the exact UI dimensions from the decoder.
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(width)?;
    transform.SetScaledHeight(height)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    if pixels.len() != count as usize * 4 {
        return Err(windows::core::Error::from_hresult(E_FAIL));
    }
    Ok(Bitmap {
        width: width as i32,
        height: height as i32,
        pixels: pixels.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_field_notes() {
        let path = Path::new(file!())
            .parent()
            .unwrap()
            .join("../../assets/field-notes.pdf");
        let pdf = open(&path).unwrap();
        assert!(!pdf.is_empty());
        assert!(pdf.render(pdf.len(), 600).is_err());
        assert!(pdf.render(0, u32::MAX).is_err());
        for width in [320, 960] {
            let image = pdf.render(0, width).unwrap();
            assert_eq!(image.width, width as i32);
            assert!(image.height > 0);
            assert_eq!(
                image.pixels.len(),
                (image.width * image.height * 4) as usize
            );
            assert!(image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3] != image.pixels[..3]));
        }
    }
}
