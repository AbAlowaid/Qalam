//! Presentation mode: full screen, or presenter view with notes, timer and the next slide.
use crate::editor::*;
use crate::model::*;
use crate::render::{self, Ctx};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use warraq_ui::editor::*;
use warraq_ui::gfx::{scale, then, translate, Dash, Painter};
use warraq_ui::text::{Align, Style};
use warraq_ui::theme::{pt, rect, rgb, Color, Point, Rect};
use warraq_ui::ui::*;

const TIME: f32 = 0.45;
const INK_RED: Color = rgb(0xE5484D);
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pointer {
    None,
    Laser,
    Pen,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cover {
    None,
    Black,
    White,
    End,
}
pub struct Show {
    pub at: usize,
    /// Slide being replaced, start of the transition and its direction.
    turn: Option<(usize, Instant, bool)>,
    pub presenter: bool,
    full: bool,
    started: Instant,
    pub cover: Cover,
    pub tool: Pointer,
    pub ink: HashMap<usize, Vec<Vec<Point>>>,
    drawing: bool,
    press: Option<(Point, bool)>,
    number: String,
    hud: Instant,
    wheel: Instant,
}
fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
/// Where the slide sits in an area.
struct Fit {
    k: f32,
    o: Point,
    page: Rect,
}
fn fit(d: &Deck, r: Rect) -> Fit {
    let k = (r.w / d.w).min(r.h / d.h).max(0.001);
    let (w, h) = (d.w * k, d.h * k);
    let c = r.center();
    let page = rect(c.x - w / 2., c.y - h / 2., w, h);
    Fit {
        k,
        o: pt(page.x, page.y),
        page,
    }
}
impl Minbar {
    pub fn start_show(&mut self, index: usize, presenter: bool, cx: &mut Cx) {
        self.cancel_gesture();
        self.leave_text();
        self.flush_field();
        self.crop = None;
        self.dialog = None;
        let n = self.deck.slides.len();
        // A hidden slide plays only when the show starts on it.
        let first = (index..n)
            .chain(0..index)
            .find(|i| !self.deck.slides[*i].hide || (*i == self.cur && index > 0))
            .unwrap_or(index);
        let now = Instant::now();
        self.show = Some(Show {
            at: first,
            turn: None,
            presenter,
            full: !presenter,
            started: now,
            cover: Cover::None,
            tool: Pointer::None,
            ink: HashMap::new(),
            drawing: false,
            press: None,
            number: String::new(),
            hud: now,
            wheel: now - Duration::from_secs(1),
        });
        if !presenter {
            cx.requests.push(Request::Fullscreen(true))
        }
    }
    pub fn stop_show(&mut self, cx: &mut Cx) {
        if let Some(s) = self.show.take() {
            if s.full {
                cx.requests.push(Request::Fullscreen(false))
            }
            self.go(s.at);
            self.focus_stage = true
        }
    }
    fn near(&self, from: usize, ahead: bool) -> Option<usize> {
        let open = |i: &usize| !self.deck.slides[*i].hide;
        if ahead {
            (from + 1..self.deck.slides.len()).find(open)
        } else {
            (0..from).rev().find(open)
        }
    }
    fn turn_to(&mut self, i: usize, ahead: bool) {
        if let Some(s) = &mut self.show {
            if i != s.at {
                s.turn = Some((s.at, Instant::now(), ahead));
                s.at = i
            }
            s.cover = Cover::None;
            s.drawing = false
        }
    }
    pub fn step_show(&mut self, ahead: bool, cx: &mut Cx) {
        let Some(s) = &self.show else { return };
        let (at, cover) = (s.at, s.cover);
        match (cover, ahead) {
            (Cover::End, true) => return self.stop_show(cx),
            (Cover::End, false) => {
                if let Some(s) = &mut self.show {
                    s.cover = Cover::None
                }
                return;
            }
            _ => {}
        }
        match self.near(at, ahead) {
            Some(i) => self.turn_to(i, ahead),
            None if ahead => {
                if let Some(s) = &mut self.show {
                    s.cover = Cover::End
                }
            }
            None => {}
        }
    }
    fn show_key(&mut self, k: u16, m: Mods, cx: &mut Cx) -> bool {
        let rtl = self.deck.rtl;
        let n = self.deck.slides.len();
        if m.ctrl || m.alt {
            return false;
        }
        let Some(s) = &mut self.show else {
            return false;
        };
        let set = |s: &mut Show, c: Cover| s.cover = if s.cover == c { Cover::None } else { c };
        let tool = |s: &mut Show, t: Pointer| s.tool = if s.tool == t { Pointer::None } else { t };
        let number = std::mem::take(&mut s.number);
        match k {
            key::ESC => {
                if s.tool != Pointer::None {
                    s.tool = Pointer::None
                } else {
                    self.stop_show(cx)
                }
            }
            _ if s.cover == Cover::End
                && !matches!(k, key::BACK | key::PGUP | key::UP | key::LEFT | key::RIGHT) =>
            {
                self.stop_show(cx)
            }
            0x30..=0x39 | 0x60..=0x69 => {
                let d = if k >= 0x60 { k - 0x60 } else { k - 0x30 };
                s.number = number + &d.to_string();
                s.number.truncate(5)
            }
            key::ENTER if !number.is_empty() => {
                let i = number.parse::<usize>().unwrap_or(1).clamp(1, n) - 1;
                let ahead = i > s.at;
                self.turn_to(i, ahead)
            }
            key::SPACE | key::ENTER | key::PGDN | key::DOWN => self.step_show(!m.shift, cx),
            key::BACK | key::PGUP | key::UP => self.step_show(false, cx),
            key::RIGHT => self.step_show(!rtl, cx),
            key::LEFT => self.step_show(rtl, cx),
            key::HOME => {
                if let Some(i) = (0..n).find(|i| !self.deck.slides[*i].hide) {
                    self.turn_to(i, false)
                }
            }
            key::END => {
                if let Some(i) = (0..n).rev().find(|i| !self.deck.slides[*i].hide) {
                    self.turn_to(i, true)
                }
            }
            0x42 | 0xBE => set(s, Cover::Black),
            0x57 | 0xBC => set(s, Cover::White),
            0x4C => tool(s, Pointer::Laser),
            0x50 => tool(s, Pointer::Pen),
            0x45 => {
                s.ink.remove(&s.at);
            }
            0x4E => s.presenter = !s.presenter,
            _ => return false,
        }
        true
    }
    pub fn show_command(&mut self, cmd: &str, cx: &mut Cx) -> bool {
        match cmd {
            "present" => self.stop_show(cx),
            "zoomin" | "zoomout" | "zoomreset" | "undo" | "redo" | "cut" | "copy" | "paste"
            | "selectall" | "find" | "replace" => {}
            _ => return false,
        }
        true
    }
    /// Link under a slide point.
    fn show_link(&mut self, q: Point) -> Option<Arc<str>> {
        let i = self.show.as_ref()?.at;
        let s = self.deck.slides[i].clone();
        let cx = Ctx::new(&self.deck, &s, i, false, false);
        for o in s.objs.iter().rev() {
            let l = o.local(q);
            if !o.r.contains(l) {
                continue;
            }
            if o.link.is_some() {
                return o.link.clone();
            }
            let Some(b) = o.body().filter(|b| {
                b.flow
                    .paras
                    .iter()
                    .any(|p| p.runs.iter().any(|r| r.1.link.is_some()))
            }) else {
                continue;
            };
            let t = render::text_rect(o);
            let p = pt(l.x - o.r.x - t.x, l.y - o.r.y - t.y);
            let lay = self.cache.body(o, None, &cx, &cx.number)?;
            if lay.over_text(p) {
                let c = lay.hit(p);
                let para = &b.flow.paras[c.para];
                let u = para.style_at(c.byte).link.clone();
                return u.or_else(|| para.style_at(c.byte + 1).link.clone());
            }
        }
        None
    }
    fn paint_show_slide(&mut self, p: &Painter, i: usize, ar: bool) {
        let s = self.deck.slides[i].clone();
        let cx = Ctx::new(&self.deck, &s, i, false, ar);
        p.clip(rect(0., 0., self.deck.w, self.deck.h), |p| {
            render::slide(p, &cx, &s, i, &mut self.cache)
        })
    }
    /// Draws the current slide, with its transition, into `page`.
    fn paint_turn(&mut self, ui: &mut Ui, f: &Fit) {
        let Some((at, turn)) = self.show.as_ref().map(|s| (s.at, s.turn)) else {
            return;
        };
        let (w, ar) = (self.deck.w, ui.ar);
        let kind = |d: &Deck, from: usize, ahead: bool| {
            // Going back plays the transition that led to the slide being left.
            d.slides[if ahead { at } else { from }].trans
        };
        let live = turn.filter(|(from, t, ahead)| {
            *from < self.deck.slides.len()
                && kind(&self.deck, *from, *ahead) != Trans::None
                && !ui.mem.reduced_motion
                && t.elapsed().as_secs_f32() < TIME
        });
        let m = then(scale(f.k, f.k), translate(f.o.x, f.o.y));
        let p = ui.p;
        p.push_clip(f.page);
        p.with(m, |p| {
            let Some((from, t, ahead)) = live else {
                return self.paint_show_slide(p, at, ar);
            };
            let v = ease(t.elapsed().as_secs_f32() / TIME);
            let side = if ahead != self.deck.rtl { 1. } else { -1. };
            match kind(&self.deck, from, ahead) {
                Trans::Push => {
                    p.with(translate(-side * w * v, 0.), |p| {
                        self.paint_show_slide(p, from, ar)
                    });
                    p.with(translate(side * w * (1. - v), 0.), |p| {
                        self.paint_show_slide(p, at, ar)
                    })
                }
                Trans::Cover => {
                    self.paint_show_slide(p, from, ar);
                    p.with(translate(side * w * (1. - v), 0.), |p| {
                        self.paint_show_slide(p, at, ar)
                    })
                }
                Trans::Wipe => {
                    self.paint_show_slide(p, from, ar);
                    let x = if side > 0. { w * (1. - v) } else { 0. };
                    p.clip(rect(x, 0., w * v, self.deck.h), |p| {
                        self.paint_show_slide(p, at, ar)
                    })
                }
                Trans::Zoom => {
                    self.paint_show_slide(p, from, ar);
                    let k = 0.82 + 0.18 * v;
                    let c = pt(w / 2., self.deck.h / 2.);
                    let m = then(
                        then(translate(-c.x, -c.y), scale(k, k)),
                        translate(c.x, c.y),
                    );
                    p.group(v, None, |p| p.with(m, |p| self.paint_show_slide(p, at, ar)))
                }
                _ => {
                    self.paint_show_slide(p, from, ar);
                    p.group(v, None, |p| self.paint_show_slide(p, at, ar))
                }
            }
        });
        if live.is_some() {
            ui.wake(8)
        } else if let Some(s) = &mut self.show {
            s.turn = None
        }
        if let Some(s) = &self.show {
            p.with(m, |p| {
                for l in s.ink.get(&at).into_iter().flatten() {
                    let mut d = String::new();
                    for (i, q) in l.iter().enumerate() {
                        d += &format!("{}{} {} ", if i == 0 { 'M' } else { 'L' }, q.x, q.y)
                    }
                    if l.len() == 1 {
                        d += &format!("L{} {}", l[0].x + 0.1, l[0].y)
                    }
                    p.path(&d, None, Some((INK_RED, 4., Dash::Solid)))
                }
            })
        }
        p.pop_clip()
    }
    /// Starts decoding the pictures of the next slide while this one is shown.
    fn warm_next(&mut self) {
        let Some(i) = self.show.as_ref().and_then(|s| self.near(s.at, true)) else {
            return;
        };
        let s = self.deck.slides[i].clone();
        for o in &s.objs {
            if let Kind::Picture(Picture { media: Some(m), .. }) = &o.kind {
                self.cache.image(m);
            }
        }
    }
    pub fn show_ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        let m = ui.mods();
        let id = ui.id("show");
        // A focused button keeps Enter and Space. Every other key drives the show.
        let on_button = ui.mem.key_nav && ui.mem.focus != id && ui.mem.focus != 0;
        if let Event::Key(k) = ui.ev {
            let button = on_button && matches!(k, key::ENTER | key::SPACE);
            if !button && k != key::TAB && self.show_key(k, m, cx) {
                ui.ev = Event::None;
                ui.again()
            }
        } else if matches!(ui.ev, Event::Text(_) | Event::Compose(_)) {
            ui.ev = Event::None
        }
        if self.show.is_none() {
            ui.again();
            return;
        }
        self.warm_next();
        if self.show.as_ref().is_some_and(|s| s.presenter) {
            self.presenter_ui(ui, area, id, cx);
            return;
        }
        ui.p.fill(area, Color::BLACK);
        let awake = self.show.as_ref().is_some_and(|s| {
            s.hud.elapsed() < Duration::from_millis(2800) || (on_button && s.cover == Cover::None)
        });
        if awake {
            let w = 470f32.min(area.w - 16.);
            let q = rect(area.center().x - w / 2., area.bottom() - 60., w, 44.);
            ui.layer(1, q, |ui| {
                ui.p.shadow(q, 10., 14., Color::BLACK.alpha(0.5));
                ui.p.round(q, 10., ui.t.paper);
                ui.p.round_stroke(q, 10., ui.t.line, 1.);
                self.controls(ui, q.inset(6., 6.), cx)
            });
            ui.wake(500)
        }
        if self.show.is_none() {
            ui.again();
            return;
        }
        self.show_stage(ui, area, id, cx)
    }
    /// Slide surface: clicks, swipes, pen and laser.
    fn show_stage(&mut self, ui: &mut Ui, area: Rect, id: Id, cx: &mut Cx) {
        let label = {
            let i = self.show.as_ref().map_or(0, |s| s.at);
            let n = self.deck.slides.len();
            let s = if ui.ar {
                digits(format!("الشريحة {} من {n}", i + 1), true)
            } else {
                format!("Slide {} of {n}", i + 1)
            };
            format!("{s}: {}", self.deck.slides[i].title())
        };
        let ev = ui.canvas(id, area, &label, None);
        let f = fit(&self.deck, area);
        let p = ui.pos();
        let q = pt((p.x - f.o.x) / f.k, (p.y - f.o.y) / f.k);
        let rtl = self.deck.rtl;
        let now = Instant::now();
        let over = ui.over(area);
        if let Some(s) = &mut self.show {
            if matches!(ev, Event::Move | Event::Down { .. }) {
                s.hud = now
            }
        }
        match ev {
            Event::Down {
                button: Button::Left,
                touch,
                ..
            } => {
                if let Some(s) = &mut self.show {
                    if s.tool == Pointer::Pen && s.cover == Cover::None {
                        s.drawing = true;
                        s.ink.entry(s.at).or_default().push(vec![q])
                    } else {
                        s.press = Some((p, touch))
                    }
                }
                ui.again()
            }
            Event::Move => {
                if let Some(s) = &mut self.show {
                    if s.drawing {
                        if let Some(l) = s.ink.get_mut(&s.at).and_then(|v| v.last_mut()) {
                            if l.len() < 20_000 {
                                l.push(q)
                            }
                        }
                    }
                }
                ui.again()
            }
            Event::Up {
                button: Button::Left,
            } => {
                let press = self.show.as_mut().and_then(|s| {
                    if std::mem::take(&mut s.drawing) {
                        s.press = None
                    }
                    s.press.take()
                });
                if let Some((a, touch)) = press {
                    let (dx, dy) = (p.x - a.x, p.y - a.y);
                    let link = (dx.abs() < 10. && dy.abs() < 10.)
                        .then(|| self.show_link(q))
                        .flatten();
                    if touch && dx.abs() > 50. && dx.abs() > dy.abs() * 1.4 {
                        self.step_show((dx < 0.) != rtl, cx)
                    } else if let Some(u) = link {
                        cx.requests.push(Request::Link(u.to_string()))
                    } else if dx.abs() < 10. && dy.abs() < 10. {
                        let x = (p.x - area.x) / area.w;
                        let back = touch && if rtl { x > 0.67 } else { x < 0.33 };
                        self.step_show(!back, cx)
                    }
                }
                ui.again()
            }
            Event::Up {
                button: Button::Right,
            } => {
                self.step_show(false, cx);
                ui.again()
            }
            Event::Cancel => {
                if let Some(s) = &mut self.show {
                    (s.drawing, s.press) = (false, None)
                }
            }
            Event::Wheel { dy, .. } if dy != 0. => {
                // One notch turns one slide, however many events the wheel sends.
                let ready = self
                    .show
                    .as_ref()
                    .is_some_and(|s| s.wheel.elapsed() > Duration::from_millis(350));
                if ready {
                    if let Some(s) = &mut self.show {
                        s.wheel = now
                    }
                    self.step_show(dy < 0., cx)
                }
                ui.again()
            }
            Event::Key(k) => ui.give_back(Event::Key(k)),
            _ => {}
        }
        let Some((cover, tool, number)) = self
            .show
            .as_ref()
            .map(|s| (s.cover, s.tool, s.number.clone()))
        else {
            return;
        };
        match cover {
            Cover::None => {
                self.paint_turn(ui, &f);
                if over && tool == Pointer::None && self.show_link(q).is_some() {
                    ui.cursor(Cursor::Hand)
                }
            }
            Cover::Black | Cover::End => ui.p.fill(area, Color::BLACK),
            Cover::White => ui.p.fill(area, Color::WHITE),
        }
        if cover == Cover::End {
            let s = ui
                .tr(
                    "End of the presentation. Press any key to leave.",
                    "انتهى العرض. اضغط أي مفتاح للخروج.",
                )
                .to_owned();
            ui.label(area, &s, 16., 400, Color::WHITE.alpha(0.75), Align::Center)
        }
        if tool == Pointer::Laser && over {
            let dot = |r: f32| rect(p.x - r, p.y - r, r * 2., r * 2.);
            ui.p.ellipse(dot(16.), INK_RED.alpha(0.18));
            ui.p.ellipse(dot(10.), INK_RED.alpha(0.3));
            ui.p.ellipse(dot(5.), INK_RED);
            ui.p.ellipse(dot(2.), Color::WHITE)
        } else if tool == Pointer::Pen && over {
            ui.cursor(Cursor::Cross)
        }
        if !number.is_empty() {
            let q = rect(area.center().x - 60., area.y + 24., 120., 44.);
            ui.p.round(q, 10., Color::BLACK.alpha(0.75));
            let s = digits(number, ui.ar);
            ui.label(q, &s, 20., 600, Color::WHITE, Align::Center)
        }
    }
    fn controls(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let Some(s) = &self.show else { return };
        let (at, tool, cover, presenter) = (s.at, s.tool, s.cover, s.presenter);
        let time = s.started.elapsed().as_secs();
        let has_ink = s.ink.contains_key(&at);
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let (back, ahead) = if ar {
            ("chevR", "chevL")
        } else {
            ("chevL", "chevR")
        };
        let mut act = 0u16;
        let mut q = r;
        let mut b = |ui: &mut Ui, icon: &str, tip: &str, on: bool, live: bool, k: u16| {
            let (a, rest) = q.start(32., ar);
            q = rest;
            if ui.icon_button(("show", k), a, icon, tip, on, live).clicked {
                act = k
            }
        };
        b(
            ui,
            back,
            l("Previous slide", "الشريحة السابقة"),
            false,
            self.near(at, false).is_some(),
            key::PGUP,
        );
        b(
            ui,
            ahead,
            l("Next slide", "الشريحة التالية"),
            false,
            true,
            key::PGDN,
        );
        b(
            ui,
            "laser",
            l("Laser pointer (L)", "مؤشر ليزر (L)"),
            tool == Pointer::Laser,
            true,
            0x4C,
        );
        b(
            ui,
            "pen",
            l("Pen (P)", "قلم (P)"),
            tool == Pointer::Pen,
            true,
            0x50,
        );
        b(
            ui,
            "eraser",
            l("Clear drawings (E)", "مسح الرسم (E)"),
            false,
            has_ink,
            0x45,
        );
        b(
            ui,
            "notes",
            l("Speaker notes (N)", "ملاحظات المتحدث (N)"),
            presenter,
            true,
            0x4E,
        );
        b(
            ui,
            "blackout",
            l("Black screen (B)", "شاشة سوداء (B)"),
            cover == Cover::Black,
            true,
            0x42,
        );
        let (x, rest) = q.end(32., ar);
        let tip = l("End presentation (Esc)", "إنهاء العرض (Esc)");
        let end = ui
            .icon_button("show-end", x, "close", tip, false, true)
            .clicked;
        let n = self.deck.slides.len();
        let (c, rest) = rest.start(82f32.min(rest.w / 2.), ar);
        let s = digits(format!("{} / {n}", at + 1), ar);
        ui.label(c, &s, 13., 500, ui.t.ink, Align::Center);
        let s = digits(clock(time), ar);
        ui.label(rest, &s, 13., 400, ui.t.ink2, Align::Center);
        if end {
            self.stop_show(cx);
            ui.again()
        } else if act != 0 {
            if act == 0x45 {
                if let Some(s) = &mut self.show {
                    s.ink.remove(&at);
                }
            } else {
                self.show_key(act, Mods::default(), cx);
            }
            let id = ui.id("show");
            ui.focus(id);
            ui.again()
        }
    }
    fn presenter_ui(&mut self, ui: &mut Ui, area: Rect, id: Id, cx: &mut Cx) {
        let ar = ui.ar;
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        ui.p.fill(area, ui.t.desk);
        let r = area.inset(12., 12.);
        let (foot, body) = r.bottom_strip(44.);
        ui.p.round(foot, 10., ui.t.paper);
        self.controls(ui, foot.inset(6., 6.), cx);
        let Some(at) = self.show.as_ref().map(|s| s.at) else {
            return;
        };
        let body = rect(body.x, body.y, body.w, body.h - 12.);
        let wide = body.w > body.h * 1.1;
        let (main, side) = if wide {
            let (a, b) = body.start(body.w * 0.62, ar);
            (a, b.end(b.w - 12., ar).0)
        } else {
            let (a, b) = body.top(body.h * 0.5);
            (a, b.top(12.).1)
        };
        ui.p.fill(main, Color::BLACK);
        self.show_stage(ui, main, id, cx);
        if self.show.is_none() {
            return;
        }
        let h = side.w * self.deck.h / self.deck.w;
        let h = (h + 26.).min(side.h * 0.42);
        let (next, notes) = side.top(h);
        let (cap, pic) = next.top(22.);
        ui.label(
            cap,
            l("Next slide", "الشريحة التالية"),
            13.,
            600,
            ui.t.ink2,
            Align::Start,
        );
        let f = fit(&self.deck, rect(pic.x, pic.y, pic.w, pic.h - 4.));
        match self.near(at, true) {
            Some(i) => {
                ui.p.with(then(scale(f.k, f.k), translate(f.o.x, f.o.y)), |p| {
                    self.paint_show_slide(p, i, ar)
                });
                ui.p.stroke(f.page, ui.t.line_strong, 1.)
            }
            None => {
                ui.p.fill(f.page, Color::BLACK);
                let s = l("End of the presentation", "نهاية العرض");
                ui.label(f.page, s, 14., 400, Color::WHITE.alpha(0.8), Align::Center)
            }
        }
        let notes = notes.top(8.).1;
        let (cap, r) = notes.top(24.);
        ui.label(
            cap,
            l("Speaker notes", "ملاحظات المتحدث"),
            13.,
            600,
            ui.t.ink2,
            Align::Start,
        );
        ui.p.round(r, 8., ui.t.paper);
        let text = self.deck.slides[at].notes.clone();
        let empty = text.trim().is_empty();
        let text = if empty {
            l("No notes for this slide.", "لا ملاحظات لهذه الشريحة.").to_owned()
        } else {
            text
        };
        let q = r.inset(14., 10.);
        let para = warraq_ui::text::Para {
            width: (q.w - 12.).max(40.),
            wrap: true,
            rtl: warraq_ui::text::first_strong(&text).unwrap_or(ar),
            ..Default::default()
        };
        let lay = ui.layout(&text, &Style::ui(18., 400), &para);
        let c = if empty { ui.t.ink3 } else { ui.t.ink };
        let shift = if ar { 12. } else { 0. };
        ui.scroll(("show-notes", at), q, lay.height, |ui, a| {
            ui.p.text(&lay, pt(a.x + shift, a.y), c)
        });
        ui.wake(1000)
    }
}
fn clock(s: u64) -> String {
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
