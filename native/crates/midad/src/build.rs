//! Assembles documents: shared by the text formats, pasted HTML and the templates.
use crate::{model::*, ops};
use std::sync::Arc;
use warraq_ui::{edit::RichPara, text::Style, theme::*};
pub const LINK: u32 = 0x0b5cad;
pub const MONO: &str = "Courier New";
pub const CODE_SHADE: u32 = 0xf3f3f3;
pub fn add_list(d: &mut Doc, kind: &str) -> u32 {
    let id = d.nums.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    let group = d.nums.iter().map(|n| n.group).max().unwrap_or(0) + 1;
    Arc::make_mut(&mut d.nums).push(Num {
        id,
        levels: new_levels(kind),
        saved: false,
        group,
    });
    id
}
pub fn styled(id: &str) -> PFmt {
    PFmt {
        style: (id != "Normal").then(|| id.into()),
        ..Default::default()
    }
}
/// An empty paragraph ready for [`put`].
pub fn empty(d: &Doc, f: PFmt) -> Para {
    let cs = f.rtl.unwrap_or(d.rtl);
    let s = d.styles.base(f.style_id(), cs).clone();
    RichPara::new("", s, f)
}
/// Appends text in the paragraph style of each script, changed by `f`.
pub fn put(d: &Doc, p: &mut Para, text: &str, f: impl Fn(&mut Style)) {
    let mut at = 0;
    let rtl = p.fmt.rtl.unwrap_or(d.rtl);
    for (n, cs) in split_scripts(text, rtl) {
        let mut s = d.styles.base(p.fmt.style_id(), cs).clone();
        f(&mut s);
        p.push(&text[at..at + n], s);
        at += n
    }
}
pub fn text_para(d: &Doc, f: PFmt, text: &str) -> Block {
    let mut p = empty(d, f);
    put(d, &mut p, text, |_| {});
    Block::Para(Arc::new(p))
}
/// A picture from file bytes, at most `max` wide.
pub fn picture(data: Vec<u8>, max: f32, size: Option<(f32, f32)>, alt: &str) -> Option<Picture> {
    let ext = sniff(&data)?;
    let (w, h) = match size {
        Some(s) => s,
        None => {
            let (w, h) = dims(&data)?;
            (w as f32, h as f32)
        }
    };
    if !(w >= 1. && h >= 1. && w < 1e5 && h < 1e5) {
        return None;
    }
    let k = (max / w).min(1.);
    Some(Picture {
        data: Arc::new(data),
        ext,
        w: w * k,
        h: h * k,
        crop: [0.; 4],
        wrap: ImgWrap::Inline,
        x: (Anchor::Margin, Place::Start),
        y: (Anchor::Text, Place::At(0.)),
        rot: 0.,
        alt: alt.chars().take(500).collect(),
        xml: None,
    })
}
/// Pixel size from the file header.
pub fn dims(b: &[u8]) -> Option<(u32, u32)> {
    let be = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let le = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let le2 = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    match sniff(b)? {
        "png" => Some((be(16)?, be(20)?)),
        "gif" => Some((le2(6)?, le2(8)?)),
        "bmp" => Some((le(18)?, (le(22)? as i32).unsigned_abs())),
        "jpeg" => {
            let mut i = 2;
            while i + 9 < b.len() {
                if b[i] != 0xff {
                    i += 1;
                    continue;
                }
                let m = b[i + 1];
                if (0xc0..=0xcf).contains(&m) && ![0xc4, 0xc8, 0xcc].contains(&m) {
                    let v = |k: usize| (b[k] as u32) << 8 | b[k + 1] as u32;
                    return Some((v(i + 7), v(i + 5)));
                }
                if m == 0xff || m == 0 || (0xd0..=0xd8).contains(&m) {
                    i += 1 + (m != 0xff) as usize;
                    continue;
                }
                i += 2 + ((b[i + 2] as usize) << 8 | b[i + 3] as usize)
            }
            None
        }
        "webp" => match b.get(12..16)? {
            b"VP8X" => Some(((le(24)? & 0xffffff) + 1, (le(27)? & 0xffffff) + 1)),
            b"VP8L" => {
                let v = le(21)?;
                Some(((v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1))
            }
            _ => Some((le2(26)? & 0x3fff, le2(28)? & 0x3fff)),
        },
        _ => None,
    }
}
pub fn put_picture(d: &mut Doc, p: &mut Para, pic: Picture) {
    let mut s = d.styles.base(p.fmt.style_id(), false).clone();
    s.object = d.intern(Obj::Picture(pic));
    p.push("\u{fffc}", s)
}
/// One cell of a table being read: column and row spans, contents and shade.
pub struct RawCell {
    pub cols: usize,
    pub rows: usize,
    pub blocks: Vec<Block>,
    pub shade: Option<Color>,
}
/// Turns rows with HTML-style spans into the grid model.
pub fn table_from(d: &Doc, rows: Vec<Vec<RawCell>>, widths: &[f32], total: f32) -> Option<Table> {
    let mut hang: Vec<usize> = vec![]; // Rows each column is still covered for.
    let mut grid: Vec<Vec<Cell>> = vec![];
    let sample = ops::new_table(1, 1, 100., d.styles.base("Normal", d.rtl), d.rtl);
    let proto = &sample.rows[0].cells[0];
    let mut n = 0;
    for row in rows.into_iter().take(5000) {
        let mut out: Vec<Cell> = vec![];
        let mut g = 0;
        let mut it = row.into_iter();
        let mut next = it.next();
        loop {
            if hang.get(g).is_some_and(|h| *h > 0) {
                // The width of the spanning cell is the run of equal counts.
                let span = hang_width(&grid, g).max(1);
                for h in hang.iter_mut().skip(g).take(span) {
                    *h = h.saturating_sub(1)
                }
                out.push(Cell {
                    span,
                    merge: VMerge::Continue,
                    ..proto.clone()
                });
                g += span;
                continue;
            }
            let Some(c) = next.take() else {
                if hang.iter().skip(g).any(|h| *h > 0) {
                    out.push(proto.clone());
                    g += 1;
                    continue;
                }
                break;
            };
            next = it.next();
            let mut span = c.cols.clamp(1, 63);
            // A spanning cell from above cuts a wide cell short.
            if let Some(k) = (1..span).find(|k| hang.get(g + k).is_some_and(|h| *h > 0)) {
                span = k
            }
            if hang.len() < g + span {
                hang.resize(g + span, 0)
            }
            let down = c.rows.clamp(1, 1000);
            hang[g..g + span].fill(down - 1);
            let mut blocks = c.blocks;
            if !matches!(blocks.last(), Some(Block::Para(_))) {
                blocks.push(proto.blocks[0].clone())
            }
            out.push(Cell {
                span,
                merge: if down > 1 {
                    VMerge::Start
                } else {
                    VMerge::None
                },
                blocks,
                shade: c.shade,
                ..proto.clone()
            });
            g += span;
            if g > 63 {
                break;
            }
        }
        n = n.max(g);
        if !out.is_empty() {
            grid.push(out)
        }
    }
    if grid.is_empty() || n == 0 {
        return None;
    }
    let mut cols: Vec<f32> = (0..n)
        .map(|i| widths.get(i).copied().filter(|w| *w > 4.).unwrap_or(0.))
        .collect();
    let known: f32 = cols.iter().sum();
    let missing = cols.iter().filter(|c| **c == 0.).count();
    if missing > 0 {
        let w = ((total - known) / missing as f32).max(24.);
        cols.iter_mut().filter(|c| **c == 0.).for_each(|c| *c = w)
    }
    let sum: f32 = cols.iter().sum();
    if sum > total {
        cols.iter_mut().for_each(|c| *c *= total / sum)
    }
    let mut t = Table {
        cols,
        rows: grid
            .into_iter()
            .map(|mut cells| {
                let g: usize = cells.iter().map(|c| c.span).sum();
                for _ in g..n {
                    cells.push(proto.clone())
                }
                Row {
                    cells,
                    height: 0.,
                    exact: false,
                    header: false,
                    src: None,
                }
            })
            .collect(),
        ..sample.clone()
    };
    ops::normalize(&mut t);
    Some(t)
}
fn hang_width(grid: &[Vec<Cell>], g: usize) -> usize {
    grid.last()
        .and_then(|r| {
            let mut at = 0;
            r.iter().find_map(|c| {
                let hit = at == g;
                at += c.span;
                hit.then_some(c.span)
            })
        })
        .unwrap_or(1)
}
/// Bytes to text, with what is needed to write the file back the same way.
pub fn decode(b: &[u8]) -> (String, TextFile) {
    let wide = |b: &[u8], big: bool| {
        let v: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                if big {
                    u16::from_be_bytes(*c)
                } else {
                    u16::from_le_bytes(*c)
                }
            })
            .collect();
        String::from_utf16_lossy(&v)
    };
    let (s, bom) = match b {
        [0xff, 0xfe, r @ ..] => (wide(r, false), Bom::Utf16Le),
        [0xfe, 0xff, r @ ..] => (wide(r, true), Bom::Utf16Be),
        [0xef, 0xbb, 0xbf, r @ ..] => (String::from_utf8_lossy(r).into_owned(), Bom::Utf8),
        // Older Arabic text files are usually Windows-1256.
        _ => match std::str::from_utf8(b) {
            Ok(s) => (s.to_owned(), Bom::None),
            Err(_) => (codepage(b, 1256), Bom::Cp1256),
        },
    };
    let f = TextFile {
        bom,
        crlf: s.contains("\r\n"),
        last_newline: s.ends_with('\n'),
    };
    (s.replace("\r\n", "\n").replace('\r', "\n"), f)
}
pub fn encode(s: &str, f: TextFile) -> Vec<u8> {
    let s = if f.crlf {
        s.replace('\n', "\r\n")
    } else {
        s.to_owned()
    };
    match f.bom {
        Bom::None => s.into_bytes(),
        Bom::Cp1256 => to_1256(&s).unwrap_or_else(|| s.into_bytes()),
        Bom::Utf8 => [b"\xef\xbb\xbf", s.as_bytes()].concat(),
        Bom::Utf16Le => "\u{feff}"
            .encode_utf16()
            .chain(s.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect(),
        Bom::Utf16Be => "\u{feff}"
            .encode_utf16()
            .chain(s.encode_utf16())
            .flat_map(u16::to_be_bytes)
            .collect(),
    }
}
pub fn codepage(b: &[u8], cp: u32) -> String {
    use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    if b.is_empty() {
        return String::new();
    }
    let mut v = vec![0u16; b.len() * 2];
    // SAFETY: both buffers outlive the call and carry their lengths.
    let n = unsafe { MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut v)) };
    if n <= 0 {
        return b.iter().map(|b| *b as char).collect();
    }
    String::from_utf16_lossy(&v[..n as usize])
}
/// Windows-1256 bytes, when every character has one.
fn to_1256(s: &str) -> Option<Vec<u8>> {
    let all: Vec<u8> = (128..=255).collect();
    let high: Vec<char> = codepage(&all, 1256).chars().collect();
    s.chars()
        .map(|c| match c {
            '\0'..='\x7f' => Some(c as u8),
            c => high.iter().position(|h| *h == c).map(|i| i as u8 + 128),
        })
        .collect()
}
pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() {
                T[(v >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            })
        }
    }
    s
}
pub fn unbase64(s: &str) -> Vec<u8> {
    let (mut out, mut v, mut n) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for c in s.bytes() {
        let k = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        v = v << 6 | k as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((v >> n) as u8)
        }
    }
    out
}
