//! Bitmaps: read back from Direct2D, deduplicated by content, stored as JPEG or predicted Flate.
use super::writer::{deflate, Writer};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};
use warraq_ui::gfx::gfx;
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::{E_FAIL, E_NOTIMPL},
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::*,
        },
    },
};

/// GPU bitmaps kept alive so their address identifies them. Released beyond this many pixels.
const HELD: u64 = 16 << 20;
#[derive(Default)]
pub struct Images {
    seen: HashMap<usize, (ID2D1Bitmap, u32)>,
    held: u64,
    by_content: HashMap<(u32, u32, u64, u64), u32>,
}
impl Images {
    pub fn add(
        &mut self,
        ctx: &ID2D1DeviceContext,
        b: &ID2D1Bitmap,
        gray: bool,
        w: &mut Writer,
    ) -> Result<u32> {
        let key = b.as_raw() as usize;
        if let Some(x) = self.seen.get(&key) {
            return Ok(x.1);
        }
        let (pw, ph, px) = read(ctx, b)?;
        let id = self.pixels(pw, ph, px, gray, w);
        self.held += pw as u64 * ph as u64;
        if self.held > HELD {
            self.seen.clear();
            self.held = pw as u64 * ph as u64;
        }
        self.seen.insert(key, (b.clone(), id));
        Ok(id)
    }
    /// Premultiplied BGRA.
    pub fn pixels(&mut self, pw: u32, ph: u32, mut px: Vec<u8>, gray: bool, w: &mut Writer) -> u32 {
        let hash = |salt: u8| {
            let mut h = DefaultHasher::new();
            salt.hash(&mut h);
            px.hash(&mut h);
            h.finish()
        };
        let key = (pw, ph, hash(1), hash(2));
        if let Some(id) = self.by_content.get(&key) {
            return *id;
        }
        let mut alpha = vec![];
        if px.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
            alpha.reserve(px.len() / 4);
            for p in px.as_chunks_mut::<4>().0 {
                alpha.push(p[3]);
                if p[3] != 255 && p[3] != 0 {
                    let a = p[3] as u32;
                    for c in &mut p[..3] {
                        *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8
                    }
                }
                p[3] = 255;
            }
        }
        if gray {
            for p in px.as_chunks_mut::<4>().0 {
                let y = (p[0] as u32 * 7 + p[1] as u32 * 72 + p[2] as u32 * 21) / 100;
                p[..3].fill(y as u8)
            }
        }
        let mask = if alpha.is_empty() {
            String::new()
        } else {
            let id = w.alloc();
            let data = predicted(&alpha, pw as usize, 1);
            w.encoded(id, &format!("{}/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/FlateDecode/DecodeParms<</Predictor 15/Colors 1/Columns {pw}>>", head(pw, ph)), &data);
            format!("/SMask {id} 0 R")
        };
        let id = w.alloc();
        let mono = px
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2]);
        let jpeg = (pw * ph >= 128 * 128 && photo(&px, pw as usize))
            .then(|| gfx().encode(pw, ph, &px, true).ok())
            .flatten();
        if let Some(j) = jpeg {
            w.encoded(
                id,
                &format!(
                    "{}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode{mask}",
                    head(pw, ph)
                ),
                &j,
            )
        } else {
            let n = if mono { 1 } else { 3 };
            let data = predicted(&planar(&px, n), pw as usize, n);
            w.encoded(id, &format!("{}/ColorSpace/{}/BitsPerComponent 8/Filter/FlateDecode/DecodeParms<</Predictor 15/Colors {n}/Columns {pw}>>{mask}", head(pw, ph), if mono { "DeviceGray" } else { "DeviceRGB" }), &data)
        }
        self.by_content.insert(key, id);
        id
    }
}
fn head(w: u32, h: u32) -> String {
    format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/Interpolate true")
}
fn planar(px: &[u8], n: usize) -> Vec<u8> {
    let mut o = Vec::with_capacity(px.len() / 4 * n);
    for p in px.as_chunks::<4>().0 {
        if n == 1 {
            o.push(p[0])
        } else {
            o.extend([p[2], p[1], p[0]])
        }
    }
    o
}
/// Samples bands of rows. Flat artwork and screenshots compress well and stay lossless.
fn photo(px: &[u8], w: usize) -> bool {
    let rows: Vec<&[u8]> = px.chunks_exact(w * 4).collect();
    let step = (rows.len() / 8).max(8);
    let mut sample = vec![];
    for band in rows.chunks(step) {
        for r in band.iter().take(8) {
            sample.extend_from_slice(r)
        }
    }
    let raw = planar(&sample, 3);
    predicted(&raw, w, 3).len() * 10 > raw.len() * 3
}
/// PNG row filters followed by Flate. Picks the filter with the smallest residual per row.
fn predicted(d: &[u8], w: usize, n: usize) -> Vec<u8> {
    let stride = w * n;
    let mut o = Vec::with_capacity(d.len() + d.len() / stride.max(1));
    let zero = vec![0u8; stride];
    let mut prev = &zero[..];
    let mut tries = [vec![0u8; stride], vec![0u8; stride], vec![0u8; stride]];
    for row in d.chunks_exact(stride) {
        for i in 0..stride {
            let a = if i >= n { row[i - n] } else { 0 };
            let c = if i >= n { prev[i - n] } else { 0 };
            let b = prev[i];
            tries[0][i] = row[i].wrapping_sub(a);
            tries[1][i] = row[i].wrapping_sub(b);
            let p = a as i32 + b as i32 - c as i32;
            let (pa, pb, pc) = (
                (p - a as i32).abs(),
                (p - b as i32).abs(),
                (p - c as i32).abs(),
            );
            let best = if pa <= pb && pa <= pc {
                a
            } else if pb <= pc {
                b
            } else {
                c
            };
            tries[2][i] = row[i].wrapping_sub(best);
        }
        let cost = |v: &[u8]| -> u64 { v.iter().map(|x| (*x as i8).unsigned_abs() as u64).sum() };
        let k = (0..3).min_by_key(|k| cost(&tries[*k])).unwrap_or(0);
        o.push([1, 2, 4][k]);
        o.extend_from_slice(&tries[k]);
        prev = row;
    }
    deflate(&o)
}
fn read(ctx: &ID2D1DeviceContext, b: &ID2D1Bitmap) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let size = b.GetPixelSize();
        let format = b.GetPixelFormat();
        let swap = match format.format {
            DXGI_FORMAT_B8G8R8A8_UNORM => false,
            DXGI_FORMAT_R8G8B8A8_UNORM => true,
            _ => return Err(E_NOTIMPL.into()),
        };
        let copy = ctx.CreateBitmap(
            size,
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: format,
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            },
        )?;
        copy.CopyFromBitmap(None, b, None)?;
        let m = copy.Map(D2D1_MAP_OPTIONS_READ)?;
        if m.bits.is_null() {
            return Err(E_FAIL.into());
        }
        let row = size.width as usize * 4;
        let mut px = Vec::with_capacity(row * size.height as usize);
        for y in 0..size.height as usize {
            px.extend_from_slice(std::slice::from_raw_parts(
                m.bits.add(y * m.pitch as usize),
                row,
            ))
        }
        copy.Unmap()?;
        for p in px.as_chunks_mut::<4>().0 {
            if swap {
                p.swap(0, 2)
            }
            if format.alphaMode == D2D1_ALPHA_MODE_IGNORE {
                p[3] = 255
            }
        }
        Ok((size.width, size.height, px))
    }
}
