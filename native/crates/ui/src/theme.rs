//! Geometry, colour and the paper-and-ink tokens from css/warraq.css.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> Point {
        pt(self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom()
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        rect(
            self.x + dx,
            self.y + dy,
            (self.w - 2. * dx).max(0.),
            (self.h - 2. * dy).max(0.),
        )
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(
            x,
            y,
            (self.right().min(o.right()) - x).max(0.),
            (self.bottom().min(o.bottom()) - y).max(0.),
        )
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        rect(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// Splits off a strip and returns (strip, rest).
    pub fn top(&self, h: f32) -> (Rect, Rect) {
        let h = h.min(self.h);
        (
            rect(self.x, self.y, self.w, h),
            rect(self.x, self.y + h, self.w, self.h - h),
        )
    }
    pub fn bottom_strip(&self, h: f32) -> (Rect, Rect) {
        let h = h.min(self.h);
        (
            rect(self.x, self.bottom() - h, self.w, h),
            rect(self.x, self.y, self.w, self.h - h),
        )
    }
    pub fn left(&self, w: f32) -> (Rect, Rect) {
        let w = w.min(self.w);
        (
            rect(self.x, self.y, w, self.h),
            rect(self.x + w, self.y, self.w - w, self.h),
        )
    }
    pub fn right_strip(&self, w: f32) -> (Rect, Rect) {
        let w = w.min(self.w);
        (
            rect(self.right() - w, self.y, w, self.h),
            rect(self.x, self.y, self.w - w, self.h),
        )
    }
    /// Strip at the reading start (left in English, right in Arabic) and the rest.
    pub fn start(&self, w: f32, rtl: bool) -> (Rect, Rect) {
        if rtl {
            self.right_strip(w)
        } else {
            self.left(w)
        }
    }
    pub fn end(&self, w: f32, rtl: bool) -> (Rect, Rect) {
        self.start(w, !rtl)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const CLEAR: Color = rgb(0xffffff).alpha(0.);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color {
            r: m(self.r, o.r),
            g: m(self.g, o.g),
            b: m(self.b, o.b),
            a: m(self.a, o.a),
        }
    }
    pub fn to_rgb(self) -> u32 {
        let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
        b(self.r) << 16 | b(self.g) << 8 | b(self.b)
    }
    pub fn hex(self) -> String {
        format!("{:06X}", self.to_rgb())
    }
    /// Accepts RRGGBB, #RRGGBB, AARRGGBB and RGB.
    pub fn parse(s: &str) -> Option<Color> {
        let s = s.trim().trim_start_matches('#');
        if !s.is_ascii() {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        match s.len() {
            6 | 8 => Some(rgb(v & 0xffffff)),
            3 => Some(rgb((v >> 8 & 15) * 0x110000
                + (v >> 4 & 15) * 0x1100
                + (v & 15) * 0x11)),
            _ => None,
        }
    }
    pub fn luminance(self) -> f32 {
        let l = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * l(self.r) + 0.7152 * l(self.g) + 0.0722 * l(self.b)
    }
}
pub const fn rgb(v: u32) -> Color {
    Color {
        r: (v >> 16 & 255) as f32 / 255.,
        g: (v >> 8 & 255) as f32 / 255.,
        b: (v & 255) as f32 / 255.,
        a: 1.,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Warraq,
    Qalam,
    Daftar,
    Midad,
    Minbar,
}
impl Tool {
    pub const EDITORS: [Tool; 4] = [Tool::Qalam, Tool::Daftar, Tool::Midad, Tool::Minbar];
    pub fn name(self, ar: bool) -> &'static str {
        match (self, ar) {
            (Tool::Warraq, false) => "Warraq",
            (Tool::Warraq, true) => "وَرَّاق",
            (Tool::Qalam, false) => "Qalam",
            (Tool::Qalam, true) => "قلم",
            (Tool::Daftar, false) => "Daftar",
            (Tool::Daftar, true) => "دفتر",
            (Tool::Midad, false) => "Midad",
            (Tool::Midad, true) => "مداد",
            (Tool::Minbar, false) => "Minbar",
            (Tool::Minbar, true) => "منبر",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub paper: Color,
    pub paper2: Color,
    pub paper3: Color,
    pub desk: Color,
    pub raised: Color,
    pub line: Color,
    pub line_strong: Color,
    pub ink: Color,
    pub ink2: Color,
    pub ink3: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub accent_soft: Color,
    pub accent_line: Color,
    pub ok: Color,
    pub warn: Color,
    pub bad: Color,
}
impl Theme {
    pub fn get(tool: Tool, dark: bool) -> Theme {
        let (accent, accent_ink) = match (tool, dark) {
            (Tool::Warraq, false) => (0x17262E, 0xFBF8F1),
            (Tool::Warraq, true) => (0xECE7DA, 0x172226),
            (Tool::Qalam, false) => (0xBF3B24, 0xFFFFFF),
            (Tool::Qalam, true) => (0xF07456, 0x1A0D09),
            (Tool::Daftar, false) => (0x1B7A53, 0xFFFFFF),
            (Tool::Daftar, true) => (0x4CC38A, 0x06170F),
            (Tool::Midad, false) => (0x2D5FA8, 0xFFFFFF),
            (Tool::Midad, true) => (0x7FAEF0, 0x0A1626),
            (Tool::Minbar, false) => (0xB8620A, 0xFFFFFF),
            (Tool::Minbar, true) => (0xF0A24A, 0x241300),
        };
        let accent = rgb(accent);
        let (soft, line) = if dark { (0.17, 0.55) } else { (0.12, 0.45) };
        let c = |l, d| rgb(if dark { d } else { l });
        Theme {
            dark,
            paper: c(0xFBF8F1, 0x172226),
            paper2: c(0xF1ECE0, 0x1F2D32),
            paper3: c(0xE7E1D2, 0x283A40),
            desk: c(0xE9E7E1, 0x0E1517),
            raised: c(0xFFFFFF, 0x1B292E),
            line: c(0xDEDAD0, 0x2B3C42),
            line_strong: c(0x928D81, 0x7B8B8F),
            ink: c(0x17262E, 0xECE7DA),
            ink2: c(0x4B5B63, 0xA5B1B3),
            ink3: c(0x6E7B81, 0x85959A),
            accent,
            accent_ink: rgb(accent_ink),
            accent_soft: accent.alpha(soft),
            accent_line: accent.alpha(line),
            ok: c(0x1E7A55, 0x4CC38A),
            warn: c(0xA66A00, 0xE3A33A),
            bad: c(0xB3261E, 0xFF8A80),
        }
    }
    /// Windows high contrast: system colours with solid selection.
    pub fn contrast(bg: Color, fg: Color, sel: Color, sel_ink: Color) -> Theme {
        Theme {
            dark: bg.luminance() < 0.5,
            paper: bg,
            paper2: bg,
            paper3: bg,
            desk: bg,
            raised: bg,
            line: fg,
            line_strong: fg,
            ink: fg,
            ink2: fg,
            ink3: fg,
            accent: sel,
            accent_ink: sel_ink,
            accent_soft: sel.alpha(0.35),
            accent_line: sel,
            ok: fg,
            warn: fg,
            bad: fg,
        }
    }
}
#[test]
fn color_forms() {
    assert_eq!(Color::parse("#1B7A53").unwrap().hex(), "1B7A53");
    assert_eq!(Color::parse("FF1B7A53").unwrap().hex(), "1B7A53");
    assert_eq!(Color::parse("f0a").unwrap().hex(), "FF00AA");
    assert!(Color::parse("وو").is_none());
}
