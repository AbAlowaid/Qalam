//! Print settings and their effect on paper: page ranges, scaling, orientation and pages per sheet.
use warraq_ui::{
    editor::Pages,
    gfx::{scale, then, translate, Painter},
    theme::*,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    /// Each sheet turns to suit its pages.
    #[default]
    Auto,
    Portrait,
    Landscape,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scaling {
    /// Actual size, reduced to the printable area only when the page is larger than the paper.
    #[default]
    Shrink,
    /// Fills the printable area.
    Fit,
    Actual,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Duplex {
    #[default]
    Off,
    LongEdge,
    ShortEdge,
}
/// Paper in portrait DIPs with the margins the printer cannot reach: left, top, right, bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    /// Windows paper code (DMPAPER_*). 0 for a custom size.
    pub id: i16,
    pub name: String,
    pub w: f32,
    pub h: f32,
    pub margin: [f32; 4],
}
impl Paper {
    pub fn a4() -> Paper {
        Paper {
            id: 9,
            name: "A4".into(),
            w: 793.7,
            h: 1122.5,
            margin: [0.; 4],
        }
    }
    fn holds(&self, (w, h): (f32, f32)) -> bool {
        let (s, l) = (w.min(h), w.max(h));
        (self.w.min(self.h) - s).abs() < 4. && (self.w.max(self.h) - l).abs() < 4.
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct PrintOptions {
    /// Windows printer name. Empty selects the default printer.
    pub printer: String,
    /// Page order to print, counted from 0. `None` prints everything.
    pub pages: Option<Vec<usize>>,
    pub copies: u16,
    pub collate: bool,
    pub orientation: Orientation,
    /// `None` uses the paper closest to each page, or the printer's own default.
    pub paper: Option<Paper>,
    pub scaling: Scaling,
    /// 1, 2, 4, 6 or 9.
    pub per_sheet: u8,
    pub color: bool,
    pub duplex: Duplex,
    /// Pages on one sheet run from right to left. Also selects Arabic error messages.
    pub rtl: bool,
    /// Writes the job to this file instead of the printer port, without any dialog.
    pub output: Option<std::path::PathBuf>,
}
impl Default for PrintOptions {
    fn default() -> Self {
        PrintOptions {
            printer: String::new(),
            pages: None,
            copies: 1,
            collate: true,
            orientation: Orientation::Auto,
            paper: None,
            scaling: Scaling::Shrink,
            per_sheet: 1,
            color: true,
            duplex: Duplex::Off,
            rtl: false,
            output: None,
        }
    }
}
/// Most pages one job may list, counting repeats.
const LIMIT: usize = 50_000;
/// Reads "1-3, 5, 8-" with Arabic or Latin digits and separators. "5-3" prints backwards.
/// Returns page indexes, or `None` when the text is malformed or names a missing page.
pub fn parse_range(s: &str, count: usize) -> Option<Vec<usize>> {
    let s: String = s
        .chars()
        .filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}'))
        .map(|c| match c {
            '٠'..='٩' => (b'0' + (c as u32 - 0x660) as u8) as char,
            '۰'..='۹' => (b'0' + (c as u32 - 0x6F0) as u8) as char,
            '،' | '؛' | ';' | '٬' => ',',
            '–' | '—' | '−' | '‑' | '‐' | 'ـ' => '-',
            c => c,
        })
        .collect();
    let page = |t: &str, default: usize| -> Option<usize> {
        if t.is_empty() {
            return Some(default);
        }
        t.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        let n = t.parse().ok()?;
        (1..=count).contains(&n).then_some(n)
    };
    let mut v = vec![];
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        // Spaces around a dash are fine, but "1 3" is ambiguous.
        let (a, b) = match part.split_once('-') {
            Some((a, b)) if !a.trim().is_empty() || !b.trim().is_empty() => {
                (page(a.trim(), 1)?, page(b.trim(), count)?)
            }
            Some(_) => return None,
            None => {
                let n = page(part, 0)?;
                (n, n)
            }
        };
        if v.len() + a.abs_diff(b) >= LIMIT {
            return None;
        }
        if a <= b {
            v.extend(a - 1..b)
        } else {
            v.extend((b - 1..a).rev())
        }
    }
    (!v.is_empty()).then_some(v)
}
/// Where one document page lands on a sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub page: usize,
    pub at: Point,
    pub scale: f32,
    /// Visible area on the sheet.
    pub clip: Rect,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Size as read, after turning the paper.
    pub w: f32,
    pub h: f32,
    pub landscape: bool,
    pub paper: Option<Paper>,
    pub cells: Vec<Cell>,
}
/// Document pages arranged on sheets. Implements [`Pages`], so it previews, prints and exports.
pub struct Sheets<'a> {
    pages: &'a dyn Pages,
    pub list: Vec<Sheet>,
}
impl<'a> Sheets<'a> {
    /// Sheets laid out earlier for the same pages.
    pub(crate) fn arranged(pages: &'a dyn Pages, list: Vec<Sheet>) -> Sheets<'a> {
        Sheets { pages, list }
    }
    /// `papers` are the sizes the printer offers and `default` its own choice. Without either,
    /// sheets take the size of the document pages.
    pub fn new(
        pages: &'a dyn Pages,
        o: &PrintOptions,
        papers: &[Paper],
        default: Option<&Paper>,
    ) -> Sheets<'a> {
        let count = pages.count();
        let order: Vec<usize> = match &o.pages {
            Some(v) => v.iter().copied().filter(|p| *p < count).collect(),
            None => (0..count).collect(),
        };
        let n = match o.per_sheet {
            0 | 1 => 1,
            2..=9 => o.per_sheet as usize,
            _ => 9,
        };
        let list = order
            .chunks(n)
            .map(|c| arrange(pages, c, n, o, papers, default))
            .collect();
        Sheets { pages, list }
    }
}
fn grid(n: usize) -> (usize, usize) {
    // Columns and rows for an upright sheet.
    match n {
        1 => (1, 1),
        2 => (1, 2),
        3..=4 => (2, 2),
        5..=6 => (2, 3),
        _ => (3, 3),
    }
}
fn arrange(
    pages: &dyn Pages,
    chunk: &[usize],
    n: usize,
    o: &PrintOptions,
    papers: &[Paper],
    default: Option<&Paper>,
) -> Sheet {
    let first = crate::pdf::page_size(pages, chunk[0]);
    let wide = first.0 > first.1;
    let paper = o
        .paper
        .as_ref()
        .or_else(|| default.filter(|p| p.holds(first)))
        .or_else(|| papers.iter().find(|p| p.holds(first)))
        .or(default)
        .cloned();
    let (mut cols, mut rows) = grid(n);
    let landscape = match o.orientation {
        Orientation::Portrait => false,
        Orientation::Landscape => true,
        // Two or six upright pages need a turned sheet. Four or nine keep the page shape.
        Orientation::Auto => wide != (cols != rows),
    };
    let (w, h) = match &paper {
        Some(p) => (p.w.min(p.h), p.w.max(p.h)),
        None => (first.0.min(first.1), first.0.max(first.1)),
    };
    let (w, h) = if landscape { (h, w) } else { (w, h) };
    if landscape {
        std::mem::swap(&mut cols, &mut rows)
    }
    let [l, t, r, b] = paper.as_ref().map_or([0.; 4], |p| p.margin);
    // Printers turn landscape sheets either way, so take the larger margin of each pair.
    let [l, t, r, b] = if landscape {
        let (x, y) = (t.max(b), l.max(r));
        [x, y, x, y]
    } else {
        [l, t, r, b]
    };
    let area = rect(l, t, (w - l - r).max(1.), (h - t - b).max(1.));
    let mut cells = vec![];
    if n == 1 {
        let (pw, ph) = first;
        let fit = (area.w / pw).min(area.h / ph);
        let fits = pw <= w + 1. && ph <= h + 1.;
        let k = match o.scaling {
            Scaling::Fit => fit,
            Scaling::Actual => 1.,
            Scaling::Shrink if fits => 1.,
            Scaling::Shrink => fit.min(1.),
        };
        // Full-size pages sit on the sheet itself, scaled ones inside the printable area.
        let on = if o.scaling == Scaling::Actual || (k == 1. && fits) {
            rect(0., 0., w, h)
        } else {
            area
        };
        let c = on.center();
        cells.push(Cell {
            page: chunk[0],
            at: pt(c.x - pw * k / 2., c.y - ph * k / 2.),
            scale: k,
            clip: rect(c.x - pw * k / 2., c.y - ph * k / 2., pw * k, ph * k)
                .intersect(&rect(0., 0., w, h)),
        });
    } else {
        let area = if paper.as_ref().is_some_and(|p| p.margin != [0.; 4]) {
            area
        } else {
            area.inset(18., 18.)
        };
        let gap = 12.;
        let (cw, ch) = (
            (area.w - gap * (cols - 1) as f32) / cols as f32,
            (area.h - gap * (rows - 1) as f32) / rows as f32,
        );
        for (i, p) in chunk.iter().enumerate() {
            let (pw, ph) = crate::pdf::page_size(pages, *p);
            let col = if o.rtl { cols - 1 - i % cols } else { i % cols };
            let cell = rect(
                area.x + (cw + gap) * col as f32,
                area.y + (ch + gap) * (i / cols) as f32,
                cw,
                ch,
            );
            let k = (cw / pw).min(ch / ph).max(1e-4);
            let c = cell.center();
            let at = pt(c.x - pw * k / 2., c.y - ph * k / 2.);
            cells.push(Cell {
                page: *p,
                at,
                scale: k,
                clip: rect(at.x, at.y, pw * k, ph * k),
            })
        }
    }
    Sheet {
        w,
        h,
        landscape,
        paper,
        cells,
    }
}
impl Pages for Sheets<'_> {
    fn count(&self) -> usize {
        self.list.len()
    }
    fn size(&self, i: usize) -> (f32, f32) {
        self.list.get(i).map_or((1., 1.), |s| (s.w, s.h))
    }
    fn paint(&self, i: usize, p: &Painter) {
        let Some(s) = self.list.get(i) else { return };
        for c in &s.cells {
            p.clip(c.clip, |p| {
                let m = then(scale(c.scale, c.scale), translate(c.at.x, c.at.y));
                p.with(m, |p| self.pages.paint(c.page, p))
            });
            if s.cells.len() > 1 {
                p.stroke(c.clip, rgb(0x9a9a9a), 0.5)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct P(Vec<(f32, f32)>);
    impl Pages for P {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn size(&self, i: usize) -> (f32, f32) {
            self.0[i]
        }
        fn paint(&self, _: usize, _: &Painter) {}
    }
    #[test]
    fn ranges() {
        let f = |s| parse_range(s, 10);
        assert_eq!(f("1-3, 5"), Some(vec![0, 1, 2, 4]));
        assert_eq!(f("١–٣، ٥"), Some(vec![0, 1, 2, 4]));
        assert_eq!(f("۸-"), Some(vec![7, 8, 9]));
        assert_eq!(f("-2"), Some(vec![0, 1]));
        assert_eq!(f("3-1"), Some(vec![2, 1, 0]));
        assert_eq!(f("2,2"), Some(vec![1, 1]));
        for bad in [
            "",
            "0",
            "11",
            "a",
            "1 3",
            "-",
            "1--3",
            "99999999999999999999",
            "1-3-4",
        ] {
            assert_eq!(f(bad), None, "{bad}")
        }
        assert_eq!(parse_range(&"1-9000,".repeat(9), 9000), None);
    }
    #[test]
    fn layouts() {
        let a4 = Paper {
            margin: [20., 10., 30., 40.],
            ..Paper::a4()
        };
        let p = P(vec![(793.7, 1122.5); 5]);
        let o = PrintOptions::default();
        let s = Sheets::new(&p, &o, &[], Some(&a4));
        assert_eq!((s.count(), s.list[0].landscape), (5, false));
        assert_eq!(
            (s.list[0].cells[0].scale, s.list[0].cells[0].at.x),
            (1., 0.)
        );
        let fit = PrintOptions {
            scaling: Scaling::Fit,
            ..o.clone()
        };
        let c = Sheets::new(&p, &fit, &[], Some(&a4)).list[0].cells[0];
        assert!(c.scale < 0.96 && c.clip.x >= 19.9 && c.clip.bottom() <= 1082.6);
        // Two per sheet turns the paper and follows the reading direction.
        for rtl in [false, true] {
            let o = PrintOptions {
                per_sheet: 2,
                rtl,
                pages: Some(vec![4, 0, 99]),
                ..o.clone()
            };
            let s = Sheets::new(&p, &o, &[], Some(&a4));
            assert_eq!(s.count(), 1);
            let s = &s.list[0];
            assert!(s.landscape && s.w > s.h && s.cells.len() == 2);
            assert_eq!(s.cells[0].at.x > s.cells[1].at.x, rtl);
        }
        // Slides pick landscape paper and shrink; oversized pages never exceed the printable area.
        let slide = P(vec![(1280., 720.)]);
        let s = Sheets::new(&slide, &o, &[], Some(&a4)).list.remove(0);
        assert!(s.landscape && s.cells[0].scale < 0.9);
        assert!(s.cells[0].clip.x >= 9.9 && s.cells[0].clip.right() <= s.w - 39.9);
        // Mixed sizes use the matching paper of each page.
        let a5 = Paper {
            id: 11,
            w: 559.4,
            h: 793.7,
            ..Paper::a4()
        };
        let mixed = P(vec![(793.7, 1122.5), (793.7, 559.4)]);
        let s = Sheets::new(&mixed, &o, &[a5], Some(&a4));
        assert_eq!(s.list[1].paper.as_ref().unwrap().id, 11);
        assert!(s.list[1].landscape);
        for (n, cells) in [(4, 4), (6, 5), (9, 5)] {
            let o = PrintOptions {
                per_sheet: n,
                ..o.clone()
            };
            let s = Sheets::new(&p, &o, &[], None);
            assert_eq!(s.list[0].cells.len(), cells);
            let page = rect(-0.1, -0.1, s.list[0].w + 0.2, s.list[0].h + 0.2);
            for c in &s.list[0].cells {
                assert!(
                    page.contains(pt(c.clip.x, c.clip.y))
                        && page.contains(pt(c.clip.right(), c.clip.bottom()))
                )
            }
        }
    }
}
