//! Page pictures from Windows.Data.Pdf on one background thread, with a bounded cache.
//! The view rewrites the wish list every frame, so work that scrolled away is never started.
use crate::read::Source;
use crate::write;
use std::thread::JoinHandle;
use std::{
    collections::HashMap,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc, Condvar, Mutex,
    },
    time::Instant,
};
use warraq_ui::{gfx::Image, theme::*};
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Foundation::Rect as WinRect,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode,
    },
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Foundation::E_FAIL,
        System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
    },
};

/// Cache limit in bytes.
pub const CACHE: usize = 96 << 20;
const TILE: u32 = 1024;
/// Pages up to this many pixels are drawn in one piece.
const WHOLE: u64 = 3_000_000;

pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}
fn load(bytes: &[u8]) -> windows::core::Result<PdfDocument> {
    let s = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&s)?;
    w.WriteBytes(bytes)?;
    w.StoreAsync()?.join()?;
    w.FlushAsync()?.join()?;
    w.DetachStream()?;
    s.Seek(0)?;
    PdfDocument::LoadFromStreamAsync(&s)?.join()
}
/// Draws part of a page. `k` is pixels per point; `part` is in output pixels.
fn draw(
    doc: &PdfDocument,
    page: u32,
    size: (f32, f32),
    k: f32,
    part: (u32, u32, u32, u32),
) -> windows::core::Result<Bitmap> {
    let page = doc.GetPage(page)?;
    let real = page.Size()?;
    let (x, y, w, h) = part;
    let (kx, ky) = (real.Width / (size.0 * k), real.Height / (size.1 * k));
    let o = PdfPageRenderOptions::new()?;
    o.SetSourceRect(WinRect {
        X: x as f32 * kx,
        Y: y as f32 * ky,
        Width: w as f32 * kx,
        Height: h as f32 * ky,
    })?;
    o.SetDestinationWidth(w)?;
    o.SetDestinationHeight(h)?;
    o.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
    let s = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&s, &o)?.join()?;
    let _ = page.Close();
    s.Seek(0)?;
    let d = BitmapDecoder::CreateAsync(&s)?.join()?;
    // Some Windows versions ignore small sizes, so ask the decoder for the exact one.
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(w)?;
    t.SetScaledHeight(h)?;
    let px = d
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    if px.len() != w as usize * h as usize * 4 {
        return Err(E_FAIL.into());
    }
    let mut px = px.to_vec();
    for p in px.as_chunks_mut::<4>().0 {
        p[3] = 255
    }
    Ok(Bitmap { w, h, px })
}
fn mta() {
    // Fails only when the thread already has an apartment, which is fine for these calls.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
}
/// Pixel size of a page at `k` pixels per point, kept within limits.
pub fn pixels(size: (f32, f32), k: f32) -> (u32, u32) {
    let f = |v: f32| (v * k).round().clamp(1., 60_000.) as u32;
    (f(size.0), f(size.1))
}
/// Renders pages of a finished file, for export, redaction and printing. Blocks.
pub fn render_file(
    bytes: Arc<Vec<u8>>,
    pages: Vec<(usize, (f32, f32))>,
    k: f32,
) -> Result<Vec<Bitmap>, String> {
    std::thread::spawn(move || {
        mta();
        let doc = load(&bytes).map_err(|e| e.message())?;
        pages
            .into_iter()
            .map(|(i, size)| {
                let k = k.min((40e6 / (size.0 * size.1).max(1.)).sqrt());
                let (w, h) = pixels(size, k);
                draw(&doc, i as u32, size, k, (0, 0, w, h)).map_err(|e| e.message())
            })
            .collect()
    })
    .join()
    .map_err(|_| "render".to_owned())?
}
type Wanted = (usize, (f32, f32), f32, Sender<Option<Bitmap>>);
/// Renders single pages of one finished file, for printing. The file stays loaded in between.
pub struct Sheets(Option<Sender<Wanted>>, Option<JoinHandle<()>>);
impl Sheets {
    pub fn new(bytes: Vec<u8>) -> Sheets {
        let (tx, rx) = channel::<Wanted>();
        let worker = std::thread::spawn(move || {
            mta();
            let doc = load(&bytes).ok();
            for (i, size, k, out) in rx {
                let k = k.min((40e6 / (size.0 * size.1).max(1.)).sqrt());
                let (w, h) = pixels(size, k);
                let b = doc
                    .as_ref()
                    .and_then(|d| draw(d, i as u32, size, k, (0, 0, w, h)).ok());
                let _ = out.send(b);
            }
        });
        Sheets(Some(tx), Some(worker))
    }
    pub fn page(&self, i: usize, size: (f32, f32), k: f32) -> Option<Bitmap> {
        let (tx, rx) = channel();
        self.0.as_ref()?.send((i, size, k, tx)).ok()?;
        rx.recv().ok()?
    }
}
impl Drop for Sheets {
    fn drop(&mut self) {
        self.0 = None;
        if let Some(w) = self.1.take() {
            let _ = w.join();
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    /// Identifies the page content, including edits that change the raster.
    page: u64,
    /// Pixels per point, times 1000.
    k: u32,
    tile: (u32, u32),
}
struct Job {
    key: Key,
    src: Arc<Source>,
    index: usize,
    edit: Option<Arc<write::PageEdit>>,
    part: (u32, u32, u32, u32),
}
type Shared = Arc<(Mutex<(Vec<Job>, bool)>, Condvar)>;
struct Tile {
    img: Image,
    bytes: usize,
    used: u64,
}
pub struct Raster {
    shared: Shared,
    worker: Option<JoinHandle<()>>,
    results: Receiver<(Key, Option<Bitmap>)>,
    tiles: HashMap<Key, Tile>,
    failed: HashMap<Key, u32>,
    wish: Vec<Job>,
    bytes: usize,
    frame: u64,
    /// Time from asking to having everything on screen, for tests.
    pub since: Option<Instant>,
}
impl Drop for Raster {
    fn drop(&mut self) {
        if let Ok(mut q) = self.shared.0.lock() {
            q.1 = true;
            q.0.clear()
        }
        self.shared.1.notify_all();
        // Windows aborts a process that ends while its PDF renderer is still running. This waits
        // for one tile at most.
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
fn work(shared: Shared, out: Sender<(Key, Option<Bitmap>)>) {
    mta();
    let mut docs: Vec<(u64, Option<PdfDocument>)> = vec![];
    loop {
        let job = {
            let Ok(mut q) = shared.0.lock() else { return };
            loop {
                if q.1 {
                    return;
                }
                if !q.0.is_empty() {
                    break q.0.remove(0);
                }
                q = match shared.1.wait(q) {
                    Ok(q) => q,
                    Err(_) => return,
                }
            }
        };
        // Edited pages come from a small one-page file built on the fly.
        let id = if job.edit.is_some() {
            job.key.page
        } else {
            job.src.uid << 32
        };
        let doc = match docs.iter().position(|d| d.0 == id) {
            Some(i) => {
                let d = docs.remove(i);
                docs.push(d);
                docs.last().unwrap().1.clone()
            }
            None => {
                let d = match &job.edit {
                    Some(e) => write::page_file(&job.src, job.index, e)
                        .ok()
                        .and_then(|b| load(&b).ok()),
                    None => load(&job.src.bytes).ok(),
                };
                if docs.len() > 7 {
                    docs.remove(0);
                }
                docs.push((id, d.clone()));
                d
            }
        };
        let p = &job.src.pages[job.index];
        let index = if job.edit.is_some() { 0 } else { job.index };
        let r = doc.and_then(|d| {
            draw(
                &d,
                index as u32,
                (p.w, p.h),
                job.key.k as f32 / 1000.,
                job.part,
            )
            .ok()
        });
        if out.send((job.key, r)).is_err() {
            return;
        }
    }
}
impl Default for Raster {
    fn default() -> Self {
        let shared: Shared = Default::default();
        let (tx, results) = channel();
        let s = shared.clone();
        let worker = Some(std::thread::spawn(move || work(s, tx)));
        Raster {
            shared,
            worker,
            results,
            tiles: HashMap::new(),
            failed: HashMap::new(),
            wish: vec![],
            bytes: 0,
            frame: 0,
            since: None,
        }
    }
}
/// One raster piece and where it goes on the page, in base space.
pub struct Piece {
    pub img: Image,
    pub at: Rect,
}
impl Raster {
    pub fn begin(&mut self) {
        self.frame += 1;
        self.wish.clear();
        while let Ok((key, b)) = self.results.try_recv() {
            match b {
                Some(b) => {
                    let bytes = b.px.len();
                    self.bytes += bytes;
                    let old = self.tiles.insert(
                        key,
                        Tile {
                            img: Image::from_bgra(b.w, b.h, b.px),
                            bytes,
                            used: self.frame,
                        },
                    );
                    if let Some(o) = old {
                        self.bytes -= o.bytes
                    }
                }
                None => *self.failed.entry(key).or_default() += 1,
            }
        }
    }
    /// Hands the remaining wishes to the worker. Returns true while something is on its way.
    pub fn end(&mut self) -> bool {
        let busy = !self.wish.is_empty();
        if busy && self.since.is_none() {
            self.since = Some(Instant::now())
        }
        if !busy {
            self.since = None
        }
        if let Ok(mut q) = self.shared.0.lock() {
            q.0 = std::mem::take(&mut self.wish)
        }
        self.shared.1.notify_one();
        while self.bytes > CACHE {
            let Some(k) = self
                .tiles
                .iter()
                .filter(|t| t.1.used < self.frame)
                .min_by_key(|t| t.1.used)
                .map(|t| t.0.clone())
            else {
                break;
            };
            if let Some(t) = self.tiles.remove(&k) {
                self.bytes -= t.bytes
            }
        }
        busy
    }
    #[cfg(test)]
    pub fn used(&self) -> usize {
        self.bytes
    }
    pub fn clear(&mut self) {
        self.tiles.clear();
        self.failed.clear();
        self.bytes = 0
    }
    pub fn failed(&self, page: u64) -> bool {
        self.failed.iter().any(|f| f.0.page == page && *f.1 > 1)
    }
    /// Pieces that show the `visible` part of a page (base space) at `k` pixels per point.
    /// Falls back to other sizes until the exact ones arrive. `ask` is false while zooming.
    pub fn page(
        &mut self,
        src: &Arc<Source>,
        index: usize,
        edit: Option<(u64, Arc<write::PageEdit>)>,
        k: f32,
        visible: Rect,
        ask: bool,
    ) -> Vec<Piece> {
        let p = &src.pages[index];
        let size = (p.w, p.h);
        let plain = src.uid << 32 | index as u64;
        let (id, edit) = match edit {
            Some((h, e)) => (h, Some(e)),
            None => (plain, None),
        };
        let k = k.clamp(0.02, 40.);
        let ki = (k * 1000.).round().max(1.) as u32;
        let k = ki as f32 / 1000.;
        let (pw, ph) = pixels(size, k);
        let whole = pw as u64 * ph as u64 <= WHOLE;
        let step = if whole { u32::MAX } else { TILE };
        let (tw, th) = (step.min(pw), step.min(ph));
        let (mut sharp, mut missing) = (vec![], false);
        let v = visible.intersect(&rect(0., 0., size.0, size.1));
        if v.w > 0. && v.h > 0. {
            let range = |a: f32, b: f32, t: u32, max: u32| {
                let last = (max - 1) / t;
                ((a * k) as u32 / t).min(last)..=((b * k) as u32 / t).min(last)
            };
            for ty in range(v.y, v.bottom(), th, ph) {
                for tx in range(v.x, v.right(), tw, pw) {
                    let (x, y) = (tx * tw, ty * th);
                    let part = (x, y, tw.min(pw - x), th.min(ph - y));
                    let key = Key {
                        page: id,
                        k: ki,
                        tile: (tx, ty),
                    };
                    if let Some(t) = self.tiles.get_mut(&key) {
                        t.used = self.frame;
                        sharp.push(Piece {
                            img: t.img.clone(),
                            at: rect(
                                x as f32 / pw as f32 * size.0,
                                y as f32 / ph as f32 * size.1,
                                part.2 as f32 / pw as f32 * size.0,
                                part.3 as f32 / ph as f32 * size.1,
                            ),
                        })
                    } else {
                        missing = true;
                        if ask && self.failed.get(&key).is_none_or(|n| *n < 2) {
                            self.wish.push(Job {
                                key,
                                src: src.clone(),
                                index,
                                edit: edit.clone(),
                                part,
                            })
                        }
                    }
                }
            }
        }
        if !missing {
            return sharp;
        }
        // Anything we have for this page, coarse to fine, then an older version of the page.
        let mut out = vec![];
        for id in [plain, id] {
            let mut near: Vec<(u32, (u32, u32))> = self
                .tiles
                .keys()
                .filter(|q| q.page == id && q.k != ki)
                .map(|q| (q.k, q.tile))
                .collect();
            near.sort_unstable();
            for (qk, tile) in near {
                let key = Key {
                    page: id,
                    k: qk,
                    tile,
                };
                let (qw, qh) = pixels(size, qk as f32 / 1000.);
                let one = qw as u64 * qh as u64 <= WHOLE;
                let (x, y) = if one {
                    (0, 0)
                } else {
                    (tile.0 * TILE.min(qw), tile.1 * TILE.min(qh))
                };
                if let Some(t) = self.tiles.get_mut(&key) {
                    t.used = self.frame;
                    let (w, h) = t.img.size();
                    out.push(Piece {
                        img: t.img.clone(),
                        at: rect(
                            x as f32 / qw as f32 * size.0,
                            y as f32 / qh as f32 * size.1,
                            w / qw as f32 * size.0,
                            h / qh as f32 * size.1,
                        ),
                    })
                }
            }
        }
        out.extend(sharp);
        out
    }
    /// Most common colour around an area, from whatever is cached. Used for covers.
    pub fn background(&self, page: u64, size: (f32, f32), r: Rect) -> Option<Color> {
        let (key, t) = self
            .tiles
            .iter()
            .filter(|t| {
                let (w, h) = pixels(size, t.0.k as f32 / 1000.);
                t.0.page == page && w as u64 * h as u64 <= WHOLE
            })
            .max_by_key(|t| t.0.k)?;
        let k = key.k as f32 / 1000.;
        let (w, h) = t.img.size();
        let mut n: HashMap<u32, (u32, u32)> = HashMap::new();
        let q = rect(
            (r.x - 2.) * k,
            (r.y - 2.) * k,
            (r.w + 4.) * k,
            (r.h + 4.) * k,
        )
        .intersect(&rect(0., 0., w - 1., h - 1.));
        let px = t.img.pixels();
        let (sx, sy) = ((q.w / 60.).max(1.), (q.h / 24.).max(1.));
        let mut y = q.y;
        while y <= q.bottom() {
            let mut x = q.x;
            while x <= q.right() {
                let i = (y as usize * w as usize + x as usize) * 4;
                if let Some(c) = px.get(i..i + 3) {
                    let v = (c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32;
                    let e = n.entry(v & 0xf8f8f8).or_insert((0, v));
                    e.0 += 1
                }
                x += sx
            }
            y += sy
        }
        n.values().max_by_key(|v| v.0).map(|v| rgb(v.1))
    }
}
