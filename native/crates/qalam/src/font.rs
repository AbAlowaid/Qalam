//! Fonts for PDF output: glyph runs from DirectWrite, TrueType subsets and Type0 font objects.
//! Knows nothing about pages, so it can be reused on its own.
use lopdf::{dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::c_void,
};
use warraq_ui::{path::Seg, text::TextLayout, theme::*};
use windows::{
    core::{implement, IUnknown, Interface, Ref, Result, BOOL},
    Win32::Graphics::{Direct2D::Common::*, DirectWrite::*},
};
use windows_numerics::Vector2;

/// Glyphs drawn with one face, already in visual positions.
pub struct Run {
    pub face: IDWriteFontFace,
    pub size: f32,
    pub oblique: bool,
    pub bold: bool,
    pub glyphs: Vec<Placed>,
}
#[derive(Clone, Debug)]
pub struct Placed {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    /// Text of the whole cluster on its first glyph, `None` on the others.
    pub text: Option<String>,
}
#[derive(Default)]
pub struct Shaped {
    pub runs: Vec<Run>,
    /// Underlines and strike lines.
    pub rules: Vec<Rect>,
}
#[implement(IDWriteTextRenderer)]
struct Collect(RefCell<Shaped>);
#[allow(non_snake_case)]
impl IDWritePixelSnapping_Impl for Collect_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }
    fn GetCurrentTransform(&self, _: *const c_void, m: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe {
            *m = DWRITE_MATRIX {
                m11: 1.,
                m22: 1.,
                ..Default::default()
            }
        }
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.)
    }
}
#[allow(non_snake_case)]
impl IDWriteTextRenderer_Impl for Collect_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        about: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: DirectWrite passes valid arrays of glyphCount and stringLength for this call.
        unsafe {
            let r = &*run;
            let n = r.glyphCount as usize;
            let Some(face) = r.fontFace.as_ref().filter(|_| n > 0) else {
                return Ok(());
            };
            let ids = std::slice::from_raw_parts(r.glyphIndices, n);
            let adv = std::slice::from_raw_parts(r.glyphAdvances, n);
            let off =
                (!r.glyphOffsets.is_null()).then(|| std::slice::from_raw_parts(r.glyphOffsets, n));
            let rtl = r.bidiLevel & 1 == 1;
            let mut text: Vec<Option<Vec<u16>>> = vec![None; n];
            if let Some(d) = about.as_ref().filter(|d| !d.clusterMap.is_null()) {
                let len = d.stringLength as usize;
                let s = std::slice::from_raw_parts(d.string.0, len);
                let map = std::slice::from_raw_parts(d.clusterMap, len);
                for (c, g) in s.iter().zip(map) {
                    if let Some(t) = text.get_mut(*g as usize) {
                        t.get_or_insert_with(Vec::new).push(*c)
                    }
                }
            }
            let mut pen = x;
            let mut glyphs = Vec::with_capacity(n);
            for i in 0..n {
                let o = off.map_or(DWRITE_GLYPH_OFFSET::default(), |o| o[i]);
                if rtl {
                    pen -= adv[i]
                }
                glyphs.push(Placed {
                    id: ids[i],
                    x: pen
                        + if rtl {
                            -o.advanceOffset
                        } else {
                            o.advanceOffset
                        },
                    y: y - o.ascenderOffset,
                    text: text[i].take().map(|t| String::from_utf16_lossy(&t)),
                });
                if !rtl {
                    pen += adv[i]
                }
            }
            let sim = face.GetSimulations().0;
            self.0.borrow_mut().runs.push(Run {
                face: face.clone(),
                size: r.fontEmSize,
                bold: sim & DWRITE_FONT_SIMULATIONS_BOLD.0 != 0,
                oblique: sim & DWRITE_FONT_SIMULATIONS_OBLIQUE.0 != 0,
                glyphs,
            });
        }
        Ok(())
    }
    fn DrawUnderline(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        u: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        let u = unsafe { &*u };
        self.0
            .borrow_mut()
            .rules
            .push(rect(x, y + u.offset, u.width, u.thickness));
        Ok(())
    }
    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        s: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        let s = unsafe { &*s };
        self.0
            .borrow_mut()
            .rules
            .push(rect(x, y + s.offset, s.width, s.thickness));
        Ok(())
    }
    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}
pub fn shape(l: &TextLayout) -> Shaped {
    let r: IDWriteTextRenderer = Collect(RefCell::default()).into();
    unsafe {
        let _ = l.raw().Draw(None, &r, 0., 0.);
        r.cast_object_ref::<Collect>()
            .map(|c| c.0.take())
            .unwrap_or_default()
    }
}
#[implement(ID2D1SimplifiedGeometrySink)]
struct Sink(RefCell<(Vec<Seg>, Point)>);
fn p(v: &Vector2, o: Point) -> Point {
    pt(v.X + o.x, v.Y + o.y)
}
#[allow(non_snake_case)]
impl ID2D1SimplifiedGeometrySink_Impl for Sink_Impl {
    fn SetFillMode(&self, _: D2D1_FILL_MODE) {}
    fn SetSegmentFlags(&self, _: D2D1_PATH_SEGMENT) {}
    fn BeginFigure(&self, at: &Vector2, _: D2D1_FIGURE_BEGIN) {
        let mut s = self.0.borrow_mut();
        let q = p(at, s.1);
        s.0.push(Seg::Move(q))
    }
    fn AddLines(&self, v: *const Vector2, n: u32) {
        let mut s = self.0.borrow_mut();
        for q in unsafe { std::slice::from_raw_parts(v, n as usize) } {
            let q = p(q, s.1);
            s.0.push(Seg::Line(q))
        }
    }
    fn AddBeziers(&self, v: *const D2D1_BEZIER_SEGMENT, n: u32) {
        let mut s = self.0.borrow_mut();
        for b in unsafe { std::slice::from_raw_parts(v, n as usize) } {
            let q = Seg::Cubic(p(&b.point1, s.1), p(&b.point2, s.1), p(&b.point3, s.1));
            s.0.push(q)
        }
    }
    fn EndFigure(&self, _: D2D1_FIGURE_END) {
        self.0.borrow_mut().0.push(Seg::Close)
    }
    fn Close(&self) -> Result<()> {
        Ok(())
    }
}
/// Letter shapes of a layout as paths.
pub fn outline(l: &TextLayout) -> Option<Vec<Seg>> {
    let sink: ID2D1SimplifiedGeometrySink = Sink(RefCell::new((vec![], pt(0., 0.)))).into();
    for r in shape(l).runs {
        for g in &r.glyphs {
            unsafe {
                sink.cast_object_ref::<Sink>().ok()?.0.borrow_mut().1 = pt(g.x, g.y);
                let zero = 0f32;
                r.face
                    .GetGlyphRunOutline(r.size, &g.id, Some(&zero), None, 1, false, false, &sink)
                    .ok()?;
            }
        }
    }
    let v = sink.cast_object_ref::<Sink>().ok()?.0.take().0;
    Some(v)
}
struct Face {
    face: IDWriteFontFace,
    id: ObjectId,
    used: BTreeMap<u16, String>,
    widths: HashMap<u16, f32>,
    upm: f32,
}
/// Collects the glyphs used by a document and writes each face once.
pub struct Book {
    /// Start of the resource names, unique per file so older names never clash.
    prefix: String,
    faces: Vec<Face>,
}
impl Book {
    pub fn new(prefix: String) -> Book {
        Book {
            prefix,
            faces: vec![],
        }
    }
    /// Index of a face and the object id its font dictionary will get.
    fn face(&mut self, doc: &mut Document, f: &IDWriteFontFace) -> usize {
        let same = |a: &IDWriteFontFace| {
            a.as_raw() == f.as_raw()
                || unsafe { a.GetIndex() == f.GetIndex() && file_key(a) == file_key(f) }
        };
        if let Some(i) = self.faces.iter().position(|x| same(&x.face)) {
            return i;
        }
        let mut m = DWRITE_FONT_METRICS::default();
        unsafe { f.GetMetrics(&mut m) };
        self.faces.push(Face {
            face: f.clone(),
            id: doc.new_object_id(),
            used: BTreeMap::new(),
            widths: HashMap::new(),
            upm: m.designUnitsPerEm.max(1) as f32,
        });
        self.faces.len() - 1
    }
    /// Content operators for shaped text in a y-down space. Adds fonts to `fonts`.
    pub fn show(
        &mut self,
        doc: &mut Document,
        s: &Shaped,
        fonts: &mut BTreeMap<String, ObjectId>,
        out: &mut String,
    ) {
        use std::fmt::Write;
        for r in &s.runs {
            let fi = self.face(doc, &r.face);
            let f = &mut self.faces[fi];
            let name = format!("{}F{fi}", self.prefix);
            fonts.insert(name.clone(), f.id);
            let ids: Vec<u16> = r.glyphs.iter().map(|g| g.id).collect();
            let mut dm = vec![DWRITE_GLYPH_METRICS::default(); ids.len()];
            unsafe {
                let _ = r.face.GetDesignGlyphMetrics(
                    ids.as_ptr(),
                    ids.len() as u32,
                    dm.as_mut_ptr(),
                    false,
                );
            }
            for (i, m) in ids.iter().zip(&dm) {
                f.widths
                    .insert(*i, (m.advanceWidth as f32 * 1000. / f.upm).round());
            }
            let _ = write!(out, "BT /{name} {} Tf ", num(r.size));
            if r.bold {
                let _ = write!(out, "2 Tr {} w ", num(r.size * 0.03));
            }
            let skew = if r.oblique { 0.333 } else { 0. };
            // Clusters stay together so replacement text covers all their glyphs.
            let mut groups: Vec<&[Placed]> = vec![];
            let mut a = 0;
            for i in 1..=r.glyphs.len() {
                if i == r.glyphs.len() || r.glyphs[i].text.is_some() {
                    groups.push(&r.glyphs[a..i]);
                    a = i
                }
            }
            groups.sort_by(|a, b| a[0].x.total_cmp(&b[0].x));
            let mut pen: Option<(f32, f32)> = None;
            let mut open = false;
            for g in groups {
                let text = g[0].text.clone().unwrap_or_default();
                let known = f.used.get(&g[0].id);
                let simple = g.len() == 1 && known.is_none_or(|t| *t == text);
                if !simple {
                    if open {
                        out.push_str("] TJ ");
                        open = false;
                        pen = None
                    }
                    let _ = write!(out, "/Span <</ActualText <FEFF");
                    for u in text.encode_utf16() {
                        let _ = write!(out, "{u:04X}");
                    }
                    out.push_str(">>> BDC ")
                }
                for (i, q) in g.iter().enumerate() {
                    let t = if i == 0 { &text[..] } else { "" };
                    f.used.entry(q.id).or_insert_with(|| t.to_owned());
                    let w = f.widths.get(&q.id).copied().unwrap_or(0.);
                    let near = pen.filter(|p| (p.1 - q.y).abs() < 0.01 && open);
                    match near {
                        Some((x, _)) => {
                            let k = (x - q.x) / r.size * 1000.;
                            if k.abs() > 0.5 {
                                let _ = write!(out, "{} ", num(k));
                            }
                        }
                        None => {
                            if open {
                                out.push_str("] TJ ")
                            }
                            let _ =
                                write!(out, "1 0 {} -1 {} {} Tm [", num(skew), num(q.x), num(q.y));
                            open = true
                        }
                    }
                    let _ = write!(out, "<{:04X}>", q.id);
                    pen = Some((q.x + w * r.size / 1000., q.y))
                }
                if !simple {
                    out.push_str("] TJ EMC ");
                    open = false;
                    pen = None
                }
            }
            if open {
                out.push_str("] TJ ")
            }
            out.push_str("ET\n");
            if r.bold {
                out.push_str("0 Tr\n")
            }
        }
    }
    pub fn finish(self, doc: &mut Document) -> std::result::Result<(), String> {
        for f in self.faces {
            write_face(doc, f)?
        }
        Ok(())
    }
}
unsafe fn file_key(f: &IDWriteFontFace) -> Option<Vec<u8>> {
    let mut n = 1;
    let mut file = None;
    f.GetFiles(&mut n, Some(&mut file)).ok()?;
    let (mut key, mut len) = (std::ptr::null_mut(), 0);
    file?.GetReferenceKey(&mut key, &mut len).ok()?;
    Some(std::slice::from_raw_parts(key as *const u8, len as usize).to_vec())
}
pub fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.into()
    }
}
fn table(f: &IDWriteFontFace, tag: &[u8; 4]) -> Option<Vec<u8>> {
    unsafe {
        let (mut data, mut size, mut ctx, mut ok) = (
            std::ptr::null_mut::<c_void>(),
            0u32,
            std::ptr::null_mut::<c_void>(),
            BOOL(0),
        );
        f.TryGetFontTable(
            u32::from_le_bytes(*tag),
            &mut data as *mut _ as _,
            &mut size,
            &mut ctx,
            &mut ok,
        )
        .ok()?;
        if !ok.as_bool() {
            return None;
        }
        let v = std::slice::from_raw_parts(data as *const u8, size as usize).to_vec();
        f.ReleaseFontTable(ctx);
        Some(v)
    }
}
fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
/// Packs tables into an sfnt file with correct checksums.
fn sfnt(kind: u32, mut t: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    t.sort_by_key(|x| x.0);
    let n = t.len() as u16;
    let top = 1u16 << (15 - n.leading_zeros() as u16);
    let sum = |b: &[u8]| {
        b.chunks(4).fold(0u32, |a, c| {
            let mut w = [0; 4];
            w[..c.len()].copy_from_slice(c);
            a.wrapping_add(u32::from_be_bytes(w))
        })
    };
    let mut out = vec![];
    out.extend(kind.to_be_bytes());
    for v in [n, top * 16, top.trailing_zeros() as u16, (n - top) * 16] {
        out.extend(v.to_be_bytes())
    }
    let mut at = 12 + 16 * n as usize;
    let mut head = 0;
    for (tag, b) in &mut t {
        if tag == b"head" && b.len() >= 12 {
            b[8..12].fill(0);
            head = at
        }
        out.extend(*tag);
        out.extend(sum(b).to_be_bytes());
        out.extend((at as u32).to_be_bytes());
        out.extend((b.len() as u32).to_be_bytes());
        at += b.len().next_multiple_of(4)
    }
    for (_, b) in &t {
        out.extend(b);
        out.resize(out.len().next_multiple_of(4), 0)
    }
    if head > 0 {
        let fix = 0xB1B0_AFBAu32.wrapping_sub(sum(&out));
        out[head + 8..head + 12].copy_from_slice(&fix.to_be_bytes())
    }
    out
}
/// Keeps glyph numbers and drops the outlines of unused glyphs.
fn subset(f: &IDWriteFontFace, used: &BTreeSet<u16>) -> Option<Vec<u8>> {
    let get = |t| table(f, t);
    let (mut head, mut maxp) = (get(b"head")?, get(b"maxp")?);
    let (mut hhea, hmtx) = (get(b"hhea")?, get(b"hmtx")?);
    let (glyf, loca) = (get(b"glyf")?, get(b"loca")?);
    let long = u16_at(&head, 50)? != 0;
    let total = u16_at(&maxp, 4)?;
    let span = |g: u16| -> Option<(usize, usize)> {
        let g = g as usize;
        let (a, b) = if long {
            (u32_at(&loca, g * 4)?, u32_at(&loca, g * 4 + 4)?)
        } else {
            (
                u16_at(&loca, g * 2)? as u32 * 2,
                u16_at(&loca, g * 2 + 2)? as u32 * 2,
            )
        };
        (a <= b && b as usize <= glyf.len()).then_some((a as usize, b as usize))
    };
    let mut keep: BTreeSet<u16> = used.iter().copied().filter(|g| *g < total).collect();
    keep.insert(0);
    let mut todo: Vec<u16> = keep.iter().copied().collect();
    while let Some(g) = todo.pop() {
        let (a, b) = span(g)?;
        let d = &glyf[a..b];
        if d.len() < 10 || u16_at(d, 0)? < 0x8000 {
            continue;
        }
        let mut i = 10;
        loop {
            let (flags, part) = (u16_at(d, i)?, u16_at(d, i + 2)?);
            if part < total && keep.insert(part) {
                todo.push(part)
            }
            i += 4 + if flags & 1 != 0 { 4 } else { 2 };
            i += match flags {
                f if f & 8 != 0 => 2,
                f if f & 0x40 != 0 => 4,
                f if f & 0x80 != 0 => 8,
                _ => 0,
            };
            if flags & 0x20 == 0 {
                break;
            }
        }
    }
    let count = *keep.last()? + 1;
    let (mut g2, mut l2) = (vec![], vec![]);
    for g in 0..count {
        l2.extend((g2.len() as u32).to_be_bytes());
        if keep.contains(&g) {
            let (a, b) = span(g)?;
            g2.extend(&glyf[a..b]);
            g2.resize(g2.len().next_multiple_of(4), 0)
        }
    }
    l2.extend((g2.len() as u32).to_be_bytes());
    head[50..52].copy_from_slice(&1u16.to_be_bytes());
    maxp[4..6].copy_from_slice(&count.to_be_bytes());
    let nh = u16_at(&hhea, 34)?;
    let mut m2 = vec![];
    for g in 0..count {
        let k = g.min(nh.checked_sub(1)?) as usize;
        m2.extend(hmtx.get(k * 4..k * 4 + 2)?);
        let side = if g < nh {
            g as usize * 4 + 2
        } else {
            nh as usize * 4 + (g - nh) as usize * 2
        };
        m2.extend(hmtx.get(side..side + 2).unwrap_or(&[0, 0]))
    }
    hhea[34..36].copy_from_slice(&count.to_be_bytes());
    let mut t = vec![
        (*b"head", head),
        (*b"maxp", maxp),
        (*b"hhea", hhea),
        (*b"hmtx", m2),
        (*b"glyf", g2),
        (*b"loca", l2),
    ];
    for k in [b"cvt ", b"fpgm", b"prep"] {
        if let Some(b) = get(k) {
            t.push((*k, b))
        }
    }
    Some(sfnt(0x10000, t))
}
fn write_face(doc: &mut Document, f: Face) -> std::result::Result<(), String> {
    let used: BTreeSet<u16> = f.used.keys().copied().collect();
    let mut m = DWRITE_FONT_METRICS::default();
    unsafe { f.face.GetMetrics(&mut m) };
    let k = |v: f32| (v * 1000. / f.upm).round() as i64;
    let post = table(&f.face, b"name")
        .and_then(|t| ps_name(&t))
        .unwrap_or_else(|| "Embedded".into());
    let base = format!("{}+{post}", tag(&used, &post));
    let head = table(&f.face, b"head").unwrap_or_default();
    let box_at = |i| u16_at(&head, i).map_or(0, |v| k(v as i16 as f32));
    let mut desc = dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => Object::Name(base.clone().into_bytes()),
        "Flags" => 4,
        "FontBBox" => vec![box_at(36).into(), box_at(38).into(), box_at(40).into(), box_at(42).into()],
        "ItalicAngle" => 0,
        "Ascent" => k(m.ascent as f32),
        "Descent" => -k(m.descent as f32),
        "CapHeight" => k(m.capHeight as f32),
        "StemV" => 80,
    };
    let sub;
    if let Some(b) = subset(&f.face, &used) {
        sub = "CIDFontType2";
        let mut s = Stream::new(dictionary! {"Length1" => b.len() as i64}, b);
        s.compress().map_err(|e| e.to_string())?;
        desc.set("FontFile2", doc.add_object(s))
    } else {
        // OpenType with PostScript outlines goes in whole.
        let b = table(&f.face, b"CFF ").ok_or("font")?;
        sub = "CIDFontType0";
        let mut s = Stream::new(dictionary! {"Subtype" => "CIDFontType0C"}, b);
        s.compress().map_err(|e| e.to_string())?;
        desc.set("FontFile3", doc.add_object(s))
    }
    let desc = doc.add_object(desc);
    let mut w: Vec<Object> = vec![];
    let mut last = None;
    for g in &used {
        let v = Object::Real(f.widths.get(g).copied().unwrap_or(0.) as f64);
        if last == g.checked_sub(1) && last.is_some() {
            if let Some(Object::Array(a)) = w.last_mut() {
                a.push(v)
            }
        } else {
            w.push((*g as i64).into());
            w.push(Object::Array(vec![v]))
        }
        last = Some(*g)
    }
    let mut cid = dictionary! {
        "Type" => "Font",
        "Subtype" => sub,
        "BaseFont" => Object::Name(base.clone().into_bytes()),
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::String(b"Adobe".to_vec(), StringFormat::Literal),
            "Ordering" => Object::String(b"Identity".to_vec(), StringFormat::Literal),
            "Supplement" => 0
        },
        "FontDescriptor" => desc,
        "DW" => 0,
        "W" => w,
    };
    if sub == "CIDFontType2" {
        cid.set("CIDToGIDMap", "Identity")
    }
    let cid = doc.add_object(cid);
    let mut u = Stream::new(dictionary! {}, to_unicode(&f.used).into_bytes());
    u.compress().map_err(|e| e.to_string())?;
    let u = doc.add_object(u);
    doc.objects.insert(
        f.id,
        dictionary! {
            "Type" => "Font",
            "Subtype" => "Type0",
            "BaseFont" => Object::Name(base.into_bytes()),
            "Encoding" => "Identity-H",
            "DescendantFonts" => vec![cid.into()],
            "ToUnicode" => u,
        }
        .into(),
    );
    Ok(())
}
fn tag(used: &BTreeSet<u16>, name: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (used, name).hash(&mut h);
    let mut v = h.finish();
    (0..6)
        .map(|_| {
            let c = (b'A' + (v % 26) as u8) as char;
            v /= 26;
            c
        })
        .collect()
}
/// PostScript name from the name table.
fn ps_name(t: &[u8]) -> Option<String> {
    let (n, base) = (u16_at(t, 2)? as usize, u16_at(t, 4)? as usize);
    for i in 0..n {
        let r = 6 + i * 12;
        if u16_at(t, r + 6)? != 6 {
            continue;
        }
        let (len, off) = (u16_at(t, r + 8)? as usize, u16_at(t, r + 10)? as usize);
        let s: String = t
            .get(base + off..base + off + len)?
            .iter()
            .filter(|c| c.is_ascii_graphic() && !b"()<>[]{}/%#".contains(c))
            .map(|c| *c as char)
            .collect();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}
fn to_unicode(used: &BTreeMap<u16, String>) -> String {
    use std::fmt::Write;
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo <</Registry (Adobe) /Ordering (UCS) /Supplement 0>> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let rows: Vec<_> = used.iter().filter(|x| !x.1.is_empty()).collect();
    for c in rows.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", c.len());
        for (g, t) in c {
            let _ = write!(s, "<{g:04X}> <");
            for u in t.encode_utf16() {
                let _ = write!(s, "{u:04X}");
            }
            s.push_str(">\n")
        }
        s.push_str("endbfchar\n")
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}
