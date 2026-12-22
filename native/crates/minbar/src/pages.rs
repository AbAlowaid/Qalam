//! Printed pages: full slides, handouts and notes pages. Sizes are DIPs.
use crate::model::*;
use crate::render::{self, Cache, Ctx};
use std::cell::RefCell;
use warraq_ui::editor::Pages;
use warraq_ui::gfx::{scale, then, translate, Painter};
use warraq_ui::text::{first_strong, Align, Para, Style, TextLayout};
use warraq_ui::theme::{pt, rect, rgb, Color, Rect};
use warraq_ui::ui::digits;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    Slides,
    /// Slides on one A4 page: 2, 3 with writing lines, or 6.
    Handout(usize),
    Notes,
}
const A4: (f32, f32) = (793.7, 1122.5);
const MARGIN: f32 = 56.;
const INK: Color = rgb(0x1B1B1B);
const LINE: Color = rgb(0xB9B9B9);
/// One notes page: the slide and the part of its notes that fits.
struct NotePage {
    slide: usize,
    first: bool,
    text: String,
}
pub struct Printed {
    deck: Deck,
    paper: Paper,
    ar: bool,
    notes: Vec<NotePage>,
    cache: RefCell<Cache>,
}
fn notes_layout(s: &str, ar: bool) -> TextLayout {
    TextLayout::plain(
        s,
        &Style::ui(15., 400),
        &Para {
            width: A4.0 - 2. * MARGIN,
            wrap: true,
            rtl: first_strong(s).unwrap_or(ar),
            ..Default::default()
        },
    )
}
impl Printed {
    pub fn new(deck: Deck, paper: Paper, ar: bool) -> Printed {
        let mut notes = vec![];
        if paper == Paper::Notes {
            let pic = (A4.0 - 2. * MARGIN) * deck.h / deck.w;
            let room = A4.1 - 2. * MARGIN;
            for (slide, s) in deck.slides.iter().enumerate() {
                let l = notes_layout(&s.notes, ar);
                let (mut from, mut top, mut first) = (0, 0., true);
                for line in l.lines() {
                    let space = if first { room - pic - 40. } else { room - 24. };
                    if line.y + line.height - top > space && line.range.start > from {
                        notes.push(NotePage {
                            slide,
                            first,
                            text: s.notes[from..line.range.start].into(),
                        });
                        (from, top, first) = (line.range.start, line.y, false)
                    }
                }
                notes.push(NotePage {
                    slide,
                    first,
                    text: s.notes[from..].into(),
                })
            }
        }
        let mut c = Cache::default();
        c.wait = true;
        Printed {
            deck,
            paper,
            ar,
            notes,
            cache: RefCell::new(c),
        }
    }
    fn slide(&self, p: &Painter, i: usize, r: Rect, frame: bool) {
        let s = &self.deck.slides[i];
        let k = (r.w / self.deck.w).min(r.h / self.deck.h);
        let q = rect(r.x, r.y, self.deck.w * k, self.deck.h * k);
        let cx = Ctx::new(&self.deck, s, i, false, self.ar);
        let mut c = self.cache.borrow_mut();
        c.tick();
        c.sync(&self.deck);
        p.clip(q, |p| {
            p.with(then(scale(k, k), translate(q.x, q.y)), |p| {
                render::slide(p, &cx, s, i, &mut c)
            })
        });
        if frame {
            p.stroke(q, LINE, 0.75)
        }
    }
    fn caption(&self, p: &Painter, s: &str, r: Rect) {
        let l = TextLayout::plain(
            &digits(s, self.ar),
            &Style::ui(11., 400),
            &Para {
                width: r.w,
                align: Align::Center,
                ..Default::default()
            },
        );
        p.text(&l, pt(r.x, r.y), INK)
    }
}
impl Pages for Printed {
    fn count(&self) -> usize {
        match self.paper {
            Paper::Slides => self.deck.slides.len(),
            Paper::Handout(n) => self.deck.slides.len().div_ceil(n.max(1)),
            Paper::Notes => self.notes.len(),
        }
    }
    fn size(&self, _page: usize) -> (f32, f32) {
        match self.paper {
            Paper::Slides => (self.deck.w * 4. / 3., self.deck.h * 4. / 3.),
            _ => A4,
        }
    }
    fn paint(&self, page: usize, p: &Painter) {
        let (w, h) = self.size(page);
        p.fill(rect(0., 0., w, h), Color::WHITE);
        let inner = rect(0., 0., w, h).inset(MARGIN, MARGIN);
        match self.paper {
            Paper::Slides if page < self.deck.slides.len() => {
                self.slide(p, page, rect(0., 0., w, h), false)
            }
            Paper::Slides => {}
            Paper::Handout(n) => {
                let n = n.max(1);
                let (cols, rows) = if n == 6 { (2, 3) } else { (1, n) };
                let lined = n == 3;
                let cell = (inner.w / cols as f32, inner.h / rows as f32);
                let room = if lined {
                    inner.w * 0.48
                } else {
                    cell.0 - 24. * (cols - 1) as f32
                };
                let ratio = self.deck.h / self.deck.w;
                let pw = room.min((cell.1 - 34.) / ratio);
                let ph = pw * ratio;
                for i in 0..n {
                    let s = page * n + i;
                    if s >= self.deck.slides.len() {
                        break;
                    }
                    let (row, col) = (i / cols, i % cols);
                    let col = if self.ar { cols - 1 - col } else { col };
                    let c = rect(
                        inner.x + col as f32 * cell.0,
                        inner.y + row as f32 * cell.1,
                        cell.0,
                        cell.1,
                    );
                    let (q, side) = if lined {
                        let (a, b) = c.start(pw, self.ar);
                        (a, b.end(b.w - 24., self.ar).0)
                    } else {
                        (rect(c.center().x - pw / 2., c.y, pw, ph), c)
                    };
                    let q = rect(q.x, q.y, pw, ph);
                    self.slide(p, s, q, true);
                    self.caption(
                        p,
                        &(s + 1).to_string(),
                        rect(q.x, q.bottom() + 6., q.w, 16.),
                    );
                    if lined {
                        let mut y = q.y + 28.;
                        while y < q.bottom() + 6. {
                            p.line(pt(side.x, y), pt(side.right(), y), LINE, 0.75);
                            y += 28.
                        }
                    }
                }
            }
            Paper::Notes => {
                let Some(n) = self.notes.get(page) else {
                    return;
                };
                let mut y = inner.y;
                if n.first {
                    let ph = inner.w * self.deck.h / self.deck.w;
                    self.slide(p, n.slide, rect(inner.x, y, inner.w, ph), true);
                    y += ph + 24.
                }
                p.text(&notes_layout(&n.text, self.ar), pt(inner.x, y), INK);
                let foot = rect(inner.x, h - 36., inner.w, 16.);
                self.caption(p, &(n.slide + 1).to_string(), foot)
            }
        }
    }
}
