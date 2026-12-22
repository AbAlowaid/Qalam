//! Printed pages: how a sheet is cut into pages, and what goes on each one.
use super::view::*;
use super::*;
use crate::engine::link;
use warraq_chart::{Look, Plan};
use warraq_ui::gfx::{scale, then, translate, Image, Painter, UI_FONT};
use warraq_ui::text::{Align, Para, Style as Type, TextLayout};

/// One run of rows or columns on a page.
type Band = (u32, u32);
struct Printed {
    book: Book,
    parts: Vec<Part>,
    texts: Texts,
    theme: Theme,
    ar: bool,
}
struct Part {
    sheet: usize,
    rules: Rules,
    /// Paper size and the space left inside the margins.
    size: (f32, f32),
    body: Rect,
    z: f32,
    cols: Vec<Band>,
    rows: Vec<Band>,
    images: HashMap<u32, Option<Image>>,
    plans: HashMap<u32, Plan>,
}
/// Room for the row and column headings, before scaling.
const HEADS: (f32, f32) = (40., 22.);

pub fn pages(d: &Daftar) -> Option<Box<dyn Pages>> {
    let book = d.doc.book.clone();
    let all = if d.print_all {
        (0..book.sheets.len())
            .filter(|i| !book.sheets[*i].hidden && (*i == d.i() || used(&book, *i).is_some()))
            .collect()
    } else {
        vec![d.i()]
    };
    let parts = all.into_iter().map(|i| Part::new(&book, i, d.ar)).collect();
    Some(Box::new(Printed {
        book,
        parts,
        texts: Texts::default(),
        theme: Theme::get(Tool::Daftar, false),
        ar: d.ar,
    }))
}
/// The cells worth printing, with the space that charts and pictures cover.
fn used(b: &Book, i: usize) -> Option<Range> {
    let s = &b.sheets[i];
    let mut g = s.used();
    let mut add = |o: Range| g = Some(g.map_or(o, |g| g.union(&o)));
    s.merges.iter().for_each(|m| add(*m));
    for o in s.objects.iter() {
        let end = cell(
            s.heights.at(s.heights.offset(o.at.r) + (o.dy + o.h) as f64),
            s.widths.at(s.widths.offset(o.at.c) + (o.dx + o.w) as f64),
        );
        add(Range::between(o.at, end));
    }
    s.sparks.iter().for_each(|k| add(k.at.into()));
    g
}
/// Cuts lines into runs that fit the page. A line larger than the page gets one of its own.
fn bands(z: &Sizes, a: u32, b: u32, room: f32, titles: Option<Band>) -> Vec<Band> {
    let mut out = vec![];
    let (mut from, mut sum) = (a, 0.);
    let title = |from: u32| {
        titles.filter(|t| from > t.0).map_or(0., |t| {
            (t.0..=t.1.min(from - 1)).map(|k| z.get(k)).sum::<f32>()
        })
    };
    let mut held = title(from);
    for k in a..=b {
        let w = z.get(k);
        if sum > 0. && sum + w > room - held + 0.01 {
            out.push((from, k - 1));
            (from, sum) = (k, 0.);
            held = title(from).min(room * 0.8);
        }
        sum += w;
    }
    if sum > 0. || out.is_empty() {
        out.push((from, b));
    }
    out
}
impl Part {
    fn new(b: &Book, i: usize, ar: bool) -> Part {
        let s = &b.sheets[i];
        let p = &s.page;
        let (_, _, w, h, _) = p.paper.info();
        let (w, h) = (w * 96. / 72., h * 96. / 72.);
        let size = if p.landscape { (h, w) } else { (w, h) };
        let m = p.margins.map(|m| m.max(0.) * 96.);
        let body = rect(
            m[0],
            m[1],
            (size.0 - m[0] - m[2]).max(40.),
            (size.1 - m[1] - m[3]).max(40.),
        );
        let area = p
            .area
            .map(|g| s.clamp(g).unwrap_or(g))
            .or_else(|| used(b, i))
            .unwrap_or(range(0, 0, 0, 0));
        let area = Range {
            r2: area.r2.min(MAX_ROWS - 1),
            c2: area.c2.min(MAX_COLS - 1),
            ..area
        };
        let heads = if p.headings { HEADS } else { (0., 0.) };
        let cut = |z: f32| {
            let room = (body.w / z - heads.0, body.h / z - heads.1);
            (
                bands(&s.widths, area.c1, area.c2, room.0, p.title_cols),
                bands(&s.heights, area.r1, area.r2, room.1, p.title_rows),
            )
        };
        let z = match p.fit {
            Fit::Scale(v) => (v as f32 / 100.).clamp(0.1, 4.),
            Fit::Pages(across, down) => {
                let total =
                    |z: &Sizes, a: u32, b: u32| (z.offset(b) - z.offset(a)) as f32 + z.get(b);
                let (w, h) = (
                    total(&s.widths, area.c1, area.c2) + heads.0,
                    total(&s.heights, area.r1, area.r2) + heads.1,
                );
                let one = |n: u16, page: f32, all: f32| {
                    if n == 0 {
                        1.
                    } else {
                        (n as f32 * page / all.max(1.)).min(1.)
                    }
                };
                let mut z = one(across, body.w, w).min(one(down, body.h, h)).max(0.1);
                // Lines are not cut in half, so a little more room may be needed.
                while z > 0.1 {
                    let (c, r) = cut(z);
                    if (across == 0 || c.len() <= across as usize)
                        && (down == 0 || r.len() <= down as usize)
                    {
                        break;
                    }
                    z = (z * 0.97).max(0.1);
                }
                z
            }
        };
        let (cols, rows) = cut(z);
        let mut images = HashMap::new();
        let mut plans = HashMap::new();
        for o in s.objects.iter() {
            match &o.kind {
                ObjectKind::Image { data, .. } => {
                    _ = images.insert(o.id, Image::decode(data, 3000))
                }
                ObjectKind::Chart(c) => {
                    let mut c = (**c).clone();
                    link::refresh(b, i, &mut c);
                    plans.insert(
                        o.id,
                        Plan::new(
                            &c,
                            o.w,
                            o.h,
                            &Look {
                                arabic: ar,
                                background: None,
                                ..Look::light()
                            },
                        ),
                    );
                }
            }
        }
        Part {
            sheet: i,
            rules: Rules::new(b, i),
            size,
            body,
            z,
            cols,
            rows,
            images,
            plans,
        }
    }
    fn count(&self) -> usize {
        self.cols.len() * self.rows.len()
    }
}
impl Printed {
    fn part(&self, mut page: usize) -> Option<(&Part, usize)> {
        for p in &self.parts {
            if page < p.count() {
                return Some((p, page));
            }
            page -= p.count();
        }
        None
    }
    /// Header or footer text: left, centre and right parts with their codes filled in.
    fn line(&self, p: &Painter, code: &str, sheet: &str, page: usize, r: Rect) {
        for (k, t) in header_parts(code, page + 1, self.count(), sheet, self.ar)
            .iter()
            .enumerate()
        {
            let align = [Align::Left, Align::Center, Align::Right][k];
            let para = Para {
                width: r.w,
                align,
                rtl: self.ar,
                ..Default::default()
            };
            let l = TextLayout::plain(t, &Type::new(UI_FONT, 12.), &para);
            p.text(&l, pt(r.x, r.y), self.theme.ink2);
        }
    }
}
/// Reads `&L`, `&C` and `&R` sections. Text without one goes to the centre.
pub fn header_parts(code: &str, page: usize, pages: usize, sheet: &str, ar: bool) -> [String; 3] {
    let mut out = [const { String::new() }; 3];
    let mut at = 1;
    let mut it = code.chars().peekable();
    let digit = |v: usize| digits(v, ar);
    while let Some(c) = it.next() {
        if c != '&' {
            out[at].push(c);
            continue;
        }
        let n = numfmt_date(ar);
        match it.next() {
            Some('L' | 'l') => at = 0,
            Some('C' | 'c') => at = 1,
            Some('R' | 'r') => at = 2,
            Some('P' | 'p') => out[at].push_str(&digit(page)),
            Some('N' | 'n') => out[at].push_str(&digit(pages)),
            Some('A' | 'a') => out[at].push_str(sheet),
            Some('D' | 'd') => out[at].push_str(&n.0),
            Some('T' | 't') => out[at].push_str(&n.1),
            Some('&') => out[at].push('&'),
            // A font name or size changes the look only.
            Some('"') => while it.next().is_some_and(|c| c != '"') {},
            Some(c) if c.is_ascii_digit() => while it.next_if(char::is_ascii_digit).is_some() {},
            Some('K' | 'k') => (0..6).for_each(|_| _ = it.next_if(char::is_ascii_hexdigit)),
            _ => {}
        }
    }
    out
}
fn numfmt_date(ar: bool) -> (String, String) {
    let o = warraq_chart::numfmt::Options {
        arabic: ar,
        ..Default::default()
    };
    let t = |c: &str| crate::engine::book::show(&Value::Num(now()), c, &o).text;
    (t("dd/mm/yyyy"), t("hh:mm"))
}
impl Pages for Printed {
    fn count(&self) -> usize {
        self.parts.iter().map(Part::count).sum()
    }
    fn size(&self, page: usize) -> (f32, f32) {
        self.part(page).map_or((794., 1123.), |p| p.0.size)
    }
    fn paint(&self, page: usize, p: &Painter) {
        let Some((part, k)) = self.part(page) else {
            return;
        };
        self.texts.tick();
        let s = &self.book.sheets[part.sheet];
        let o = &s.page;
        let (w, h) = part.size;
        p.fill(rect(0., 0., w, h), Color::WHITE);
        let b = part.body;
        self.line(
            p,
            &o.header,
            &s.name,
            page,
            rect(b.x, (b.y * 0.45).max(4.), b.w, 20.),
        );
        self.line(
            p,
            &o.footer,
            &s.name,
            page,
            rect(b.x, h - ((h - b.bottom()) * 0.6).max(20.), b.w, 20.),
        );
        // Pages go down first, then across.
        let (cols, rows) = (
            part.cols[k / part.rows.len()],
            part.rows[k % part.rows.len()],
        );
        let z = part.z;
        let (hw, hh) = if o.headings {
            (HEADS.0 * z, HEADS.1 * z)
        } else {
            (0., 0.)
        };
        let before =
            |t: Option<Band>, from: u32| t.filter(|t| from > t.0).map(|t| (t.0, t.1.min(from - 1)));
        let (tc, tr) = (before(o.title_cols, cols.0), before(o.title_rows, rows.0));
        let len = |z: &Sizes, b: Band| (z.offset(b.1) - z.offset(b.0)) as f32 + z.get(b.1);
        // Repeated lines take at most most of the page, so the data still shows.
        let (tw, th) = (
            tc.map_or(0., |b| len(&s.widths, b) * z).min(b.w * 0.8),
            tr.map_or(0., |b| len(&s.heights, b) * z).min(b.h * 0.8),
        );
        let (cw, ch) = (
            (len(&s.widths, cols) * z).min(b.w - hw - tw),
            (len(&s.heights, rows) * z).min(b.h - hh - th),
        );
        let full = hw + tw + cw;
        let left = if o.center {
            b.x + (b.w - full) / 2.
        } else if s.rtl {
            b.right() - full
        } else {
            b.x
        };
        // Distances run from the start edge, which is on the right for right-to-left sheets.
        let flip = |x: f32, w: f32, y: f32, h: f32| {
            rect(if s.rtl { left + full - x - w } else { left + x }, y, w, h)
        };
        let across: Vec<(Band, f32, f32)> = tc
            .map(|t| (t, hw, tw))
            .into_iter()
            .chain([(cols, hw + tw, cw)])
            .collect();
        let down: Vec<(Band, f32, f32)> = tr
            .map(|t| (t, hh, th))
            .into_iter()
            .chain([(rows, hh + th, ch)])
            .collect();
        let paint = Paint {
            p,
            b: &self.book,
            i: part.sheet,
            rules: &part.rules,
            t: &self.theme,
            z,
            arabic: self.ar,
            texts: &self.texts,
            grid: o.grid,
            formulas: false,
            skip: None,
            paper: Color::WHITE,
        };
        for (r, y, h) in &down {
            for (c, x, w) in &across {
                let clip = flip(*x, *w, b.y + y, *h);
                let place = |g: Range| {
                    let (x0, y0) = (
                        (s.widths.offset(g.c1) - s.widths.offset(c.0)) as f32 * z,
                        (s.heights.offset(g.r1) - s.heights.offset(r.0)) as f32 * z,
                    );
                    flip(
                        x + x0,
                        len(&s.widths, (g.c1, g.c2)) * z,
                        b.y + y + y0,
                        len(&s.heights, (g.r1, g.r2)) * z,
                    )
                };
                paint.cells(range(r.0, c.0, r.1, c.1), clip.inset(-1., -1.), &place);
                p.push_clip(clip);
                for k in s
                    .sparks
                    .iter()
                    .filter(|k| (r.0..=r.1).contains(&k.at.r) && (c.0..=c.1).contains(&k.at.c))
                {
                    grid::spark(
                        p,
                        &self.book,
                        s,
                        k,
                        place(s.block(k.at.r, k.at.c)).inset(4. * z, 3. * z),
                        &self.theme,
                    );
                }
                for o in s.objects.iter() {
                    let at = place(o.at.into());
                    let q = rect(
                        if s.rtl {
                            at.right() - (o.dx + o.w) * z
                        } else {
                            at.x + o.dx * z
                        },
                        at.y + o.dy * z,
                        o.w * z,
                        o.h * z,
                    );
                    if !q.overlaps(&clip) {
                        continue;
                    }
                    if let Some(Some(i)) = part.images.get(&o.id) {
                        p.image(i, q);
                    }
                    if let Some(plan) = part.plans.get(&o.id) {
                        p.fill(q, Color::WHITE);
                        p.with(then(scale(z, z), translate(q.x, q.y)), |p| {
                            plan.paint(p, pt(0., 0.))
                        });
                    }
                }
                p.pop_clip();
                if o.grid {
                    p.stroke(clip, self.theme.line_strong, 0.75);
                }
            }
        }
        if o.headings {
            self.heads(p, s, &across, &down, z, b.y, &flip);
        }
    }
}
impl Printed {
    #[allow(clippy::too_many_arguments)]
    fn heads(
        &self,
        p: &Painter,
        s: &Sheet,
        across: &[(Band, f32, f32)],
        down: &[(Band, f32, f32)],
        z: f32,
        top: f32,
        flip: &dyn Fn(f32, f32, f32, f32) -> Rect,
    ) {
        let st = Type::new(UI_FONT, 11. * z);
        let one = |t: &str, r: Rect| {
            p.fill(r, self.theme.paper3);
            p.stroke(r, self.theme.line_strong, 0.75);
            let l = self.texts.get(
                t,
                &st,
                &Para {
                    width: r.w,
                    align: Align::Center,
                    ..Default::default()
                },
            );
            p.text(&l, pt(r.x, r.y + (r.h - l.height) / 2.), self.theme.ink2);
        };
        for (b, x, w) in across {
            for c in (b.0..=b.1).filter(|c| !s.widths.hidden(*c)) {
                let from = x + (s.widths.offset(c) - s.widths.offset(b.0)) as f32 * z;
                let wide = (s.widths.get(c) * z).min(x + w - from);
                one(&col_name(c), flip(from, wide, top, HEADS.1 * z));
            }
        }
        for (b, y, h) in down {
            for r in (b.0..=b.1).filter(|r| s.heights.get(*r) > 0.) {
                let from = y + (s.heights.offset(r) - s.heights.offset(b.0)) as f32 * z;
                let tall = (s.heights.get(r) * z).min(y + h - from);
                one(
                    &(r + 1).to_string(),
                    flip(0., HEADS.0 * z, top + from, tall),
                );
            }
        }
    }
}
