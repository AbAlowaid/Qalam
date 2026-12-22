//! Embedded fonts. Each distinct (glyph, characters) pair gets its own code, so ToUnicode is exact
//! even when a shaped glyph stands for different characters in different words.
use super::{
    geometry,
    truetype::{cff, subset, Shape, Tables},
    writer::*,
};
use std::{collections::HashMap, fmt::Write as _};
use warraq_ui::gfx::scale;
use windows::{
    core::{Interface, Result, BOOL},
    Win32::Graphics::DirectWrite::*,
};
use windows_numerics::Matrix3x2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    TrueType,
    Cff,
    /// Outlines as a Type 3 font: variable fonts and formats PDF cannot embed.
    Outline,
    /// The font license forbids embedding. Pages get plain curves and this font keeps the text.
    Ghost,
}
pub struct Font {
    pub face: IDWriteFontFace,
    pub kind: Kind,
    pub bold: bool,
    pub oblique: bool,
    pub upem: f32,
    /// One font, or one per 255 glyphs for Type 3.
    ids: Vec<u32>,
    codes: HashMap<Shape, Vec<(Box<str>, u16)>>,
    list: Vec<(Shape, Box<str>)>,
    widths: HashMap<u16, f32>,
    glyphs: u16,
}
fn table(face: &IDWriteFontFace, tag: &[u8; 4]) -> Option<Vec<u8>> {
    let (mut p, mut n, mut ctx, mut ok) = (std::ptr::null_mut(), 0, std::ptr::null_mut(), BOOL(0));
    unsafe {
        face.TryGetFontTable(u32::from_le_bytes(*tag), &mut p, &mut n, &mut ctx, &mut ok)
            .ok()?;
        if !ok.as_bool() {
            return None;
        }
        let v =
            (!p.is_null()).then(|| std::slice::from_raw_parts(p as *const u8, n as usize).to_vec());
        face.ReleaseFontTable(ctx);
        v
    }
}
fn license(face: &IDWriteFontFace) -> u16 {
    table(face, b"OS/2")
        .and_then(|t| Some(u16::from_be_bytes([*t.get(8)?, *t.get(9)?])))
        .unwrap_or(0)
}
/// Restricted, or bitmaps only.
pub fn forbidden(fs_type: u16) -> bool {
    fs_type & 0x200 != 0 || fs_type & 0xE == 2
}
impl Font {
    fn new(face: &IDWriteFontFace, w: &mut Writer) -> Font {
        let mut m = DWRITE_FONT_METRICS::default();
        let sim = unsafe {
            face.GetMetrics(&mut m);
            face.GetSimulations()
        };
        let variable = face
            .cast::<IDWriteFontFace5>()
            .is_ok_and(|f| unsafe { f.HasVariations().as_bool() });
        let kind = if forbidden(license(face)) {
            Kind::Ghost
        } else if variable {
            Kind::Outline
        } else if table(face, b"glyf").is_some_and(|g| !g.is_empty()) {
            Kind::TrueType
        } else if table(face, b"CFF ").is_some_and(|t| cff(&t, &[0]).is_some()) {
            Kind::Cff
        } else {
            Kind::Outline
        };
        let embedded = matches!(kind, Kind::TrueType | Kind::Cff);
        Font {
            face: face.clone(),
            kind,
            // Outlines from DirectWrite already include simulated styles.
            bold: embedded && sim.0 & DWRITE_FONT_SIMULATIONS_BOLD.0 != 0,
            oblique: embedded && sim.0 & DWRITE_FONT_SIMULATIONS_OBLIQUE.0 != 0,
            upem: m.designUnitsPerEm.max(1) as f32,
            ids: vec![w.alloc()],
            codes: HashMap::new(),
            list: vec![],
            widths: HashMap::new(),
            glyphs: unsafe { face.GetGlyphCount() },
        }
    }
    pub fn has(&self, gid: u16) -> bool {
        gid < self.glyphs
    }
    fn embedded(&self) -> bool {
        matches!(self.kind, Kind::TrueType | Kind::Cff)
    }
    /// Advance in font units.
    pub fn width(&mut self, gid: u16) -> f32 {
        let face = &self.face;
        *self.widths.entry(gid).or_insert_with(|| {
            let mut m = DWRITE_GLYPH_METRICS::default();
            match unsafe { face.GetDesignGlyphMetrics(&gid, 1, &mut m, false) } {
                Ok(()) => m.advanceWidth as f32,
                Err(_) => 0.,
            }
        })
    }
    /// Font object and character code for a glyph.
    pub fn code(&mut self, shape: Shape, text: &str, w: &mut Writer) -> (u32, u16) {
        let known = self.codes.entry(shape.clone()).or_default();
        let n = match known.iter().find(|k| *k.0 == *text) {
            Some(k) => k.1,
            // All two-byte codes are taken. Draw correctly and give up this alternate spelling.
            None if self.list.len() >= 65534 => known.first().map_or(0, |k| k.1),
            None => {
                self.list.push((shape, text.into()));
                let n = self.list.len() as u16;
                known.push((text.into(), n));
                n
            }
        };
        if self.embedded() {
            return (self.ids[0], n);
        }
        let i = n.saturating_sub(1) as usize;
        while self.ids.len() <= i / 255 {
            self.ids.push(w.alloc())
        }
        (self.ids[i / 255], (i % 255 + 1) as u16)
    }
    pub fn wide(&self) -> bool {
        self.embedded()
    }
    fn name(&self, id: u32) -> String {
        let mut names = None;
        let mut ok = BOOL(0);
        let ps = self
            .face
            .cast::<IDWriteFontFace3>()
            .and_then(|f| unsafe {
                f.GetInformationalStrings(
                    DWRITE_INFORMATIONAL_STRING_POSTSCRIPT_NAME,
                    &mut names,
                    &mut ok,
                )?;
                let n = names.ok_or(windows::core::Error::empty())?;
                let mut b = vec![0u16; n.GetStringLength(0)? as usize + 1];
                n.GetString(0, &mut b)?;
                Ok(String::from_utf16_lossy(&b[..b.len() - 1]))
            })
            .unwrap_or_default();
        let ps: String = ps
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(60)
            .collect();
        let (mut tag, mut n) = (String::new(), id);
        for _ in 0..6 {
            tag.push((b'A' + (n % 26) as u8) as char);
            n /= 26
        }
        format!("{tag}+{}", if ps.is_empty() { "Font" } else { &ps })
    }
    pub fn finish(mut self, w: &mut Writer) {
        if self.list.is_empty() {
            // Only reachable when every glyph of the face was out of range.
            for id in &self.ids {
                w.object(*id, "null")
            }
        } else if self.embedded() {
            self.composite(w)
        } else {
            for i in 0..self.ids.len() {
                self.type3(i, w)
            }
        }
    }
    fn composite(&mut self, w: &mut Writer) {
        let gids: Vec<u16> = self.list.iter().map(|g| g.0.gid).collect();
        let k = 1000. / self.upem;
        let mut m = DWRITE_FONT_METRICS1::default();
        if let Ok(f) = self.face.cast::<IDWriteFontFace1>() {
            unsafe { f.GetMetrics(&mut m) }
        }
        let t = |tag: &[u8; 4]| table(&self.face, tag).unwrap_or_default();
        let (program, extra, sub) = if self.kind == Kind::Cff {
            let id = w.alloc();
            let data = cff(&t(b"CFF "), &gids).unwrap_or_default();
            w.stream(id, "/Subtype/CIDFontType0C", &data);
            (
                format!("/FontFile3 {id} 0 R"),
                String::new(),
                "CIDFontType0",
            )
        } else {
            let tables = Tables {
                head: t(b"head"),
                hhea: t(b"hhea"),
                maxp: t(b"maxp"),
                hmtx: t(b"hmtx"),
                loca: t(b"loca"),
                glyf: t(b"glyf"),
            };
            // The "no subsetting" license bit asks for the complete set of glyphs.
            let mut all: Vec<Shape> = self.list.iter().map(|g| g.0.clone()).collect();
            if license(&self.face) & 0x100 != 0 {
                all.extend((0..self.glyphs).map(|gid| Shape { gid, parts: vec![] }))
            }
            let (data, map) = subset(&tables, &all).unwrap_or_default();
            let id = w.alloc();
            w.stream(id, &format!("/Length1 {}", data.len()), &data);
            let mut m = vec![0, 0];
            for g in map.iter().take(gids.len()) {
                m.extend(g.to_be_bytes())
            }
            let cid = w.alloc();
            w.stream(cid, "", &m);
            (
                format!("/FontFile2 {id} 0 R"),
                format!("/CIDToGIDMap {cid} 0 R"),
                "CIDFontType2",
            )
        };
        let name = self.name(self.ids[0]);
        let b = &m;
        let boxed = nums(
            &[
                b.glyphBoxLeft as f32 * k,
                b.glyphBoxBottom as f32 * k,
                b.glyphBoxRight as f32 * k,
                b.glyphBoxTop as f32 * k,
            ],
            0,
        );
        let italic = unsafe { self.face.cast::<IDWriteFontFace3>().map(|f| f.GetStyle()) }
            .is_ok_and(|s| s != DWRITE_FONT_STYLE_NORMAL);
        let desc = w.add(&format!(
            "<</Type/FontDescriptor/FontName/{name}/Flags {}/FontBBox[{boxed}]/ItalicAngle {}/Ascent {:.0}/Descent -{:.0}/CapHeight {:.0}/StemV 80{program}>>",
            if italic { 4 | 64 } else { 4 },
            if italic { -12 } else { 0 },
            b.Base.ascent as f32 * k,
            b.Base.descent as f32 * k,
            b.Base.capHeight as f32 * k,
        ));
        let mut widths = String::new();
        for g in &gids {
            num_to(&mut widths, (self.width(*g) * k) as f64, 2)
        }
        let font = w.add(&format!(
            "<</Type/Font/Subtype/{sub}/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor {desc} 0 R/DW 0/W[1[{widths}]]{extra}>>"
        ));
        let uni = unicode(&self.list, true, w);
        w.object(self.ids[0], &format!("<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H/DescendantFonts[{font} 0 R]/ToUnicode {uni} 0 R>>"));
    }
    fn type3(&mut self, part: usize, w: &mut Writer) {
        let list: Vec<(Shape, Box<str>)> = self
            .list
            .iter()
            .skip(part * 255)
            .take(255)
            .cloned()
            .collect();
        let (mut procs, mut names, mut widths) = (String::new(), String::new(), String::new());
        let mut drawn: HashMap<&Shape, u32> = HashMap::new();
        for (i, (shape, _)) in list.iter().enumerate() {
            let adv = self.width(shape.gid);
            let id = *drawn.entry(shape).or_insert_with(|| {
                let mut body = format!("{adv} 0 d0\n");
                if self.kind == Kind::Outline {
                    let mut gids = vec![shape.gid];
                    let mut offsets = vec![DWRITE_GLYPH_OFFSET::default()];
                    for (g, x, y) in &shape.parts {
                        gids.push(*g);
                        offsets.push(DWRITE_GLYPH_OFFSET {
                            advanceOffset: *x as f32,
                            ascenderOffset: *y as f32,
                        })
                    }
                    let zero = vec![0f32; gids.len()];
                    let path = outline(
                        &self.face,
                        self.upem,
                        &gids,
                        Some(zero.as_ptr()),
                        Some(offsets.as_ptr()),
                        false,
                        false,
                        scale(1., -1.),
                    )
                    .unwrap_or_default();
                    // d1 lets the glyph take the current colour. The generous box never clips.
                    let r = self.upem * 8.;
                    body = format!("{adv} 0 -{r} -{r} {r} {r} d1\n{path}f\n");
                }
                let id = w.alloc();
                w.stream(id, "", body.as_bytes());
                id
            });
            let _ = write!(procs, "/g{} {id} 0 R", i + 1);
            let _ = write!(names, "/g{}", i + 1);
            let _ = write!(widths, "{adv} ");
        }
        let uni = unicode(&list, false, w);
        let k = nums(&[1. / self.upem], 8);
        w.object(
            self.ids[part],
            &format!(
                "<</Type/Font/Subtype/Type3/FontBBox[0 0 0 0]/FontMatrix[{k}0 0 {k}0 0]/Resources<<>>/FirstChar 1/LastChar {}/Widths[{widths}]/Encoding<</Type/Encoding/Differences[1{names}]>>/CharProcs<<{procs}>>/ToUnicode {uni} 0 R>>",
                list.len()
            ),
        );
    }
}
/// Glyph outlines placed by `m`. DirectWrite gives them with y pointing down.
#[allow(clippy::too_many_arguments)]
pub fn outline(
    face: &IDWriteFontFace,
    size: f32,
    gids: &[u16],
    advances: Option<*const f32>,
    offsets: Option<*const DWRITE_GLYPH_OFFSET>,
    sideways: bool,
    rtl: bool,
    m: Matrix3x2,
) -> Result<String> {
    let sink = geometry::PathSink::new(m, true);
    unsafe {
        face.GetGlyphRunOutline(
            size,
            gids.as_ptr(),
            advances,
            offsets,
            gids.len() as u32,
            sideways,
            rtl,
            &sink.interface(),
        )?
    }
    Ok(sink.take().0)
}
fn unicode(list: &[(Shape, Box<str>)], wide: bool, w: &mut Writer) -> u32 {
    let mut s = String::from("/CIDInit/ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def\n/CMapName/Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n");
    s.push_str(if wide { "<0000><FFFF>\n" } else { "<00><FF>\n" });
    s.push_str("endcodespacerange\n");
    let items: Vec<(usize, &str)> = list
        .iter()
        .enumerate()
        .map(|(i, g)| (i + 1, &*g.1))
        .collect();
    for block in items.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", block.len());
        for (code, text) in block {
            let _ = if wide {
                write!(s, "<{code:04X}><")
            } else {
                write!(s, "<{code:02X}><")
            };
            hex16(&mut s, if text.is_empty() { "\u{FFFD}" } else { text });
            s.push_str(">\n")
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict/CMap defineresource pop\nend\nend\n");
    let id = w.alloc();
    w.stream(id, "", s.as_bytes());
    id
}
#[derive(Default)]
pub struct Fonts {
    pub list: Vec<Font>,
    /// Interface pointers seen so far. The clones keep the addresses from being reused.
    seen: HashMap<usize, (IDWriteFontFace, usize)>,
}
impl Fonts {
    pub fn find(&mut self, face: &IDWriteFontFace, w: &mut Writer) -> usize {
        if let Some(f) = self.seen.get(&(face.as_raw() as usize)) {
            return f.1;
        }
        let same = |f: &Font| {
            face.cast::<IDWriteFontFace5>()
                .is_ok_and(|a| unsafe { a.Equals(&f.face).as_bool() })
        };
        let i = self.list.iter().position(same).unwrap_or_else(|| {
            self.list.push(Font::new(face, w));
            self.list.len() - 1
        });
        self.seen.insert(face.as_raw() as usize, (face.clone(), i));
        i
    }
}
