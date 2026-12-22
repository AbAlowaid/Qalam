//! Replays a Direct2D command list as PDF content.
use super::{
    font::{outline, Fonts, Kind},
    geometry::*,
    image::Images,
    truetype::Shape,
    writer::*,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    fmt::Write as _,
    mem::ManuallyDrop,
    ops::Range,
    rc::Rc,
};
use warraq_ui::gfx::{scale, then, translate};
use windows::{
    core::{Interface, Ref, Result},
    Win32::{
        Foundation::E_NOTIMPL,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
    },
};
use windows_core::implement;
use windows_numerics::{Matrix3x2, Matrix4x4, Vector2};

enum Scope {
    Clip,
    Group { state: String },
}
/// Everything shared between pages plus the page being written.
pub struct Doc {
    pub w: Writer,
    pub fonts: Fonts,
    pub images: Images,
    pub gray: bool,
    ctx: ID2D1DeviceContext,
    /// Page content first, then one buffer per open opacity group.
    bufs: Vec<Buffer>,
    scopes: Vec<Scope>,
    /// Interned graphics states, patterns and masks.
    cache: HashMap<String, u32>,
    size: (f32, f32),
    page: Matrix3x2,
}
/// A resolved brush. Both operators select the same colour, for filling and for stroking.
struct Paint {
    fill: String,
    stroke: String,
    state: String,
}
type Stops = Vec<(f32, D2D1_COLOR_F)>;

impl Doc {
    pub fn new(ctx: ID2D1DeviceContext, gray: bool) -> Doc {
        Doc {
            w: Writer::new(),
            fonts: Fonts::default(),
            images: Images::default(),
            gray,
            ctx,
            bufs: vec![],
            scopes: vec![],
            cache: HashMap::new(),
            size: (0., 0.),
            page: IDENTITY,
        }
    }
    /// `page` maps DIPs to default user space.
    pub fn begin(&mut self, size: (f32, f32), page: Matrix3x2) {
        self.size = size;
        self.page = page;
        self.scopes.clear();
        self.bufs = vec![Buffer::default()];
        let m = matrix(&page);
        self.buf().s.push_str(&format!("{m}cm\n"));
    }
    pub fn end(&mut self) -> (String, Resources) {
        while !self.scopes.is_empty() {
            self.pop()
        }
        self.bufs.pop().unwrap_or_default().finish()
    }
    pub fn buf(&mut self) -> &mut Buffer {
        self.bufs.last_mut().expect("page started")
    }
    fn intern(&mut self, body: String) -> u32 {
        if let Some(id) = self.cache.get(&body) {
            return *id;
        }
        let id = self.w.add(&body);
        self.cache.insert(body, id);
        id
    }
    fn state(&mut self, alpha: f32, mask: Option<u32>) -> String {
        if alpha >= 0.9995 && mask.is_none() && self.buf().plain() {
            return String::new();
        }
        let a = nums(&[alpha.clamp(0., 1.)], 3);
        let m = mask.map_or("/None".into(), |m| {
            format!("<</Type/Mask/S/Luminosity/G {m} 0 R>>")
        });
        let id = self.intern(format!("<</Type/ExtGState/ca {a}/CA {a}/SMask{m}>>"));
        self.buf().res.add('G', id);
        format!("/G{id} gs")
    }
    fn color(&self, c: &D2D1_COLOR_F) -> [f32; 3] {
        if self.gray {
            [c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722; 3]
        } else {
            [c.r, c.g, c.b]
        }
    }
    fn paint(&mut self, brush: Option<&ID2D1Brush>, t: &Matrix3x2) -> Result<Paint> {
        let brush = brush.ok_or(E_NOTIMPL)?;
        let opacity = unsafe { brush.GetOpacity() };
        if let Ok(b) = brush.cast::<ID2D1SolidColorBrush>() {
            let c = unsafe { b.GetColor() };
            let [r, g, b] = self.color(&c);
            let (v, f, s) = if r == g && g == b {
                (nums(&[r], 4), "g", "G")
            } else {
                (nums(&[r, g, b], 4), "rg", "RG")
            };
            return Ok(Paint {
                fill: format!("{v}{f}"),
                stroke: format!("{v}{s}"),
                state: self.state(opacity * c.a, None),
            });
        }
        let mut bt = IDENTITY;
        unsafe { brush.GetTransform(&mut bt) };
        let m = then(bt, *t);
        let (stops, coords, kind, m) = if let Ok(b) = brush.cast::<ID2D1LinearGradientBrush>() {
            unsafe {
                let v = b.vtable();
                let (a, z) = (point(&b, v.GetStartPoint), point(&b, v.GetEndPoint));
                (
                    stops(&b.GetGradientStopCollection()?),
                    nums(&[a.X, a.Y, z.X, z.Y], 4),
                    2,
                    m,
                )
            }
        } else if let Ok(b) = brush.cast::<ID2D1RadialGradientBrush>() {
            unsafe {
                let v = b.vtable();
                let (c, o) = (point(&b, v.GetCenter), point(&b, v.GetGradientOriginOffset));
                let (rx, ry) = (b.GetRadiusX().max(1e-3), b.GetRadiusY().max(1e-3));
                (
                    stops(&b.GetGradientStopCollection()?),
                    nums(&[o.X / rx, o.Y / ry, 0., 0., 0., 1.], 5),
                    3,
                    then(then(scale(rx, ry), translate(c.X, c.Y)), m),
                )
            }
        } else {
            return Err(E_NOTIMPL.into());
        };
        let Some(first) = stops.first().copied() else {
            return Err(E_NOTIMPL.into());
        };
        let colors: Vec<_> = stops
            .iter()
            .map(|s| (s.0, self.color(&s.1).to_vec()))
            .collect();
        let shading = format!(
            "<</ShadingType {kind}/ColorSpace/DeviceRGB/Coords[{coords}]/Extend[true true]/Function {}>>",
            function(&colors)
        );
        // Pattern space is the initial space of the page or of the enclosing group.
        let pm = if self.bufs.len() == 1 {
            then(m, self.page)
        } else {
            m
        };
        let id = self.intern(format!(
            "<</Type/Pattern/PatternType 2/Matrix[{}]/Shading {shading}>>",
            matrix(&pm)
        ));
        self.buf().res.add('P', id);
        let state = if stops.iter().all(|s| (s.1.a - first.1.a).abs() < 0.002) {
            self.state(opacity * first.1.a, None)
        } else {
            let alphas: Vec<_> = stops.iter().map(|s| (s.0, vec![s.1.a])).collect();
            let sh = format!(
                "<</ShadingType {kind}/ColorSpace/DeviceGray/Coords[{coords}]/Extend[true true]/Function {}>>",
                function(&alphas)
            );
            let key = format!("{sh}{}{:?}", matrix(&m), self.size);
            let mask = match self.cache.get(&key) {
                Some(id) => *id,
                None => {
                    let id = self.w.alloc();
                    let dict = format!("/Type/XObject/Subtype/Form/BBox[{}]/Group<</S/Transparency/CS/DeviceGray>>/Resources<</Shading<</S {sh}>>>>", self.bbox());
                    self.w
                        .stream(id, &dict, format!("{}cm /S sh", matrix(&m)).as_bytes());
                    self.cache.insert(key, id);
                    id
                }
            };
            self.state(opacity, Some(mask))
        };
        Ok(Paint {
            fill: format!("/Pattern cs/P{id} scn"),
            stroke: format!("/Pattern CS/P{id} SCN"),
            state,
        })
    }
    fn bbox(&self) -> String {
        nums(&[0., 0., self.size.0, self.size.1], 3)
    }
    fn use_fill(&mut self, p: &Paint) {
        let b = self.buf();
        b.set(Slot::State, p.state.clone());
        b.set(Slot::Fill, p.fill.clone());
    }
    fn clip(&mut self, path: &str, even_odd: bool) {
        let b = self.buf();
        b.save();
        // An empty path must clip everything away.
        b.s.push_str(if path.is_empty() {
            "0 0 0 0 re\n"
        } else {
            path
        });
        b.s.push_str(if even_odd { "W* n\n" } else { "W n\n" });
    }
    fn pop(&mut self) {
        match self.scopes.pop() {
            Some(Scope::Clip) => self.buf().restore(),
            Some(Scope::Group { state }) => {
                let (s, res) = self.bufs.pop().unwrap_or_default().finish();
                let id = self.w.alloc();
                let dict = format!(
                    "/Type/XObject/Subtype/Form/BBox[{}]/Group<</S/Transparency/I true>>/Resources{}",
                    self.bbox(),
                    res.dict()
                );
                self.w.stream(id, &dict, s.as_bytes());
                let b = self.buf();
                b.set(Slot::State, state);
                b.res.add('X', id);
                let _ = writeln!(b.s, "/X{id} Do");
            }
            None => {}
        }
    }
    /// Draws a picture whose unit square covers `dest` in the space of `t`.
    fn picture(&mut self, id: u32, dest: &D2D_RECT_F, t: &Matrix3x2, alpha: f32) {
        let state = self.state(alpha, None);
        let m = then(
            Matrix3x2 {
                M11: dest.right - dest.left,
                M12: 0.,
                M21: 0.,
                M22: dest.top - dest.bottom,
                M31: dest.left,
                M32: dest.bottom,
            },
            *t,
        );
        let b = self.buf();
        b.set(Slot::State, state);
        b.res.add('X', id);
        let _ = writeln!(b.s, "q {}cm/X{id} Do Q", matrix(&m));
    }
    fn fill_path(
        &mut self,
        path: &str,
        even_odd: bool,
        brush: Option<&ID2D1Brush>,
        t: &Matrix3x2,
    ) -> Result<()> {
        if path.is_empty() {
            return Ok(());
        }
        if let Some(b) = brush.and_then(|b| b.cast::<ID2D1BitmapBrush>().ok()) {
            return self.tiles(path, even_odd, &b, t);
        }
        let p = self.paint(brush, t)?;
        self.use_fill(&p);
        let b = self.buf();
        b.s.push_str(path);
        b.s.push_str(if even_odd { "f*\n" } else { "f\n" });
        Ok(())
    }
    /// Bitmap brush: repeats the picture across the clipped page area.
    fn tiles(
        &mut self,
        path: &str,
        even_odd: bool,
        b: &ID2D1BitmapBrush,
        t: &Matrix3x2,
    ) -> Result<()> {
        let (bmp, size, wrap, opacity, mut bt) = unsafe {
            let bmp = b.GetBitmap()?;
            let size = bmp.GetSize();
            let wrap = (b.GetExtendModeX(), b.GetExtendModeY());
            (bmp, size, wrap, b.GetOpacity(), IDENTITY)
        };
        unsafe { b.GetTransform(&mut bt) };
        let m = then(bt, *t);
        let det = m.M11 * m.M22 - m.M12 * m.M21;
        // Clamped edges have no PDF equivalent.
        if wrap.0 == D2D1_EXTEND_MODE_CLAMP
            || wrap.1 == D2D1_EXTEND_MODE_CLAMP
            || det.abs() < 1e-9
            || size.width <= 0.
            || size.height <= 0.
        {
            return Err(E_NOTIMPL.into());
        }
        let inv = then(
            translate(-m.M31, -m.M32),
            Matrix3x2 {
                M11: m.M22 / det,
                M12: -m.M12 / det,
                M21: -m.M21 / det,
                M22: m.M11 / det,
                M31: 0.,
                M32: 0.,
            },
        );
        let area = bounds(
            &inv,
            &D2D_RECT_F {
                left: 0.,
                top: 0.,
                right: self.size.0,
                bottom: self.size.1,
            },
        );
        let span = |a: f32, b: f32, s: f32| ((a / s).floor() as i32)..((b / s).ceil() as i32);
        let (xs, ys) = (
            span(area.left, area.right, size.width),
            span(area.top, area.bottom, size.height),
        );
        if xs.len().saturating_mul(ys.len()) > 20_000 {
            return Err(E_NOTIMPL.into());
        }
        let id = self
            .images
            .add(&self.ctx.clone(), &bmp, self.gray, &mut self.w)?;
        self.clip(path, even_odd);
        for y in ys {
            for x in xs.clone() {
                let flip = |i: i32, mode| mode == D2D1_EXTEND_MODE_MIRROR && i & 1 != 0;
                let (mut a, mut c) = (x as f32 * size.width, (x + 1) as f32 * size.width);
                let (mut d, mut e) = (y as f32 * size.height, (y + 1) as f32 * size.height);
                if flip(x, wrap.0) {
                    std::mem::swap(&mut a, &mut c)
                }
                if flip(y, wrap.1) {
                    std::mem::swap(&mut d, &mut e)
                }
                self.picture(
                    id,
                    &D2D_RECT_F {
                        left: a,
                        top: d,
                        right: c,
                        bottom: e,
                    },
                    &m,
                    opacity,
                )
            }
        }
        self.buf().restore();
        Ok(())
    }
    /// `path` builds the outline for a given matrix, so uniform transforms need no extra `cm`.
    fn stroke_path(
        &mut self,
        path: impl Fn(&Matrix3x2) -> Result<String>,
        brush: Option<&ID2D1Brush>,
        width: f32,
        style: Option<&ID2D1StrokeStyle>,
        t: &Matrix3x2,
    ) -> Result<()> {
        let p = self.paint(brush, t)?;
        let kind = style
            .and_then(|s| s.cast::<ID2D1StrokeStyle1>().ok())
            .map_or(D2D1_STROKE_TRANSFORM_TYPE_NORMAL, |s| unsafe {
                s.GetStrokeTransformType()
            });
        let uniform = similarity(t);
        let (k, direct) = if kind != D2D1_STROKE_TRANSFORM_TYPE_NORMAL {
            (1., true)
        } else {
            (uniform.unwrap_or(1.), uniform.is_some())
        };
        let hair = kind == D2D1_STROKE_TRANSFORM_TYPE_HAIRLINE;
        let width = if hair { 0. } else { width * k };
        let (mut cap, mut join, mut miter, mut dash) = (0, 0, 10., String::from("[]0 d"));
        if let Some(s) = style {
            unsafe {
                let mut pattern = vec![];
                let solid = match s.GetDashStyle() {
                    D2D1_DASH_STYLE_SOLID => true,
                    D2D1_DASH_STYLE_CUSTOM => {
                        pattern.resize(s.GetDashesCount() as usize, 0.);
                        s.GetDashes(&mut pattern);
                        false
                    }
                    d => {
                        pattern = match d {
                            D2D1_DASH_STYLE_DASH => vec![2., 2.],
                            D2D1_DASH_STYLE_DOT => vec![0., 2.],
                            D2D1_DASH_STYLE_DASH_DOT => vec![2., 2., 0., 2.],
                            _ => vec![2., 2., 0., 2., 0., 2.],
                        };
                        false
                    }
                };
                let caps = if solid {
                    s.GetStartCap()
                } else {
                    s.GetDashCap()
                };
                cap = match caps {
                    D2D1_CAP_STYLE_SQUARE => 2,
                    D2D1_CAP_STYLE_ROUND => 1,
                    _ => 0,
                };
                join = match s.GetLineJoin() {
                    D2D1_LINE_JOIN_ROUND => 1,
                    D2D1_LINE_JOIN_BEVEL => 2,
                    _ => 0,
                };
                miter = s.GetMiterLimit().max(1.);
                let unit = if hair { 1. } else { width };
                pattern.iter_mut().for_each(|d| *d = d.max(0.) * unit);
                if !solid && pattern.iter().sum::<f32>() > 0. {
                    dash = format!(
                        "[{}]{}d",
                        nums(&pattern, 3),
                        nums(&[(s.GetDashOffset() * unit).max(0.)], 3)
                    )
                }
            }
        }
        let body = path(if direct { t } else { &IDENTITY })?;
        if body.is_empty() {
            return Ok(());
        }
        let b = self.buf();
        b.set(Slot::State, p.state);
        b.set(Slot::Stroke, p.stroke);
        b.set(Slot::Width, format!("{}w", nums(&[width], 4)));
        b.set(Slot::Cap, format!("{cap} J"));
        b.set(Slot::Join, format!("{join} j"));
        b.set(Slot::Miter, format!("{}M", nums(&[miter], 3)));
        b.set(Slot::Dash, dash);
        if direct {
            b.s.push_str(&body);
            b.s.push_str("S\n")
        } else {
            let _ = writeln!(b.s, "q {}cm {body}S Q", matrix(t));
        }
        Ok(())
    }
    fn glyphs(
        &mut self,
        origin: &Vector2,
        run: &DWRITE_GLYPH_RUN,
        text: Option<&DWRITE_GLYPH_RUN_DESCRIPTION>,
        brush: Option<&ID2D1Brush>,
        t: &Matrix3x2,
    ) -> Result<()> {
        let n = run.glyphCount as usize;
        let Some(face) = run.fontFace.as_ref() else {
            return Ok(());
        };
        if n == 0 || run.glyphIndices.is_null() || run.fontEmSize <= 0. {
            return Ok(());
        }
        let gids = unsafe { std::slice::from_raw_parts(run.glyphIndices, n) };
        let size = run.fontEmSize;
        let rtl = run.bidiLevel & 1 != 0;
        let local = then(translate(origin.X, origin.Y), *t);
        let paint = self.paint(brush, t)?;
        self.use_fill(&paint);
        let fi = self.fonts.find(face, &mut self.w);
        let sideways = run.isSideways.as_bool();
        let kind = self.fonts.list[fi].kind;
        if sideways || kind == Kind::Ghost {
            // Rare enough that repeated curves are acceptable.
            let sink = PathSink::new(local, true);
            unsafe {
                face.GetGlyphRunOutline(
                    size,
                    run.glyphIndices,
                    (!run.glyphAdvances.is_null()).then_some(run.glyphAdvances),
                    (!run.glyphOffsets.is_null()).then_some(run.glyphOffsets),
                    run.glyphCount,
                    sideways,
                    rtl,
                    &sink.interface(),
                )?
            }
            let (p, _) = sink.take();
            if !p.is_empty() {
                let b = self.buf();
                b.s.push_str(&p);
                b.s.push_str("f\n")
            }
            if sideways {
                return Ok(());
            }
        }
        let clusters = clusters(n, text);
        // Pen positions along the baseline in reading order, then emitted left to right. PDF
        // readers expect visual order and restore the logical order of right-to-left text.
        let mut pen = 0.;
        let mut place = Vec::with_capacity(n);
        let font = &mut self.fonts.list[fi];
        for (i, gid) in gids.iter().enumerate() {
            let adv = if run.glyphAdvances.is_null() {
                font.width(*gid) / font.upem * size
            } else {
                unsafe { *run.glyphAdvances.add(i) }
            };
            let off = if run.glyphOffsets.is_null() {
                DWRITE_GLYPH_OFFSET::default()
            } else {
                unsafe { *run.glyphOffsets.add(i) }
            };
            let x = if rtl {
                pen -= adv;
                pen - off.advanceOffset
            } else {
                pen += adv;
                pen - adv + off.advanceOffset
            };
            place.push((x, off.ascenderOffset));
        }
        // A letter and its dots or marks become one shape, so readers cannot tear them apart.
        let unit = font.upem / size;
        let mut items: Vec<(Shape, f32, f32, &str)> = Vec::with_capacity(clusters.len());
        let mut loose = vec![];
        for (range, word) in &clusters {
            let (mut head, mut drawn) = (None::<usize>, 0);
            for i in range.clone().filter(|i| font.has(gids[*i])) {
                let (x, y) = place[i];
                let Some(h) = head else {
                    let shape = Shape {
                        gid: gids[i],
                        parts: vec![],
                    };
                    // PDFium and MuPDF reverse right-to-left text character by character, so a
                    // code there must stand for one character. The first draws everything and
                    // the others are empty.
                    let first = if rtl {
                        word.chars().next().map_or(0, char::len_utf8)
                    } else {
                        word.len()
                    };
                    items.push((shape, x, y, &word[..first]));
                    drawn = items.len() - 1;
                    for (k, c) in word[first..].char_indices() {
                        let k = first + k;
                        let empty = Shape {
                            gid: EMPTY,
                            parts: vec![],
                        };
                        items.push((empty, x, y, &word[k..k + c.len_utf8()]))
                    }
                    head = Some(i);
                    continue;
                };
                let (dx, dy) = ((x - place[h].0) * unit, (y - place[h].1) * unit);
                let parts = &mut items[drawn].0.parts;
                if kind == Kind::Cff || parts.len() > 12 || dx.abs().max(dy.abs()) > 32000. {
                    loose.push(i)
                } else {
                    parts.push((gids[i], dx.round() as i16, dy.round() as i16))
                }
            }
        }
        if rtl {
            // Spaces at either end stay in reading order for readers that follow the stream.
            let blank = |i: &(Shape, f32, f32, &str)| i.3.trim().is_empty();
            let a = items.iter().take_while(|i| blank(i)).count();
            let z = items.iter().rev().take_while(|i| blank(i)).count();
            if a < items.len() {
                let end = items.len() - z;
                items[a..end].reverse()
            }
        }
        for i in loose {
            let m = then(translate(place[i].0, -place[i].1), local);
            let p = outline(face, size, &[gids[i]], None, None, false, false, m)?;
            self.bufs
                .last_mut()
                .expect("page started")
                .s
                .push_str(&format!("{p}f\n"));
        }
        let Some(first) = items.first() else {
            return Ok(());
        };
        let start = first.1;
        let shear = if font.oblique { SHEAR } else { 0. };
        let (e, f) = map(&local, start, 0.);
        let mut tm = String::new();
        for v in [
            local.M11,
            local.M12,
            shear * local.M11 - local.M21,
            shear * local.M12 - local.M22,
        ] {
            num_to(&mut tm, v as f64, 5)
        }
        num(&mut tm, e);
        num(&mut tm, f);
        let mut out = String::from("BT\n");
        let (mut at, mut rise, mut open, mut current) = (start, 0., false, String::new());
        let wide = font.wide();
        let mut used = vec![];
        for (shape, x, y, word) in items {
            let gid = shape.gid;
            let (id, code) = font.code(shape, word, &mut self.w);
            let select = format!("/F{id} {}Tf\n", nums(&[size], 3));
            let turn = select != current;
            if open && (turn || (y - rise).abs() > 5e-4) {
                out.push_str(">]TJ\n");
                open = false
            }
            if turn {
                if current.is_empty() {
                    let _ = writeln!(out, "{select}{tm}Tm");
                } else {
                    out.push_str(&select)
                }
                used.push(id);
                current = select;
            }
            if (y - rise).abs() > 5e-4 {
                let _ = writeln!(out, "{}Ts", nums(&[y], 3));
                rise = y
            }
            // Positive values move left, in thousandths of the font size.
            let shift = ((at - x) / size * 1000.).round();
            if !open {
                out.push('[');
                if shift != 0. {
                    num(&mut out, shift)
                }
                out.push('<');
                open = true
            } else if shift != 0. {
                let _ = write!(out, ">{shift}<");
            }
            let _ = if wide {
                write!(out, "{code:04X}")
            } else {
                write!(out, "{code:02X}")
            };
            at += -shift / 1000. * size + font.width(gid) / font.upem * size;
        }
        if open {
            out.push_str(">]TJ\n")
        }
        if rise != 0. {
            out.push_str("0 Ts\n")
        }
        out.push_str("ET\n");
        let bold = font.bold;
        let b = self.buf();
        for id in used {
            b.res.add('F', id)
        }
        if bold {
            // Simulated bold thickens the outline by a fraction of the em, like DirectWrite.
            let k = (t.M11 * t.M22 - t.M12 * t.M21).abs().sqrt();
            b.set(Slot::Stroke, paint.stroke);
            b.set(Slot::Width, format!("{}w", nums(&[size * k * BOLD], 4)));
            b.set(Slot::Dash, "[]0 d".into());
            b.set(Slot::Join, "0 j".into());
            b.s.push_str("2 Tr\n")
        }
        b.s.push_str(&out);
        if bold {
            b.s.push_str("0 Tr\n")
        }
        Ok(())
    }
}
/// Glyph index no font has. It draws nothing and has no width.
const EMPTY: u16 = 0xFFFF;
/// Slant and emboldening DirectWrite applies when a family lacks the real style.
const SHEAR: f32 = 0.364;
const BOLD: f32 = 0.03;

/// Glyph ranges and the characters they stand for. Control characters and glyphs that only carry
/// them, such as line breaks, are left out.
fn clusters(n: usize, d: Option<&DWRITE_GLYPH_RUN_DESCRIPTION>) -> Vec<(Range<usize>, String)> {
    let Some(d) = d.filter(|d| !d.string.is_null() && !d.clusterMap.is_null()) else {
        return (0..n).map(|i| (i..i + 1, String::new())).collect();
    };
    let len = d.stringLength as usize;
    let (s, map) = unsafe {
        (
            std::slice::from_raw_parts(d.string.0, len),
            std::slice::from_raw_parts(d.clusterMap, len),
        )
    };
    let mut v = vec![];
    let mut i = 0;
    while i < len {
        let g = map[i] as usize;
        let mut j = i + 1;
        while j < len && map[j] as usize == g {
            j += 1
        }
        let end = if j < len { map[j] as usize } else { n }.min(n);
        let text: String = char::decode_utf16(s[i..j].iter().copied())
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .map(|c| if c == '\t' { ' ' } else { c })
            .filter(|c| {
                !c.is_control()
                    && !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{FFFC}')
            })
            .collect();
        i = j;
        if g < end && !text.is_empty() {
            v.push((g..end, text))
        }
    }
    v
}
type Getter = unsafe extern "system" fn(*mut c_void) -> Vector2;
/// C++ methods return structs through a hidden pointer after `this`. The windows crate declares these
/// getters as if the point came back in a register, which crashes, so call them with the real ABI.
unsafe fn point(b: &impl Interface, f: Getter) -> Vector2 {
    type Real = unsafe extern "system" fn(*mut c_void, *mut Vector2) -> *mut Vector2;
    let mut v = Vector2::default();
    unsafe { std::mem::transmute::<Getter, Real>(f)(b.as_raw(), &mut v) };
    v
}
unsafe fn stops(c: &ID2D1GradientStopCollection) -> Stops {
    let mut v = vec![D2D1_GRADIENT_STOP::default(); unsafe { c.GetGradientStopCount() } as usize];
    unsafe { c.GetGradientStops(&mut v) };
    v.sort_by(|a, b| a.position.total_cmp(&b.position));
    v.iter()
        .map(|s| (s.position.clamp(0., 1.), s.color))
        .collect()
}
/// Piecewise linear function of one input through the given points.
fn function(stops: &[(f32, Vec<f32>)]) -> String {
    let mut v = stops.to_vec();
    v[0].0 = v[0].0.min(1.);
    if v[0].0 > 0. {
        v.insert(0, (0., v[0].1.clone()))
    }
    if v[v.len() - 1].0 < 1. || v.len() == 1 {
        v.push((1., v[v.len() - 1].1.clone()))
    }
    // A hard edge has two stops at one place, but bounds must increase.
    v.dedup_by(|b, a| b.0 == a.0 && b.1 == a.1);
    let last = v.len() - 1;
    for i in 1..last {
        v[i].0 = v[i].0.max(v[i - 1].0 + 1e-5)
    }
    let part = |a: &[f32], b: &[f32]| {
        format!(
            "<</FunctionType 2/Domain[0 1]/N 1/C0[{}]/C1[{}]>>",
            nums(a, 4),
            nums(b, 4)
        )
    };
    if last == 1 {
        return part(&v[0].1, &v[1].1);
    }
    let parts: String = v.windows(2).map(|w| part(&w[0].1, &w[1].1)).collect();
    let bounds: Vec<f32> = v[1..last].iter().map(|s| s.0.min(0.99999)).collect();
    format!(
        "<</FunctionType 3/Domain[0 1]/Functions[{parts}]/Bounds[{}]/Encode[{}]>>",
        nums(&bounds, 5),
        "0 1 ".repeat(last)
    )
}
#[implement(ID2D1CommandSink)]
pub struct Sink {
    doc: Rc<RefCell<Doc>>,
    /// Placement of this command list on the page.
    base: Matrix3x2,
    now: Cell<Matrix3x2>,
}
impl Sink {
    pub fn over(doc: Rc<RefCell<Doc>>, base: Matrix3x2) -> ID2D1CommandSink {
        Sink {
            doc,
            base,
            now: Cell::new(base),
        }
        .into()
    }
}
#[allow(non_snake_case)]
impl ID2D1CommandSink_Impl for Sink_Impl {
    fn BeginDraw(&self) -> Result<()> {
        Ok(())
    }
    fn EndDraw(&self) -> Result<()> {
        Ok(())
    }
    fn SetAntialiasMode(&self, _: D2D1_ANTIALIAS_MODE) -> Result<()> {
        Ok(())
    }
    fn SetTags(&self, _: u64, _: u64) -> Result<()> {
        Ok(())
    }
    fn SetTextAntialiasMode(&self, _: D2D1_TEXT_ANTIALIAS_MODE) -> Result<()> {
        Ok(())
    }
    fn SetTextRenderingParams(&self, _: Ref<IDWriteRenderingParams>) -> Result<()> {
        Ok(())
    }
    fn SetTransform(&self, m: *const Matrix3x2) -> Result<()> {
        self.now.set(then(unsafe { *m }, self.base));
        Ok(())
    }
    fn SetPrimitiveBlend(&self, b: D2D1_PRIMITIVE_BLEND) -> Result<()> {
        if b == D2D1_PRIMITIVE_BLEND_SOURCE_OVER {
            Ok(())
        } else {
            Err(E_NOTIMPL.into())
        }
    }
    fn SetUnitMode(&self, m: D2D1_UNIT_MODE) -> Result<()> {
        if m == D2D1_UNIT_MODE_DIPS {
            Ok(())
        } else {
            Err(E_NOTIMPL.into())
        }
    }
    fn Clear(&self, c: *const D2D1_COLOR_F) -> Result<()> {
        let c = unsafe { *c };
        if c.a <= 0. {
            return Ok(());
        }
        let mut d = self.doc.borrow_mut();
        let v = nums(&d.color(&c), 4);
        let state = d.state(c.a, None);
        d.use_fill(&Paint {
            fill: format!("{v}rg"),
            stroke: String::new(),
            state,
        });
        let r = d.bbox();
        let _ = writeln!(d.buf().s, "{r}re f");
        Ok(())
    }
    fn DrawGlyphRun(
        &self,
        origin: &Vector2,
        run: *const DWRITE_GLYPH_RUN,
        text: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        brush: Ref<ID2D1Brush>,
        _: DWRITE_MEASURING_MODE,
    ) -> Result<()> {
        self.doc.borrow_mut().glyphs(
            origin,
            unsafe { &*run },
            unsafe { text.as_ref() },
            brush.as_ref(),
            &self.now.get(),
        )
    }
    fn DrawLine(
        &self,
        a: &Vector2,
        b: &Vector2,
        brush: Ref<ID2D1Brush>,
        width: f32,
        style: Ref<ID2D1StrokeStyle>,
    ) -> Result<()> {
        self.doc.borrow_mut().stroke_path(
            |m| {
                let (a, b) = (map(m, a.X, a.Y), map(m, b.X, b.Y));
                Ok(format!(
                    "{}m {}l\n",
                    nums(&[a.0, a.1], 3),
                    nums(&[b.0, b.1], 3)
                ))
            },
            brush.as_ref(),
            width,
            style.as_ref(),
            &self.now.get(),
        )
    }
    fn DrawGeometry(
        &self,
        g: Ref<ID2D1Geometry>,
        brush: Ref<ID2D1Brush>,
        width: f32,
        style: Ref<ID2D1StrokeStyle>,
    ) -> Result<()> {
        let g = g.ok()?;
        self.doc.borrow_mut().stroke_path(
            |m| Ok(path(g, m, false)?.0),
            brush.as_ref(),
            width,
            style.as_ref(),
            &self.now.get(),
        )
    }
    fn DrawRectangle(
        &self,
        r: *const D2D_RECT_F,
        brush: Ref<ID2D1Brush>,
        width: f32,
        style: Ref<ID2D1StrokeStyle>,
    ) -> Result<()> {
        let r = unsafe { &*r };
        self.doc.borrow_mut().stroke_path(
            |m| Ok(rect_path(m, r)),
            brush.as_ref(),
            width,
            style.as_ref(),
            &self.now.get(),
        )
    }
    fn DrawBitmap(
        &self,
        bitmap: Ref<ID2D1Bitmap>,
        dest: *const D2D_RECT_F,
        opacity: f32,
        _: D2D1_INTERPOLATION_MODE,
        src: *const D2D_RECT_F,
        perspective: *const Matrix4x4,
    ) -> Result<()> {
        if !perspective.is_null() {
            return Err(E_NOTIMPL.into());
        }
        let bitmap = bitmap.ok()?;
        let size = unsafe { bitmap.GetSize() };
        let full = D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: size.width,
            bottom: size.height,
        };
        let src = unsafe { src.as_ref() }.copied().unwrap_or(full);
        let dest = unsafe { dest.as_ref() }.copied().unwrap_or(D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: src.right - src.left,
            bottom: src.bottom - src.top,
        });
        let (sw, sh) = (src.right - src.left, src.bottom - src.top);
        if sw <= 0. || sh <= 0. {
            return Ok(());
        }
        let mut d = self.doc.borrow_mut();
        let d = &mut *d;
        let id = d.images.add(&d.ctx, bitmap, d.gray, &mut d.w)?;
        let t = self.now.get();
        if src == full {
            d.picture(id, &dest, &t, opacity);
            return Ok(());
        }
        let (kx, ky) = ((dest.right - dest.left) / sw, (dest.bottom - dest.top) / sh);
        let all = D2D_RECT_F {
            left: dest.left - src.left * kx,
            top: dest.top - src.top * ky,
            right: dest.left + (size.width - src.left) * kx,
            bottom: dest.top + (size.height - src.top) * ky,
        };
        d.clip(&rect_path(&t, &dest), false);
        d.picture(id, &all, &t, opacity);
        d.buf().restore();
        Ok(())
    }
    fn DrawImage(
        &self,
        image: Ref<ID2D1Image>,
        offset: *const Vector2,
        part: *const D2D_RECT_F,
        mode: D2D1_INTERPOLATION_MODE,
        composite: D2D1_COMPOSITE_MODE,
    ) -> Result<()> {
        let image = image.ok()?;
        if composite != D2D1_COMPOSITE_MODE_SOURCE_OVER {
            return Err(E_NOTIMPL.into());
        }
        let offset = unsafe { offset.as_ref() }.copied().unwrap_or_default();
        let part = unsafe { part.as_ref() };
        let origin = part.map_or((0., 0.), |p| (p.left, p.top));
        let t = then(
            translate(offset.X - origin.0, offset.Y - origin.1),
            self.now.get(),
        );
        if let Some(p) = part {
            let mut d = self.doc.borrow_mut();
            d.clip(&rect_path(&t, p), false);
        }
        let r = if let Ok(list) = image.cast::<ID2D1CommandList>() {
            unsafe { list.Stream(&Sink::over(self.doc.clone(), t)) }
        } else if let Ok(b) = image.cast::<ID2D1Bitmap>() {
            let mut d = self.doc.borrow_mut();
            let d = &mut *d;
            let _ = mode;
            d.images.add(&d.ctx, &b, d.gray, &mut d.w).map(|id| {
                let s = unsafe { b.GetSize() };
                let r = D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: s.width,
                    bottom: s.height,
                };
                d.picture(id, &r, &t, 1.)
            })
        } else {
            // Effects have no vector form. The page falls back to a picture.
            Err(E_NOTIMPL.into())
        };
        if part.is_some() {
            self.doc.borrow_mut().buf().restore()
        }
        r
    }
    fn DrawGdiMetafile(&self, _: Ref<ID2D1GdiMetafile>, _: *const Vector2) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn FillMesh(&self, _: Ref<ID2D1Mesh>, _: Ref<ID2D1Brush>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn FillOpacityMask(
        &self,
        _: Ref<ID2D1Bitmap>,
        _: Ref<ID2D1Brush>,
        _: *const D2D_RECT_F,
        _: *const D2D_RECT_F,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn FillGeometry(
        &self,
        g: Ref<ID2D1Geometry>,
        brush: Ref<ID2D1Brush>,
        opacity: Ref<ID2D1Brush>,
    ) -> Result<()> {
        if opacity.is_some() {
            return Err(E_NOTIMPL.into());
        }
        let t = self.now.get();
        let (p, even_odd) = path(g.ok()?, &t, true)?;
        self.doc
            .borrow_mut()
            .fill_path(&p, even_odd, brush.as_ref(), &t)
    }
    fn FillRectangle(&self, r: *const D2D_RECT_F, brush: Ref<ID2D1Brush>) -> Result<()> {
        let t = self.now.get();
        let p = rect_path(&t, unsafe { &*r });
        self.doc
            .borrow_mut()
            .fill_path(&p, false, brush.as_ref(), &t)
    }
    fn PushAxisAlignedClip(&self, r: *const D2D_RECT_F, _: D2D1_ANTIALIAS_MODE) -> Result<()> {
        let mut d = self.doc.borrow_mut();
        // Under rotation Direct2D clips to the bounding box.
        let p = rect_path(&IDENTITY, &bounds(&self.now.get(), unsafe { &*r }));
        d.clip(&p, false);
        d.scopes.push(Scope::Clip);
        Ok(())
    }
    fn PushLayer(&self, p: *const D2D1_LAYER_PARAMETERS1, _: Ref<ID2D1Layer>) -> Result<()> {
        let p = unsafe { &*p };
        let t = self.now.get();
        let mut d = self.doc.borrow_mut();
        let mask = |m: &ManuallyDrop<Option<ID2D1Geometry>>| -> Result<Option<(String, bool)>> {
            match &**m {
                Some(g) => Ok(Some(path(g, &then(p.maskTransform, t), true)?)),
                None => Ok(None),
            }
        };
        let mask = mask(&p.geometricMask)?;
        let state = match &*p.opacityBrush {
            Some(b) => {
                // Only the alpha of the brush counts.
                let paint = d.paint(Some(b), &t)?;
                if p.opacity < 0.9995 {
                    return Err(E_NOTIMPL.into());
                }
                Some(paint.state)
            }
            None if p.opacity < 0.9995 => Some(d.state(p.opacity, None)),
            None => None,
        };
        if let Some(state) = state {
            d.scopes.push(Scope::Group { state });
            d.bufs.push(Buffer::default());
        } else {
            d.scopes.push(Scope::Clip);
            d.buf().save();
        }
        // Clip inside the group or the saved state opened above, so PopLayer removes it.
        let b = d.buf();
        let area = &p.contentBounds;
        if area.right - area.left < 1e6 && area.bottom - area.top < 1e6 {
            b.s.push_str(&rect_path(&IDENTITY, &bounds(&t, area)));
            b.s.push_str("W n\n")
        }
        if let Some((m, even_odd)) = mask {
            b.s.push_str(if m.is_empty() { "0 0 0 0 re\n" } else { &m });
            b.s.push_str(if even_odd { "W* n\n" } else { "W n\n" })
        }
        Ok(())
    }
    fn PopAxisAlignedClip(&self) -> Result<()> {
        self.doc.borrow_mut().pop();
        Ok(())
    }
    fn PopLayer(&self) -> Result<()> {
        self.doc.borrow_mut().pop();
        Ok(())
    }
}
