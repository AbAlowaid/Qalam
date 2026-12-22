//! DirectWrite text layout addressed by UTF-8 byte offsets. Shapes Arabic, handles bidi and font fallback.
use crate::{
    gfx::{gfx, Painter, UI_FONT},
    theme::*,
};
use std::{ffi::c_void, ops::Range, sync::Arc};
use windows::{
    core::{implement, w, IUnknown, Interface, Ref, Result, BOOL, HSTRING},
    Win32::Graphics::{Direct2D::*, DirectWrite::*},
};
use windows_numerics::{Matrix3x2, Vector2};

/// Character formatting for one run. Sizes are DIPs (1 pt = 4/3 DIP).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Style {
    pub family: Arc<str>,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<Color>,
    pub highlight: Option<Color>,
    /// 1 superscript, -1 subscript.
    pub script: i8,
    /// Extra space after each character.
    pub spacing: f32,
    pub link: Option<Arc<str>>,
    /// Editor-defined inline object id at a U+FFFC character. 0 means text.
    pub object: u32,
}
impl Default for Style {
    fn default() -> Self {
        thread_local!(static UI: Arc<str> = UI_FONT.into());
        Style {
            family: UI.with(|f| f.clone()),
            size: 13.5,
            weight: 400,
            italic: false,
            underline: false,
            strike: false,
            color: None,
            highlight: None,
            script: 0,
            spacing: 0.,
            link: None,
            object: 0,
        }
    }
}
impl Style {
    pub fn ui(size: f32, weight: u16) -> Style {
        Style {
            size,
            weight,
            ..Default::default()
        }
    }
    pub fn new(family: &str, size: f32) -> Style {
        Style {
            family: family.into(),
            size,
            ..Default::default()
        }
    }
    pub fn color(self, c: Color) -> Style {
        Style {
            color: Some(c),
            ..self
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Align {
    /// Follows the paragraph direction.
    #[default]
    Start,
    Center,
    End,
    Justify,
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineSpace {
    Auto,
    /// Multiple of the natural line height.
    Times(f32),
    /// Exact DIPs.
    Exact(f32),
}
#[derive(Clone, Debug)]
pub struct Para {
    /// Wrap width. `f32::INFINITY` keeps one line.
    pub width: f32,
    pub align: Align,
    pub rtl: bool,
    pub wrap: bool,
    /// Single line with a trailing ellipsis when `wrap` is false.
    pub ellipsis: bool,
    pub space: LineSpace,
    pub tab: f32,
}
impl Default for Para {
    fn default() -> Self {
        Para {
            width: f32::INFINITY,
            align: Align::Start,
            rtl: false,
            wrap: false,
            ellipsis: false,
            space: LineSpace::Auto,
            tab: 0.,
        }
    }
}
/// Space reserved for an object at one character (use U+FFFC in the text).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inline {
    pub at: usize,
    pub w: f32,
    pub h: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub range: Range<usize>,
    pub y: f32,
    pub height: f32,
    pub baseline: f32,
    /// The line ends with a newline character.
    pub newline: bool,
}
#[implement(IDWriteInlineObject)]
struct Tag {
    color: Option<Color>,
    shift: f32,
    size: Option<(f32, f32)>,
}
#[allow(non_snake_case)]
impl IDWriteInlineObject_Impl for Tag_Impl {
    fn Draw(
        &self,
        _: *const c_void,
        _: Ref<IDWriteTextRenderer>,
        _: f32,
        _: f32,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn GetMetrics(&self) -> Result<DWRITE_INLINE_OBJECT_METRICS> {
        let (w, h) = self.size.unwrap_or_default();
        Ok(DWRITE_INLINE_OBJECT_METRICS {
            width: w,
            height: h,
            baseline: h,
            supportsSideways: false.into(),
        })
    }
    fn GetOverhangMetrics(&self) -> Result<DWRITE_OVERHANG_METRICS> {
        Ok(Default::default())
    }
    fn GetBreakConditions(
        &self,
        before: *mut DWRITE_BREAK_CONDITION,
        after: *mut DWRITE_BREAK_CONDITION,
    ) -> Result<()> {
        unsafe {
            *before = DWRITE_BREAK_CONDITION_NEUTRAL;
            *after = DWRITE_BREAK_CONDITION_NEUTRAL;
        }
        Ok(())
    }
}
#[implement(IDWriteTextRenderer)]
struct Renderer {
    painter: *const Painter,
    default: Color,
}
fn tag(e: &Ref<IUnknown>) -> (Option<Color>, f32) {
    e.as_ref()
        .and_then(|u| u.cast_object_ref::<Tag>().ok())
        .map_or((None, 0.), |t| (t.color, t.shift))
}
#[allow(non_snake_case)]
impl IDWritePixelSnapping_Impl for Renderer_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(false.into())
    }
    fn GetCurrentTransform(&self, _: *const c_void, m: *mut DWRITE_MATRIX) -> Result<()> {
        let t: Matrix3x2 = unsafe { &*self.painter }.transform();
        unsafe {
            *m = DWRITE_MATRIX {
                m11: t.M11,
                m12: t.M12,
                m21: t.M21,
                m22: t.M22,
                dx: t.M31,
                dy: t.M32,
            }
        }
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(unsafe { &*self.painter }.scale())
    }
}
#[allow(non_snake_case)]
impl IDWriteTextRenderer_Impl for Renderer_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        mode: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        text: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        effect: Ref<IUnknown>,
    ) -> Result<()> {
        let p = unsafe { &*self.painter };
        let (c, shift) = tag(&effect);
        unsafe {
            p.ctx.DrawGlyphRun(
                Vector2 { X: x, Y: y - shift },
                run,
                // PDF export and printing need the characters behind the glyphs.
                (!text.is_null()).then_some(text),
                p.brush(c.unwrap_or(self.default)),
                mode,
            )
        }
        Ok(())
    }
    fn DrawUnderline(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        u: *const DWRITE_UNDERLINE,
        effect: Ref<IUnknown>,
    ) -> Result<()> {
        let u = unsafe { &*u };
        self.rule(x, y + u.offset, u.width, u.thickness, effect)
    }
    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        s: *const DWRITE_STRIKETHROUGH,
        effect: Ref<IUnknown>,
    ) -> Result<()> {
        let s = unsafe { &*s };
        self.rule(x, y + s.offset, s.width, s.thickness, effect)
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
impl Renderer {
    fn rule(&self, x: f32, y: f32, w: f32, h: f32, effect: Ref<IUnknown>) -> Result<()> {
        let p = unsafe { &*self.painter };
        let (c, shift) = tag(&effect);
        p.fill(
            rect(x, y - shift, w, h.max(p.px())),
            c.unwrap_or(self.default),
        );
        Ok(())
    }
}
#[derive(Clone)]
pub struct TextLayout {
    inner: IDWriteTextLayout,
    len: usize,
    /// Byte offset of each UTF-16 unit, omitted for ASCII.
    map: Option<Arc<[u32]>>,
    highlights: Vec<(Range<usize>, Color)>,
    lines: Arc<[Line]>,
    pub width: f32,
    pub height: f32,
    /// Ink start inside the wrap width.
    pub left: f32,
}
fn hr<T>(r: Result<T>) {
    debug_assert!(r.is_ok(), "{:?}", r.err());
}
impl TextLayout {
    /// `runs` cover the text in order as (byte length, style). Missing coverage repeats the last style.
    pub fn new(text: &str, runs: &[(usize, Style)], para: &Para) -> TextLayout {
        Self::with_inline(text, runs, para, &[])
    }
    pub fn plain(text: &str, style: &Style, para: &Para) -> TextLayout {
        Self::new(text, &[(text.len(), style.clone())], para)
    }
    pub fn with_inline(
        text: &str,
        runs: &[(usize, Style)],
        para: &Para,
        inline: &[Inline],
    ) -> TextLayout {
        let g = gfx();
        let fallback;
        let runs = if runs.is_empty() {
            fallback = [(text.len(), Style::default())];
            &fallback[..]
        } else {
            runs
        };
        let u: Vec<u16> = text.encode_utf16().collect();
        let map = (!text.is_ascii()).then(|| {
            let mut m = Vec::with_capacity(u.len() + 1);
            for (i, c) in text.char_indices() {
                for _ in 0..c.len_utf16() {
                    m.push(i as u32)
                }
            }
            m.push(text.len() as u32);
            Arc::from(m)
        });
        let first = &runs[0].1;
        let size_of = |s: &Style| s.size.clamp(0.5, 4000.) * if s.script != 0 { 0.62 } else { 1. };
        unsafe {
            let fmt =
                g.dw.CreateTextFormat(
                    &HSTRING::from(&*first.family),
                    g.collection_for(&first.family).as_ref(),
                    DWRITE_FONT_WEIGHT(first.weight.clamp(1, 999) as i32),
                    if first.italic {
                        DWRITE_FONT_STYLE_ITALIC
                    } else {
                        DWRITE_FONT_STYLE_NORMAL
                    },
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_of(first),
                    w!("ar"),
                )
                .expect("text format");
            hr(fmt.SetReadingDirection(if para.rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            }));
            hr(fmt.SetWordWrapping(if para.wrap && para.width.is_finite() {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            }));
            if para.ellipsis {
                if let Ok(sign) = g.dw.CreateEllipsisTrimmingSign(&fmt) {
                    hr(fmt.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &sign,
                    ));
                }
            }
            if para.tab > 0. {
                hr(fmt.SetIncrementalTabStop(para.tab))
            }
            let align = |a: Align| match a {
                Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Justify => DWRITE_TEXT_ALIGNMENT_JUSTIFIED,
                Align::Left if para.rtl => DWRITE_TEXT_ALIGNMENT_TRAILING,
                Align::Right if !para.rtl => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            };
            let finite = para.width.is_finite();
            if finite {
                hr(fmt.SetTextAlignment(align(para.align)));
            }
            let mut width = if finite { para.width.max(1.) } else { 100_000. };
            let inner =
                g.dw.CreateTextLayout(&u, &fmt, width, 1e6)
                    .expect("text layout");
            let mut me = TextLayout {
                inner,
                len: text.len(),
                map,
                highlights: vec![],
                lines: Arc::new([]),
                width: 0.,
                height: 0.,
                left: 0.,
            };
            let mut at = 0;
            for (i, (n, s)) in runs.iter().enumerate() {
                let end = if i + 1 == runs.len() {
                    text.len()
                } else {
                    (at + n).min(text.len())
                };
                if end <= at {
                    continue;
                }
                let a = me.to16(at);
                let r = DWRITE_TEXT_RANGE {
                    startPosition: a,
                    length: me.to16(end) - a,
                };
                let l = &me.inner;
                if i > 0 {
                    if s.family != first.family {
                        // A null collection means the system one.
                        hr(l.SetFontCollection(g.collection_for(&s.family).as_ref(), r));
                        hr(l.SetFontFamilyName(&HSTRING::from(&*s.family), r));
                    }
                    if size_of(s) != size_of(first) {
                        hr(l.SetFontSize(size_of(s), r));
                    }
                    if s.weight != first.weight {
                        hr(l.SetFontWeight(DWRITE_FONT_WEIGHT(s.weight.clamp(1, 999) as i32), r));
                    }
                    if s.italic != first.italic {
                        hr(l.SetFontStyle(
                            if s.italic {
                                DWRITE_FONT_STYLE_ITALIC
                            } else {
                                DWRITE_FONT_STYLE_NORMAL
                            },
                            r,
                        ));
                    }
                }
                if s.underline {
                    hr(l.SetUnderline(true, r))
                }
                if s.strike {
                    hr(l.SetStrikethrough(true, r))
                }
                if s.spacing != 0. {
                    if let Ok(l1) = l.cast::<IDWriteTextLayout1>() {
                        hr(l1.SetCharacterSpacing(0., s.spacing, 0., r))
                    }
                }
                if s.color.is_some() || s.script != 0 {
                    let t: IDWriteInlineObject = Tag {
                        color: s.color,
                        shift: s.size
                            * match s.script {
                                1.. => 0.36,
                                0 => 0.,
                                _ => -0.14,
                            },
                        size: None,
                    }
                    .into();
                    hr(l.SetDrawingEffect(&t, r))
                }
                if let Some(h) = s.highlight {
                    me.highlights.push((at..end, h))
                }
                at = end;
            }
            for o in inline {
                let a = me.to16(o.at);
                let t: IDWriteInlineObject = Tag {
                    color: None,
                    shift: 0.,
                    size: Some((o.w, o.h)),
                }
                .into();
                hr(me.inner.SetInlineObject(
                    &t,
                    DWRITE_TEXT_RANGE {
                        startPosition: a,
                        length: 1,
                    },
                ));
            }
            match para.space {
                LineSpace::Auto => {}
                LineSpace::Exact(h) => hr(me.inner.cast::<IDWriteTextFormat>().and_then(|f| {
                    f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, h, h * 0.8)
                })),
                LineSpace::Times(k) => {
                    if let Ok(l3) = me.inner.cast::<IDWriteTextLayout3>() {
                        hr(l3.SetLineSpacing(&DWRITE_LINE_SPACING {
                            method: DWRITE_LINE_SPACING_METHOD_PROPORTIONAL,
                            height: k,
                            baseline: k,
                            leadingBefore: 0.,
                            fontLineGapUsage: DWRITE_FONT_LINE_GAP_USAGE_DEFAULT,
                        }))
                    }
                }
            }
            if !finite {
                // Shrink the box so right-to-left text starts at x = 0.
                let mut m = DWRITE_TEXT_METRICS::default();
                hr(me.inner.GetMetrics(&mut m));
                width = m.widthIncludingTrailingWhitespace.ceil() + 1.;
                hr(me.inner.SetMaxWidth(width));
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            hr(me.inner.GetMetrics(&mut m));
            me.width = m.widthIncludingTrailingWhitespace;
            me.height = m.height;
            me.left = m.left;
            let mut raw = vec![DWRITE_LINE_METRICS::default(); m.lineCount.max(1) as usize];
            let mut n = 0;
            hr(me.inner.GetLineMetrics(Some(&mut raw), &mut n));
            let (mut at, mut y) = (0u32, 0.);
            me.lines = raw[..n as usize]
                .iter()
                .map(|l| {
                    let r = Line {
                        range: me.to8(at)..me.to8(at + l.length),
                        y,
                        height: l.height,
                        baseline: l.baseline,
                        newline: l.newlineLength > 0,
                    };
                    at += l.length;
                    y += l.height;
                    r
                })
                .collect();
            me
        }
    }
    fn to16(&self, b: usize) -> u32 {
        match &self.map {
            Some(m) => m.partition_point(|&v| (v as usize) < b) as u32,
            None => b.min(self.len) as u32,
        }
    }
    fn to8(&self, u: u32) -> usize {
        match &self.map {
            Some(m) => m.get(u as usize).map_or(self.len, |v| *v as usize),
            None => (u as usize).min(self.len),
        }
    }
    /// The DirectWrite layout, for exporters that need its glyph runs.
    pub fn raw(&self) -> &IDWriteTextLayout {
        &self.inner
    }
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }
    pub fn line_of(&self, byte: usize) -> usize {
        self.lines
            .iter()
            .position(|l| byte < l.range.end)
            .unwrap_or(self.lines.len().saturating_sub(1))
    }
    /// Caret box (zero width) for a byte offset.
    pub fn caret(&self, byte: usize) -> Rect {
        let i = self.to16(byte);
        let (mut x, mut y) = (0., 0.);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            hr(self
                .inner
                .HitTestTextPosition(i, false, &mut x, &mut y, &mut m))
        }
        rect(x, m.top, 0., m.height)
    }
    /// Nearest caret position to a point.
    pub fn hit(&self, p: Point) -> usize {
        self.hit_test(p).0
    }
    /// Nearest caret position, and whether the point is over a character.
    pub fn hit_test(&self, p: Point) -> (usize, bool) {
        let (mut trail, mut inside) = (BOOL(0), BOOL(0));
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            hr(self
                .inner
                .HitTestPoint(p.x, p.y, &mut trail, &mut inside, &mut m))
        }
        let i = m.textPosition + if trail.as_bool() { m.length } else { 0 };
        (self.to8(i), inside.as_bool())
    }
    /// Rectangles covering a byte range, several per line in mixed-direction text.
    pub fn range_rects(&self, r: Range<usize>) -> Vec<Rect> {
        if r.start >= r.end {
            return vec![];
        }
        let (a, b) = (self.to16(r.start), self.to16(r.end));
        let mut n = 0;
        let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); self.lines.len() * 2 + 4];
        unsafe {
            if self
                .inner
                .HitTestTextRange(a, b - a, 0., 0., Some(&mut v), &mut n)
                .is_err()
            {
                v.resize(n as usize + 1, Default::default());
                hr(self
                    .inner
                    .HitTestTextRange(a, b - a, 0., 0., Some(&mut v), &mut n));
            }
        }
        v[..(n as usize).min(v.len())]
            .iter()
            .map(|m| rect(m.left, m.top, m.width, m.height))
            .collect()
    }
    pub fn draw(&self, p: &Painter, at: Point, default: Color) {
        for (r, c) in &self.highlights {
            for q in self.range_rects(r.clone()) {
                p.fill(q.offset(at.x, at.y), *c)
            }
        }
        // The renderer only lives for this call, so the borrowed painter outlives it.
        let r: IDWriteTextRenderer = Renderer {
            painter: p,
            default,
        }
        .into();
        unsafe { hr(self.inner.Draw(None, &r, at.x, at.y)) }
    }
}
/// Direction of the first strong character.
pub fn first_strong(s: &str) -> Option<bool> {
    s.chars().find_map(|c| match c as u32 {
        0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x1e800..=0x1efff => {
            (!('\u{660}'..='\u{669}').contains(&c)).then_some(true)
        }
        _ if c.is_alphabetic() => Some(false),
        _ => None,
    })
}
#[allow(unused_imports)]
use ID2D1DeviceContext as _;
#[test]
fn mixed_text_metrics() {
    let s = "Warraq وَرَّاق end";
    let l = TextLayout::plain(s, &Style::ui(20., 400), &Para::default());
    assert!(l.width > 80. && l.height > 15.);
    assert_eq!(l.hit(pt(-5., 5.)), 0);
    assert_eq!(l.hit(pt(9999., 5.)), s.len());
    let c = l.caret(3);
    assert_eq!(l.hit(pt(c.x + 0.1, 5.)), 3);
    assert!(!l.range_rects(7..12).is_empty());
    let wrapped = TextLayout::plain(
        "one two three\nأربعة خمسة",
        &Style::ui(20., 400),
        &Para {
            width: 70.,
            wrap: true,
            ..Default::default()
        },
    );
    assert!(wrapped.lines().len() >= 4);
    assert_eq!(
        wrapped.lines().last().unwrap().range.end,
        "one two three\nأربعة خمسة".len()
    );
    assert_eq!(first_strong("12 وَ"), Some(true));
}
#[test]
fn bundled_fonts_render() {
    let g = gfx();
    for f in [
        "IBM Plex Sans Arabic",
        "Tinos",
        "Amiri",
        "Cairo",
        "Tajawal",
        "Noto Naskh Arabic",
        "Lateef",
    ] {
        assert!(g.has_font(f), "{f}")
    }
    let (_, _, px) = g
        .render(200., 60., 1.5, |p| {
            p.clear(Color::WHITE);
            let mut s = Style::new("Amiri", 30.);
            s.color = Some(rgb(0xff0000));
            p.text(
                &TextLayout::plain("وَرَّاق", &s, &Para::default()),
                pt(10., 5.),
                Color::BLACK,
            );
            p.icon("undo", rect(150., 10., 30., 30.), 20., rgb(0x0000ff));
        })
        .unwrap();
    assert!(px
        .as_chunks::<4>()
        .0
        .iter()
        .any(|c| c[2] > 200 && c[0] < 60));
    assert!(px
        .as_chunks::<4>()
        .0
        .iter()
        .any(|c| c[0] > 200 && c[2] < 60));
}
