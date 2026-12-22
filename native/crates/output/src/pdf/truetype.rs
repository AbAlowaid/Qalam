//! Font program subsets: TrueType outlines and CID-keyed CFF. All input is treated as untrusted.
fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}
/// Raw tables of one face.
pub struct Tables {
    pub head: Vec<u8>,
    pub hhea: Vec<u8>,
    pub maxp: Vec<u8>,
    pub hmtx: Vec<u8>,
    pub loca: Vec<u8>,
    pub glyf: Vec<u8>,
}
impl Tables {
    fn glyph(&self, gid: u16) -> Option<&[u8]> {
        let (a, b) = if u16_at(&self.head, 50)? == 0 {
            (
                u16_at(&self.loca, gid as usize * 2)? as usize * 2,
                u16_at(&self.loca, gid as usize * 2 + 2)? as usize * 2,
            )
        } else {
            (
                u32_at(&self.loca, gid as usize * 4)? as usize,
                u32_at(&self.loca, gid as usize * 4 + 4)? as usize,
            )
        };
        self.glyf.get(a..b)
    }
    fn metric(&self, gid: u16) -> Option<[u8; 4]> {
        let n = u16_at(&self.hhea, 34)?.max(1) as usize;
        let g = gid as usize;
        let adv = self.hmtx.get(g.min(n - 1) * 4..)?.get(..2)?;
        let lsb = if g < n {
            self.hmtx.get(g * 4 + 2..g * 4 + 4)
        } else {
            self.hmtx.get(n * 4 + (g - n) * 2..n * 4 + (g - n) * 2 + 2)
        }
        .unwrap_or(&[0, 0]);
        Some([adv[0], adv[1], lsb[0], lsb[1]])
    }
}
/// Copies a glyph without its hinting program and collects composite parts through `part`.
fn clean(g: &[u8], mut part: impl FnMut(u16) -> u16) -> Option<Vec<u8>> {
    if g.len() < 10 {
        return Some(vec![]);
    }
    let contours = u16_at(g, 0)? as i16;
    let mut o;
    if contours >= 0 {
        let at = 10 + contours as usize * 2;
        let n = u16_at(g, at)? as usize;
        o = g[..at].to_vec();
        o.extend([0, 0]);
        o.extend_from_slice(g.get(at + 2 + n..)?);
    } else {
        o = g[..10].to_vec();
        let mut at = 10;
        loop {
            let flags = u16_at(g, at)?;
            let gid = part(u16_at(g, at + 2)?);
            let len = 4
                + if flags & 1 != 0 { 4 } else { 2 }
                + if flags & 8 != 0 {
                    2
                } else if flags & 0x40 != 0 {
                    4
                } else if flags & 0x80 != 0 {
                    8
                } else {
                    0
                };
            o.extend((flags & !0x100).to_be_bytes());
            o.extend(gid.to_be_bytes());
            o.extend_from_slice(g.get(at + 4..at + len)?);
            at += len;
            if flags & 0x20 == 0 {
                break;
            }
        }
    }
    while !o.len().is_multiple_of(4) {
        o.push(0)
    }
    Some(o)
}
/// A glyph, or a letter with its dots and marks at (glyph, x, y) in font units.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shape {
    pub gid: u16,
    pub parts: Vec<(u16, i16, i16)>,
}
/// Composite glyph description from already renumbered parts.
fn combine(t: &Tables, s: &Shape, new: &[u16]) -> (Vec<u8>, [u8; 2]) {
    let mut o = vec![];
    let mut area: Option<[i32; 4]> = None;
    let all = std::iter::once((s.gid, 0, 0)).chain(s.parts.iter().copied());
    let drawn: Vec<_> = all
        .zip(new)
        .filter_map(|((g, x, y), n)| {
            let d = t.glyph(g).filter(|d| d.len() >= 10)?;
            let v = |i| u16_at(d, i).unwrap_or(0) as i16 as i32;
            let (dx, dy) = (x as i32, y as i32);
            let b = [v(2) + dx, v(4) + dy, v(6) + dx, v(8) + dy];
            let a = area.get_or_insert(b);
            *a = [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ];
            Some((*n, x, y))
        })
        .collect();
    let Some(a) = area else {
        return (o, [0, 0]);
    };
    let a = a.map(|v| (v.clamp(-32768, 32767) as i16).to_be_bytes());
    o.extend([0xFF, 0xFF]);
    a.iter().for_each(|b| o.extend(b));
    for (i, (n, x, y)) in drawn.iter().enumerate() {
        // Word-sized offsets, more parts to follow.
        let flags: u16 = if i + 1 < drawn.len() { 0x23 } else { 3 };
        o.extend(flags.to_be_bytes());
        o.extend(n.to_be_bytes());
        o.extend(x.to_be_bytes());
        o.extend(y.to_be_bytes());
    }
    while !o.len().is_multiple_of(4) {
        o.push(0)
    }
    (o, a[0])
}
/// Builds a font with only `gids`. Glyph 0 stays the missing glyph; returns the new index of each.
pub fn subset(t: &Tables, shapes: &[Shape]) -> Option<(Vec<u8>, Vec<u16>)> {
    let mut order: Vec<u16> = vec![0];
    let mut index = std::collections::HashMap::from([(0u16, 0u16)]);
    let mut map = |g: u16, order: &mut Vec<u16>| {
        *index.entry(g).or_insert_with(|| {
            order.push(g);
            (order.len() - 1) as u16
        })
    };
    let used: Vec<Vec<u16>> = shapes
        .iter()
        .map(|s| {
            std::iter::once(s.gid)
                .chain(s.parts.iter().map(|p| p.0))
                .map(|g| map(g, &mut order))
                .collect()
        })
        .collect();

    let (mut glyf, mut loca, mut hmtx) = (vec![], vec![], vec![]);
    let mut i = 0;
    while i < order.len() {
        let gid = order[i];
        loca.extend((glyf.len() as u32).to_be_bytes());
        let data = t.glyph(gid).unwrap_or(&[]);
        // A damaged glyph becomes empty instead of failing the export.
        let g = clean(data, |p| map(p, &mut order)).unwrap_or_default();
        glyf.extend(g);
        hmtx.extend(t.metric(gid).unwrap_or_default());
        i += 1;
    }
    let mut count = order.len();
    let mut new = vec![];
    for (s, used) in shapes.iter().zip(&used) {
        if s.parts.is_empty() || count > 65000 {
            new.push(used[0]);
            continue;
        }
        new.push(count as u16);
        count += 1;
        loca.extend((glyf.len() as u32).to_be_bytes());
        let (g, left) = combine(t, s, used);
        glyf.extend(g);
        hmtx.extend(&t.metric(s.gid).unwrap_or_default()[..2]);
        hmtx.extend(left);
    }
    loca.extend((glyf.len() as u32).to_be_bytes());
    let n = (count as u16).to_be_bytes();

    let (mut head, mut hhea, mut maxp) = (t.head.clone(), t.hhea.clone(), t.maxp.clone());
    head.get_mut(8..12)?.fill(0);
    head.get_mut(50..52)?.copy_from_slice(&[0, 1]);
    hhea.get_mut(34..36)?.copy_from_slice(&n);
    maxp.get_mut(4..6)?.copy_from_slice(&n);
    // Readers reserve memory from these limits, and combined letters nest one level deeper.
    let mut limit = |at: usize, f: &dyn Fn(u16) -> u16| {
        if let Some(v) = u16_at(&maxp, at) {
            maxp[at..at + 2].copy_from_slice(&f(v).to_be_bytes())
        }
    };
    let (points, contours) = (u16_at(&t.maxp, 6), u16_at(&t.maxp, 8));
    limit(10, &|v| v.max(points.unwrap_or(0)).saturating_mul(4));
    limit(12, &|v| v.max(contours.unwrap_or(0)).saturating_mul(4));
    limit(28, &|v| v.max(16));
    limit(30, &|v| v.saturating_add(1));

    if glyf.is_empty() {
        glyf.push(0)
    }
    Some((
        sfnt(&mut [
            (*b"glyf", glyf),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", hmtx),
            (*b"loca", loca),
            (*b"maxp", maxp),
        ]),
        new,
    ))
}
fn sum(d: &[u8]) -> u32 {
    d.chunks(4).fold(0u32, |a, c| {
        let mut b = [0; 4];
        b[..c.len()].copy_from_slice(c);
        a.wrapping_add(u32::from_be_bytes(b))
    })
}
fn sfnt(tables: &mut [([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let n = tables.len() as u16;
    let e = 15 - n.leading_zeros() as u16;
    let mut o = 0x10000u32.to_be_bytes().to_vec();
    for v in [n, 16 << e, e, n * 16 - (16 << e)] {
        o.extend(v.to_be_bytes())
    }
    let mut at = 12 + n as usize * 16;
    let mut head = 0;
    for (tag, d) in tables.iter() {
        if tag == b"head" {
            head = at
        }
        o.extend(tag);
        for v in [sum(d), at as u32, d.len() as u32] {
            o.extend(v.to_be_bytes())
        }
        at += d.len().next_multiple_of(4);
    }
    for (_, d) in tables.iter() {
        o.extend_from_slice(d);
        while !o.len().is_multiple_of(4) {
            o.push(0)
        }
    }
    let adj = 0xB1B0AFBAu32.wrapping_sub(sum(&o));
    o[head + 8..head + 12].copy_from_slice(&adj.to_be_bytes());
    o
}

// ---- CFF ----
/// A CFF INDEX: its items and the offset after it.
fn index(d: &[u8], at: usize) -> Option<(Vec<&[u8]>, usize)> {
    let n = u16_at(d, at)? as usize;
    if n == 0 {
        return Some((vec![], at + 2));
    }
    let size = *d.get(at + 2)? as usize;
    if !(1..=4).contains(&size) {
        return None;
    }
    let off = |i: usize| -> Option<usize> {
        let s = at + 3 + i * size;
        Some(
            d.get(s..s + size)?
                .iter()
                .fold(0usize, |a, b| a << 8 | *b as usize),
        )
    };
    let base = at + 3 + (n + 1) * size - 1;
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        v.push(d.get(base + off(i)?..base + off(i + 1)?)?)
    }
    Some((v, base + off(n)?))
}
fn write_index(items: &[impl AsRef<[u8]>]) -> Vec<u8> {
    let mut o = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return o;
    }
    o.push(4);
    let mut at = 1u32;
    o.extend(at.to_be_bytes());
    for i in items {
        at += i.as_ref().len() as u32;
        o.extend(at.to_be_bytes())
    }
    for i in items {
        o.extend_from_slice(i.as_ref())
    }
    o
}
struct Entry<'a> {
    op: u16,
    args: Vec<i64>,
    raw: &'a [u8],
}
fn dict(d: &[u8]) -> Option<Vec<Entry<'_>>> {
    let (mut v, mut args, mut at, mut start) = (vec![], vec![], 0, 0);
    while at < d.len() {
        let b = d[at];
        at += 1;
        match b {
            0..=21 => {
                let op = if b == 12 {
                    at += 1;
                    1200 + *d.get(at - 1)? as u16
                } else {
                    b as u16
                };
                v.push(Entry {
                    op,
                    args: std::mem::take(&mut args),
                    raw: &d[start..at],
                });
                start = at
            }
            28 => {
                args.push(u16_at(d, at)? as i16 as i64);
                at += 2
            }
            29 => {
                args.push(u32_at(d, at)? as i32 as i64);
                at += 4
            }
            30 => {
                while d.get(at)? & 15 != 15 {
                    at += 1
                }
                at += 1;
                args.push(0)
            }
            32..=246 => args.push(b as i64 - 139),
            247..=250 => {
                args.push((b as i64 - 247) * 256 + *d.get(at)? as i64 + 108);
                at += 1
            }
            251..=254 => {
                args.push(-(b as i64 - 251) * 256 - *d.get(at)? as i64 - 108);
                at += 1
            }
            _ => return None,
        }
    }
    Some(v)
}
fn arg(d: &[Entry], op: u16, i: usize) -> Option<usize> {
    let e = d.iter().find(|e| e.op == op)?;
    usize::try_from(*e.args.get(i)?).ok()
}
fn int(o: &mut Vec<u8>, v: usize) {
    o.push(29);
    o.extend((v as u32).to_be_bytes())
}
/// Rewrites a CFF font as CID-keyed, with CID n drawing `gids[n - 1]` and CID 0 the missing glyph.
pub fn cff(d: &[u8], gids: &[u16]) -> Option<Vec<u8>> {
    if *d.first()? != 1 {
        return None;
    }
    let (_, at) = index(d, *d.get(2)? as usize)?;
    let (tops, at) = index(d, at)?;
    let (_, gsubr) = index(d, at)?;
    let (_, end) = index(d, gsubr)?;
    let top = dict(tops.first()?)?;
    if top.iter().any(|e| e.op == 1206 && e.args != [2]) {
        return None;
    }
    let (chars, _) = index(d, arg(&top, 17, 0)?)?;
    let mut fonts = vec![];
    let cid = top.iter().any(|e| e.op == 1230);
    if cid {
        for f in index(d, arg(&top, 1236, 0)?)?.0 {
            fonts.push(dict(f)?)
        }
    }
    let select = arg(&top, 1237, 0);
    let fd = |g: u16| -> u8 {
        (|| {
            let s = select?;
            match *d.get(s)? {
                0 => d.get(s + 1 + g as usize).copied(),
                3 => {
                    let n = u16_at(d, s + 1)? as usize;
                    (0..n).rev().find_map(|i| {
                        (u16_at(d, s + 3 + i * 3)? <= g).then(|| d.get(s + 5 + i * 3).copied())?
                    })
                }
                _ => None,
            }
        })()
        .unwrap_or(0)
    };
    let mut glyphs = vec![*chars.first()?];
    let mut fds = vec![0u8, fd(0)];
    for g in gids {
        glyphs.push(chars.get(*g as usize).copied().unwrap_or(&[14]));
        fds.push(fd(*g))
    }
    let n = glyphs.len();
    let keep = |v: &[Entry], op: u16| -> Vec<u8> {
        v.iter()
            .find(|e| e.op == op)
            .map(|e| e.raw.to_vec())
            .unwrap_or_default()
    };
    // Every offset uses the five-byte form, so the dictionary size does not depend on them.
    let make_top = |set: usize, sel: usize, chr: usize, arr: usize| {
        let mut o = vec![];
        int(&mut o, 391);
        int(&mut o, 392);
        int(&mut o, 0);
        o.extend([12, 30]);
        o.extend(keep(&top, 1207));
        int(&mut o, n);
        o.extend([12, 34]);
        int(&mut o, set);
        o.push(15);
        int(&mut o, sel);
        o.extend([12, 37]);
        int(&mut o, chr);
        o.push(17);
        int(&mut o, arr);
        o.extend([12, 36]);
        write_index(&[o])
    };
    let mut o = vec![1, 0, 4, 4];
    o.extend(write_index(&[b"Subset"]));
    let mut tail = write_index(&[&b"Adobe"[..], b"Identity"]);
    tail.extend_from_slice(d.get(gsubr..end)?);
    let base = o.len() + make_top(0, 0, 0, 0).len();
    let set = base + tail.len();
    tail.push(2);
    tail.extend(1u16.to_be_bytes());
    tail.extend((n as u16).saturating_sub(2).to_be_bytes());
    let sel = base + tail.len();
    tail.extend(fds);
    let chr = base + tail.len();
    tail.extend(write_index(&glyphs));
    let sources: Vec<&[Entry]> = if cid {
        fonts.iter().map(|f| &f[..]).collect()
    } else {
        vec![&top]
    };
    let mut out_fonts = vec![];
    for f in sources {
        let (size, off) = (arg(f, 18, 0)?, arg(f, 18, 1)?);
        let private = dict(d.get(off..off.checked_add(size)?)?)?;
        let mut p: Vec<u8> = private
            .iter()
            .filter(|e| e.op != 19)
            .flat_map(|e| e.raw)
            .copied()
            .collect();
        let subrs = match arg(&private, 19, 0) {
            Some(s) => {
                let s = off + s;
                d.get(s..index(d, s)?.1)?
            }
            None => &[],
        };
        if !subrs.is_empty() {
            let len = p.len() + 6;
            int(&mut p, len);
            p.push(19)
        }
        let mut font = if cid { keep(f, 1207) } else { vec![] };
        int(&mut font, p.len());
        int(&mut font, base + tail.len());
        font.push(18);
        out_fonts.push(font);
        tail.extend(p);
        tail.extend_from_slice(subrs);
    }
    let arr = base + tail.len();
    tail.extend(write_index(&out_fonts));
    o.extend(make_top(set, sel, chr, arr));
    o.extend(tail);
    Some(o)
}

#[test]
fn malformed_fonts_do_not_panic() {
    let junk: Vec<u8> = (0..600u32).map(|i| (i * 37 % 251) as u8).collect();
    for n in 0..junk.len() {
        let mut d = junk[..n].to_vec();
        if n > 3 {
            d[0] = 1;
            d[2] = 4
        }
        cff(&d, &[1, 2, 900]);
        let _ = clean(&d, |g| g);
        let t = Tables {
            head: d.clone(),
            hhea: d.clone(),
            maxp: d.clone(),
            hmtx: d.clone(),
            loca: d.clone(),
            glyf: d.clone(),
        };
        let s = |gid| Shape {
            gid,
            parts: vec![(3, 5, -5), (65535, 1, 1)],
        };
        subset(&t, &[s(1), s(7), s(65535), Shape::default()]);
    }
}
