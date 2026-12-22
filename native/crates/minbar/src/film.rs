//! The slide panel and the slide sorter. Both are one list of cached thumbnails.
//! A press selects at once. Reordering starts only after the pointer has really moved.
use crate::editor::*;
use crate::model::*;
use crate::render;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use warraq_ui::editor::*;
use warraq_ui::gfx::Image;
use warraq_ui::text::Align;
use warraq_ui::theme::{pt, rect, Color, Point, Rect};
use warraq_ui::ui::*;

/// Everything besides the slide that a thumbnail shows.
#[derive(Clone)]
struct Base {
    masters: Vec<Arc<Master>>,
    layouts: Vec<Arc<Layout>>,
    footer: Footer,
    size: (f32, f32, bool),
}
impl Base {
    fn of(d: &Deck) -> Base {
        Base {
            masters: d.masters.clone(),
            layouts: d.layouts.clone(),
            footer: d.footer.clone(),
            size: (d.w, d.h, d.rtl),
        }
    }
    fn fits(&self, d: &Deck) -> bool {
        fn same<T>(a: &[Arc<T>], b: &[Arc<T>]) -> bool {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
        }
        self.size == (d.w, d.h, d.rtl)
            && self.footer == d.footer
            && same(&self.masters, &d.masters)
            && same(&self.layouts, &d.layouts)
    }
}
struct Thumb {
    slide: Arc<Slide>,
    index: usize,
    px: u32,
    image: Image,
    at: Instant,
    stale: bool,
    used: u64,
}
struct Drag {
    from: Point,
    started: bool,
    /// Narrow a multiple selection to this slide if the pointer never moves.
    narrow: Option<usize>,
    /// A finger scrolls the list instead.
    touch: Option<f32>,
}
#[derive(Default)]
pub struct Film {
    picks: Vec<usize>,
    anchor: usize,
    /// Scroll the current slide into view.
    pub reveal: bool,
    pub focused: bool,
    scroll: f32,
    drag: Option<Drag>,
    base: Option<Base>,
    thumbs: HashMap<u64, Thumb>,
    frame: u64,
}
const LIVE: usize = 240;
impl Film {
    /// Selects one slide.
    pub fn reset(&mut self, i: usize) {
        self.picks = vec![i];
        self.anchor = i
    }
    /// Selected slide indexes in order. Never empty.
    pub fn picked(&self, cur: usize) -> Vec<usize> {
        let mut v = self.picks.clone();
        if !v.contains(&cur) {
            v = vec![cur]
        }
        v.sort_unstable();
        v
    }
    pub fn pick_range(&mut self, a: usize, b: usize) {
        self.picks = (a.min(b)..=a.max(b)).collect()
    }
    /// Redraws every thumbnail soon, for example after a picture was decoded.
    pub fn forget(&mut self) {
        self.thumbs.values_mut().for_each(|t| t.stale = true)
    }
    pub fn release(&mut self) {
        self.thumbs.clear();
        self.drag = None
    }
    #[cfg(test)]
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}
struct Grid {
    cols: usize,
    w: f32,
    h: f32,
    pitch: (f32, f32),
    lead: f32,
    pad: f32,
    ar: bool,
}
impl Grid {
    /// Thumbnail frame inside the content.
    fn cell(&self, i: usize, r: Rect) -> Rect {
        let (row, col) = (i / self.cols, i % self.cols);
        let x = self.lead + col as f32 * self.pitch.0;
        let x = if self.ar { r.w - x - self.w } else { x };
        rect(
            r.x + x,
            r.y + self.pad + row as f32 * self.pitch.1,
            self.w,
            self.h,
        )
    }
    fn height(&self, n: usize) -> f32 {
        n.div_ceil(self.cols) as f32 * self.pitch.1 + self.pad * 2.
    }
}
impl Minbar {
    pub fn film_ui(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        ui.p.fill(r, ui.t.paper);
        self.strip(ui, r, false, cx)
    }
    pub fn sorter_ui(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        ui.p.fill(r, ui.t.desk);
        self.strip(ui, r, true, cx)
    }
    fn strip(&mut self, ui: &mut Ui, area: Rect, sorter: bool, cx: &mut Cx) {
        let n = self.deck.slides.len();
        let ratio = self.deck.h / self.deck.w;
        let (bar, r) = area.end(12., ui.ar);
        let g = if sorter {
            let want = 200f32.min(r.w - 48.).max(80.);
            let cols = (((r.w - 24.) / (want + 24.)) as usize).max(1);
            let w = ((r.w - 24.) / cols as f32 - 24.).max(60.);
            Grid {
                cols,
                w,
                h: w * ratio,
                pitch: (w + 24., w * ratio + 40.),
                lead: 24.,
                pad: 20.,
                ar: ui.ar,
            }
        } else {
            let w = (r.w - 34.).max(40.);
            Grid {
                cols: 1,
                w,
                h: w * ratio,
                pitch: (r.w, w * ratio + 12.),
                lead: 32.,
                pad: 8.,
                ar: ui.ar,
            }
        };
        let content = g.height(n);
        let top = (content - r.h).max(0.);
        if std::mem::take(&mut self.film.reveal) {
            let c = g.cell(self.cur, rect(0., 0., r.w, 0.));
            let s = &mut self.film.scroll;
            *s = s.min(c.y - g.pad).max(c.bottom() + g.pad - r.h)
        }
        self.film.scroll = self.film.scroll.clamp(0., top);
        let bid = ui.id(("film-bar", sorter));
        self.film.scroll = ui.scrollbar(bid, bar, content, self.film.scroll);
        let id = ui.id(("film", sorter));
        let menu = ui.id(("film-menu", sorter));
        let label = ui.tr("Slides", "الشرائح").to_owned();
        let value = digits(self.cur + 1, ui.ar);
        let ev = ui.canvas(id, r, &label, Some(value));
        if self.film.drag.is_some()
            && !ui.is_active(id)
            && !matches!(ev, Event::Up { .. } | Event::Cancel)
        {
            self.film.drag = None
        }
        if ui.focused(id) {
            self.film.focused = true
        }
        let m = ui.mods();
        let p = ui.pos();
        let at = |s: f32, p: Point| -> Option<usize> {
            let c = rect(r.x, r.y - s, r.w, 0.);
            let row = ((p.y - c.y - g.pad) / g.pitch.1).floor();
            if row < 0. {
                return None;
            }
            let first = row as usize * g.cols;
            (first..(first + g.cols).min(n)).find(|&i| {
                let q = g.cell(i, c);
                let q = if sorter { q } else { rect(r.x, q.y, r.w, q.h) };
                q.inset(0., -6.).contains(p)
            })
        };
        /// Insert position under the pointer.
        fn drop_at(g: &Grid, r: Rect, s: f32, n: usize, p: Point) -> usize {
            let c = rect(r.x, r.y - s, r.w, 0.);
            let row = ((p.y - c.y - g.pad) / g.pitch.1).max(0.);
            if g.cols == 1 {
                return ((row + 0.5) as usize).min(n);
            }
            let x = if g.ar { r.right() - p.x } else { p.x - r.x } - g.lead + 12.;
            let col = ((x / g.pitch.0).max(0.) + 0.5) as usize;
            (row as usize * g.cols + col.min(g.cols)).min(n)
        }
        let s = self.film.scroll;
        match ev {
            Event::None => {}
            Event::Down {
                button: Button::Left,
                clicks,
                touch,
            } => {
                self.flush_field();
                self.film.focused = true;
                let hit = at(s, p);
                let mut narrow = None;
                if let Some(i) = hit {
                    if touch {
                        narrow = Some(i)
                    } else if m.shift {
                        let a = self.film.anchor.min(n - 1);
                        self.go(i);
                        self.film.pick_range(a, i);
                        self.film.anchor = a
                    } else if m.ctrl {
                        let mut v = self.film.picked(self.cur);
                        if let Some(k) = v.iter().position(|x| *x == i) {
                            if v.len() > 1 {
                                v.remove(k);
                                let next = if self.cur == i { v[0] } else { self.cur };
                                self.go(next)
                            }
                        } else {
                            v.push(i);
                            self.go(i)
                        }
                        self.film.picks = v;
                        self.film.anchor = i
                    } else {
                        let v = self.film.picked(self.cur);
                        self.go(i);
                        if v.len() > 1 && v.contains(&i) {
                            self.film.picks = v;
                            narrow = Some(i)
                        }
                        if clicks >= 2 {
                            self.film.focused = false;
                            self.sorter = false;
                            self.focus_stage = true
                        }
                    }
                    self.film.reveal = false
                }
                self.sel.clear();
                if (hit.is_some() && clicks < 2) || touch {
                    self.film.drag = Some(Drag {
                        from: p,
                        started: false,
                        narrow,
                        touch: touch.then_some(s),
                    })
                }
                ui.again()
            }
            Event::Down {
                button: Button::Right,
                ..
            } => {
                self.film.focused = true;
                self.sel.clear();
                if let Some(i) = at(s, p) {
                    let v = self.film.picked(self.cur);
                    self.go(i);
                    if v.contains(&i) {
                        self.film.picks = v
                    }
                    self.film.reveal = false
                }
                ui.again()
            }
            Event::Up {
                button: Button::Right,
            } => {
                if at(s, p).is_some() {
                    ui.open_menu_at_pointer(menu)
                }
            }
            Event::Move => {
                if let Some(d) = &mut self.film.drag {
                    let far = (p.x - d.from.x).abs().max((p.y - d.from.y).abs());
                    if !d.started && far > 5. {
                        d.started = true;
                        d.narrow = None
                    }
                    if let (true, Some(s0)) = (d.started, d.touch) {
                        self.film.scroll = (s0 - (p.y - d.from.y)).clamp(0., top)
                    }
                    ui.again()
                } else if at(s, p).is_some() {
                    ui.cursor(Cursor::Hand)
                }
            }
            Event::Up { .. } => {
                if let Some(d) = self.film.drag.take() {
                    if d.started && d.touch.is_none() {
                        let v = self.film.picked(self.cur);
                        let to = drop_at(&g, r, s, n, p);
                        self.move_slides(&v, to);
                        self.film.reveal = false
                    } else if let Some(i) = d.narrow {
                        self.go(i);
                        self.film.reveal = false
                    }
                }
                ui.again()
            }
            Event::Cancel => {
                self.film.drag = None;
                ui.again()
            }
            Event::Wheel { dy, .. } => {
                self.film.scroll = (s - dy).clamp(0., top);
                ui.again()
            }
            Event::Key(k) => {
                if self.film.drag.is_some() {
                    if k == key::ESC {
                        self.film.drag = None
                    }
                    ui.again()
                } else if self.film_key(k, m, g.cols, ui.ar, cx) {
                    ui.again()
                } else if k == key::APPS {
                    let c = g.cell(self.cur, rect(r.x, r.y - s, r.w, 0.));
                    ui.open_popup(menu, rect(c.center().x, c.center().y, 0., 0.))
                } else {
                    ui.give_back(Event::Key(k))
                }
            }
            e => ui.give_back(e),
        }
        let dragging = self
            .film
            .drag
            .as_ref()
            .is_some_and(|d| d.started && d.touch.is_none());
        if dragging {
            // The list scrolls while the pointer waits near an edge.
            let v = if p.y < r.y + 28. {
                -9.
            } else if p.y > r.bottom() - 28. {
                9.
            } else {
                0.
            };
            let s = (self.film.scroll + v).clamp(0., top);
            if s != self.film.scroll {
                self.film.scroll = s;
                ui.wake(16)
            }
            ui.cursor(Cursor::Move)
        }
        // ---- painting ----
        self.film.frame += 1;
        let s = self.film.scroll;
        let c = rect(r.x, r.y - s, r.w, 0.);
        let first = ((s - g.pad) / g.pitch.1).max(0.) as usize * g.cols;
        let last = ((((s + r.h) / g.pitch.1) as usize + 1) * g.cols).min(self.deck.slides.len());
        let picks = self.film.picked(self.cur);
        let focused = ui.focused(id);
        let start = Instant::now();
        ui.clip(r, |ui| {
            for i in first..last {
                let q = g.cell(i, c);
                self.thumb(ui, i, q, start);
                let slide = &self.deck.slides[i];
                let (sel, cur) = (picks.contains(&i), i == self.cur);
                let t = ui.t;
                if slide.hide {
                    ui.p.fill(q, t.paper.alpha(0.55))
                }
                if sel {
                    ui.p.round_stroke(
                        q.inset(-2.5, -2.5),
                        5.,
                        if focused || cur {
                            t.accent
                        } else {
                            t.accent.alpha(0.6)
                        },
                        if cur { 3. } else { 2. },
                    )
                } else {
                    ui.p.round_stroke(q.inset(-0.5, -0.5), 2., t.line_strong.alpha(0.6), 1.)
                }
                let num = digits(i + 1, ui.ar);
                let nr = if sorter {
                    rect(q.x, q.bottom() + 5., q.w, 20.)
                } else {
                    rect(if g.ar { q.right() + 4. } else { r.x + 3. }, q.y, 24., 20.)
                };
                if sel && !sorter {
                    ui.p.round(nr, 5., t.accent_soft)
                }
                let ink = if sel { t.accent } else { t.ink2 };
                ui.label(
                    nr,
                    &num,
                    12.5,
                    if sel { 600 } else { 500 },
                    ink,
                    Align::Center,
                );
                let mut mark = if sorter {
                    rect(
                        if g.ar { q.x + 4. } else { q.right() - 20. },
                        nr.y + 2.,
                        16.,
                        16.,
                    )
                } else {
                    rect(nr.center().x - 8., q.y + 24., 16., 16.)
                };
                let step = if sorter {
                    pt(if g.ar { 18. } else { -18. }, 0.)
                } else {
                    pt(0., 18.)
                };
                for (on, icon) in [
                    (slide.hide, "eyeOff"),
                    (slide.trans != Trans::None, "transition"),
                    (!slide.notes.is_empty(), "note"),
                ] {
                    if on && (sorter || mark.bottom() <= q.bottom()) {
                        ui.p.icon(icon, mark, 14., t.ink3);
                        mark = mark.offset(step.x, step.y)
                    }
                }
                let title = slide.title();
                let name = if ui.ar { "الشريحة" } else { "Slide" };
                let mut label = format!("{name} {num}");
                if !title.is_empty() {
                    label += &format!("  {title}")
                }
                ui.mem.access.push(Access {
                    id: ui.id(("film-slide", sorter, i)),
                    role: Role::ListItem,
                    label,
                    value: None,
                    rect: q,
                    on: Some(sel),
                    enabled: true,
                    focusable: false,
                })
            }
            if dragging {
                let to = drop_at(&g, r, s, self.deck.slides.len(), p);
                let t = ui.t;
                if g.cols == 1 {
                    let y = c.y + g.pad + to as f32 * g.pitch.1 - 6.;
                    ui.p.round(rect(r.x + 6., y - 1.5, r.w - 12., 3.), 1.5, t.accent)
                } else {
                    // After the last column the line stays on the same row.
                    let end = to > 0 && (to.is_multiple_of(g.cols) || to == self.deck.slides.len());
                    let q = g.cell(if end { to - 1 } else { to }, c);
                    let x = if end != g.ar {
                        q.right() + 12.
                    } else {
                        q.x - 12.
                    };
                    ui.p.round(rect(x - 1.5, q.y, 3., q.h), 1.5, t.accent)
                }
                let w = 96.;
                let q = rect(p.x + 10., p.y + 8., w, w * ratio);
                if let Some(th) = self.film.thumbs.get(&self.deck.slides[self.cur].id) {
                    ui.p.shadow(q, 3., 10., Color::BLACK.alpha(0.3));
                    ui.p.image_part(&th.image, q, None, 0.9);
                    ui.p.stroke(q, t.accent, 1.5)
                }
                if picks.len() > 1 {
                    let b = rect(q.right() - 12., q.y - 10., 24., 20.);
                    ui.p.round(b, 10., t.accent);
                    let s = digits(picks.len(), ui.ar);
                    ui.label(b, &s, 12., 600, t.accent_ink, Align::Center)
                }
            }
        });
        let items = if ui.popup_open(menu) {
            self.film_items(ui.ar)
        } else {
            vec![]
        };
        if let Some(i) = ui.menu(menu, &items, 0.) {
            self.command(&i.cmd, &i.arg, cx);
            ui.focus(id);
            ui.again()
        }
        if self.film.thumbs.len() > LIVE {
            let old = self.film.frame.saturating_sub(2);
            self.film.thumbs.retain(|_, t| t.used >= old)
        }
    }
    fn film_key(&mut self, k: u16, m: Mods, cols: usize, ar: bool, cx: &mut Cx) -> bool {
        let n = self.deck.slides.len();
        let i = self.cur;
        let grid = cols > 1;
        if (m.alt || (m.ctrl && m.shift)) && matches!(k, key::UP | key::DOWN) {
            let c = if k == key::UP { "slideup" } else { "slidedown" };
            return self.command(c, "", cx);
        }
        if m.ctrl || m.alt {
            return false;
        }
        let to = match k {
            key::UP => i.checked_sub(cols),
            key::DOWN => Some(i + cols).filter(|t| *t < n || !grid),
            key::LEFT | key::RIGHT if (k == key::RIGHT) != ar => Some(i + 1),
            key::LEFT | key::RIGHT => i.checked_sub(1),
            key::PGUP => Some(i.saturating_sub(5 * cols)),
            key::PGDN => Some(i + 5 * cols),
            key::HOME => Some(0),
            key::END => Some(n - 1),
            key::DELETE | key::BACK => return self.command("delslide", "", cx),
            key::ENTER => {
                self.film.focused = false;
                self.sorter = false;
                self.focus_stage = true;
                return true;
            }
            key::ESC if self.sorter => {
                self.sorter = false;
                self.focus_stage = true;
                return true;
            }
            _ => return false,
        };
        if let Some(to) = to {
            let to = to.min(n - 1);
            let a = self.film.anchor.min(n - 1);
            self.go(to);
            if m.shift {
                self.film.pick_range(a, to);
                self.film.anchor = a
            }
        }
        true
    }
    /// Draws a cached thumbnail. A few outdated ones are redrawn in each frame.
    fn thumb(&mut self, ui: &mut Ui, i: usize, r: Rect, start: Instant) {
        if !self.film.base.as_ref().is_some_and(|b| b.fits(&self.deck)) {
            self.film.forget();
            self.film.base = Some(Base::of(&self.deck))
        }
        let s = self.deck.slides[i].clone();
        let px = (r.w * ui.p.scale()).round().max(16.) as u32;
        let now = Instant::now();
        let busy = i == self.cur && self.gesture.is_some();
        let old = self.film.thumbs.get(&s.id);
        let stale =
            old.is_none_or(|t| t.stale || t.px != px || t.index != i || !Arc::ptr_eq(&t.slide, &s));
        if stale && !busy {
            // Typing redraws the thumbnail a few times per second, not on every key.
            let soon = old.is_some_and(|t| now - t.at < Duration::from_millis(140) && !t.stale);
            let full = now - start > Duration::from_millis(8);
            if soon || full {
                ui.wake(if soon { 150 } else { 1 })
            } else if let Some((w, h, d)) =
                render::pixels(&self.deck, i, px as f32 * 2., false, ui.ar, &mut self.cache)
            {
                let t = Thumb {
                    slide: s.clone(),
                    index: i,
                    px,
                    image: Image::from_bgra(w, h, d),
                    at: Instant::now(),
                    stale: false,
                    used: 0,
                };
                self.film.thumbs.insert(s.id, t);
            }
        }
        match self.film.thumbs.get_mut(&s.id) {
            Some(t) => {
                t.used = self.film.frame;
                ui.p.image(&t.image, r)
            }
            None => {
                let c = self.deck.pal(&s).color(slot(BG));
                ui.p.fill(r, c)
            }
        }
    }
}
