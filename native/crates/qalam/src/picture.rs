//! Pictures: reading files into assets, JPEG with a chosen quality, resizing and background removal.
use crate::model::Asset;
use warraq_ui::gfx::{gfx, Image};
use windows::{
    core::{w, Interface, Result, PWSTR},
    Win32::{
        Foundation::E_FAIL,
        Graphics::Imaging::*,
        System::{
            Com::{
                StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2},
                STREAM_SEEK_SET,
            },
            Variant::VARIANT,
        },
    },
};

/// Longest side of an inserted picture.
const MAX_SIDE: u32 = 4096;

pub fn jpeg(w: u32, h: u32, bgra: &[u8], quality: f32) -> Result<Vec<u8>> {
    unsafe {
        let g = gfx();
        let wic = g.wic();
        let stream = CreateStreamOnHGlobal(Default::default(), true)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut bag) = (None, None);
        enc.CreateNewFrame(&mut frame, &mut bag)?;
        let (frame, bag) = (frame.ok_or(E_FAIL)?, bag.ok_or(E_FAIL)?);
        let name = PROPBAG2 {
            pstrName: PWSTR(w!("ImageQuality").0 as _),
            ..Default::default()
        };
        bag.Write(1, &name, &VARIANT::from(quality))?;
        frame.Initialize(&bag)?;
        let src = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPBGRA, w * 4, bgra)?;
        let conv = WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &src)?;
        frame.SetSize(w, h)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        frame.WriteSource(&conv, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        let mut size = Default::default();
        stream.Stat(&mut size, windows::Win32::System::Com::STATFLAG_NONAME)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0; size.cbSize as usize];
        let mut n = 0;
        stream
            .cast::<windows::Win32::System::Com::ISequentialStream>()?
            .Read(out.as_mut_ptr() as _, out.len() as u32, Some(&mut n))
            .ok()?;
        out.truncate(n as usize);
        Ok(out)
    }
}
/// Channels and EXIF orientation of a JPEG.
fn jpeg_info(b: &[u8]) -> Option<(u8, u16)> {
    if !b.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut i = 2;
    let mut turn = 1;
    loop {
        while *b.get(i)? == 0xff && *b.get(i + 1)? == 0xff {
            i += 1
        }
        if b[i] != 0xff {
            return None;
        }
        let m = b[i + 1];
        let len = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        let seg = b.get(i + 4..i + 2 + len)?;
        match m {
            0xc0..=0xcf if !matches!(m, 0xc4 | 0xc8 | 0xcc) => return Some((*seg.get(5)?, turn)),
            0xe1 if seg.starts_with(b"Exif\0\0") => turn = exif(&seg[6..]).unwrap_or(1),
            _ => {}
        }
        i += 2 + len
    }
}
fn exif(t: &[u8]) -> Option<u16> {
    let big = t.starts_with(b"MM");
    let u16_at = |i: usize| {
        let b: [u8; 2] = t.get(i..i + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let u32_at = |i: usize| {
        let (a, b) = (u16_at(i)? as usize, u16_at(i + 2)? as usize);
        Some(if big { a << 16 | b } else { b << 16 | a })
    };
    let d = u32_at(4)?;
    (0..u16_at(d)? as usize)
        .map(|i| d + 2 + i * 12)
        .find(|e| u16_at(*e) == Some(0x112))
        .and_then(|e| u16_at(e + 8))
        .filter(|v| (1..=8).contains(v))
}
/// Applies an EXIF orientation to pixels.
fn upright(w: u32, h: u32, px: &[u8], turn: u16) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = if turn > 4 { (h, w) } else { (w, h) };
    let mut out = Vec::with_capacity(px.len());
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match turn {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                8 => (w - 1 - y, x),
                _ => (x, y),
            };
            let i = (sy as usize * w as usize + sx as usize) * 4;
            out.extend_from_slice(&px[i..i + 4])
        }
    }
    (nw, nh, out)
}
/// Any picture file as something a PDF can hold.
pub fn load(bytes: &[u8]) -> Option<Asset> {
    let info = jpeg_info(bytes);
    let img = Image::decode(bytes, MAX_SIDE)?;
    let (w, h) = (img.size().0 as u32, img.size().1 as u32);
    if let Some((1 | 3, 1)) = info {
        if w.max(h) < MAX_SIDE {
            return Some(Asset {
                bytes: bytes.to_vec(),
                jpeg: true,
                w,
                h,
            });
        }
    }
    let (w, h, px) = upright(w, h, img.pixels(), info.map_or(1, |i| i.1));
    let is_jpeg = info.is_some();
    let bytes = if is_jpeg {
        jpeg(w, h, &px, 0.92).ok()?
    } else {
        gfx().encode(w, h, &px, false).ok()?
    };
    Some(Asset {
        bytes,
        jpeg: is_jpeg,
        w,
        h,
    })
}
/// Averages source pixels down to a new size.
pub fn shrink(w: u32, h: u32, px: &[u8], nw: u32, nh: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(nw as usize * nh as usize * 4);
    let span = |i: u32, n: u32, s: u32| {
        let a = i as u64 * s as u64 / n as u64;
        let b = ((i as u64 + 1) * s as u64).div_ceil(n as u64);
        (a as usize, b.max(a + 1) as usize)
    };
    for y in 0..nh {
        let (y0, y1) = span(y, nh, h);
        for x in 0..nw {
            let (x0, x1) = span(x, nw, w);
            let mut s = [0u32; 4];
            for sy in y0..y1 {
                let row = &px[(sy * w as usize + x0) * 4..(sy * w as usize + x1) * 4];
                for c in row.as_chunks::<4>().0 {
                    for k in 0..4 {
                        s[k] += c[k] as u32
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.extend(s.map(|v| (v / n) as u8))
        }
    }
    out
}
fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    // Green weighs more, close to how the eye sees it.
    0.15 * d[0] * d[0] + 0.55 * d[1] * d[1] + 0.3 * d[2] * d[2]
}
/// Main colours along the border, at most three.
fn backdrop(px: &[u8], w: usize, h: usize) -> Vec<[f32; 3]> {
    let mut buckets = std::collections::HashMap::<u32, (f32, [f32; 3])>::new();
    let ring = (w.min(h) / 40).clamp(1, 3);
    for y in 0..h {
        for x in 0..w {
            if x >= ring && x + ring < w && y >= ring && y + ring < h {
                continue;
            }
            let c = &px[(y * w + x) * 4..][..4];
            if c[3] < 16 {
                continue;
            }
            let key = (c[0] as u32 >> 4) << 8 | (c[1] as u32 >> 4) << 4 | c[2] as u32 >> 4;
            let b = buckets.entry(key).or_default();
            b.0 += 1.;
            for k in 0..3 {
                b.1[k] += c[k] as f32
            }
        }
    }
    let total: f32 = buckets.values().map(|b| b.0).sum();
    let mut v: Vec<_> = buckets.into_values().collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.iter()
        .enumerate()
        .take(3)
        .take_while(|(i, b)| *i == 0 || b.0 / total >= 0.12)
        .map(|(_, b)| b.1.map(|s| s / b.0))
        .collect()
}
/// Makes a plain backdrop transparent. Learns its colours from the border, floods inwards from
/// the edges and fades the rim. `strength` is 0 to 1. Also returns the share that was removed.
pub fn cut_out(a: &Asset, strength: f32, enclosed: bool) -> Option<(Asset, f32)> {
    let img = Image::decode(&a.bytes, 2400)?;
    let (w, h) = (img.size().0 as usize, img.size().1 as usize);
    let mut px = img.pixels().to_vec();
    let colors = backdrop(&px, w, h);
    if colors.is_empty() {
        return None;
    }
    let tol = 6. + strength.clamp(0., 1.) * 84.;
    let near = |c: &[u8]| {
        let c = [c[0] as f32, c[1] as f32, c[2] as f32];
        colors.iter().map(|b| far(c, *b)).fold(f32::MAX, f32::min)
    };
    let n = w * h;
    let close: Vec<bool> = px
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| c[3] < 16 || near(c) <= tol * tol)
        .collect();
    let gone = if enclosed {
        close
    } else {
        let mut gone = vec![false; n];
        let mut todo: Vec<usize> = (0..w)
            .flat_map(|x| [x, (h - 1) * w + x])
            .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]))
            .collect();
        while let Some(p) = todo.pop() {
            if gone[p] || !close[p] {
                continue;
            }
            gone[p] = true;
            let x = p % w;
            if x > 0 {
                todo.push(p - 1)
            }
            if x + 1 < w {
                todo.push(p + 1)
            }
            if p >= w {
                todo.push(p - w)
            }
            if p + w < n {
                todo.push(p + w)
            }
        }
        gone
    };
    let mut count = 0;
    for p in 0..n {
        let x = p % w;
        let c = &mut px[p * 4..p * 4 + 4];
        let fade = if gone[p] {
            count += 1;
            0.
        } else if x > 0 && gone[p - 1]
            || x + 1 < w && gone[p + 1]
            || p >= w && gone[p - w]
            || p + w < n && gone[p + w]
        {
            let v = near(c);
            if v >= (tol * 1.7).powi(2) {
                continue;
            }
            ((v.sqrt() - tol * 0.55) / (tol * 1.15)).clamp(0., 1.)
        } else {
            continue;
        };
        for v in c {
            *v = (*v as f32 * fade).round() as u8
        }
    }
    let bytes = gfx().encode(w as u32, h as u32, &px, false).ok()?;
    Some((
        Asset {
            bytes,
            jpeg: false,
            w: w as u32,
            h: h as u32,
        },
        count as f32 / n as f32,
    ))
}
#[test]
fn plain_backdrop_becomes_transparent() {
    let (w, h) = (60u32, 40u32);
    let mut px = vec![];
    for y in 0..h {
        for x in 0..w {
            let ink = (20..40).contains(&x) && (10..30).contains(&y);
            let hole = (27..33).contains(&x) && (17..23).contains(&y);
            px.extend(if ink && !hole {
                [120, 30, 20, 255]
            } else {
                [250, 250, 248, 255]
            })
        }
    }
    let png = gfx().encode(w, h, &px, false).unwrap();
    let a = load(&png).unwrap();
    let alpha = |a: &Asset, x: usize, y: usize| {
        Image::decode(&a.bytes, 4000).unwrap().pixels()[(y * w as usize + x) * 4 + 3]
    };
    let (cut, share) = cut_out(&a, 0.4, false).unwrap();
    assert_eq!(
        (alpha(&cut, 0, 0), alpha(&cut, 22, 12), alpha(&cut, 30, 20)),
        (0, 255, 255)
    );
    assert!(share > 0.8);
    let (cut, _) = cut_out(&a, 0.4, true).unwrap();
    assert_eq!(alpha(&cut, 30, 20), 0);
    let j = jpeg(w, h, &px, 0.7).unwrap();
    assert!(load(&j).unwrap().jpeg);
    assert!(load(b"not a picture").is_none());
}
