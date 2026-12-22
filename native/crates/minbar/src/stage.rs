//! The slide on the desk: hit testing, selection, dragging, resizing, rotating and typing.
//! A gesture never edits step by step. Each pointer move starts again from the state before the
//! press, so cancelling is exact and a release makes one undo step.
use crate::editor::*;
use crate::model::*;
use crate::render::{self, Ctx};
use crate::shapes;
use std::sync::Arc;
use warraq_ui::edit::{pos, word_at, Pos};
use warraq_ui::editor::*;
use warraq_ui::gfx::{rotate, scale, then, translate, Dash, Matrix3x2, Painter};
use warraq_ui::path::{parse, Seg};
use warraq_ui::text::Style;
use warraq_ui::theme::{pt, rect, rgb, Color, Point, Rect};
use warraq_ui::ui::*;

#[derive(Clone, Debug)]
pub struct Typing {
    pub id: u32,
    pub cell: Option<(usize, usize)>,
    /// Fixed end of the selection.
    pub a: Pos,
    /// Caret.
    pub b: Pos,
    /// Look for the next typed letters, chosen without a selection.
    pub style: Option<Style>,
    pub goal: Option<f32>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    Move(Vec<u32>),
    /// Handle direction: -1, 0 or 1 on each axis.
    Resize(i8, i8),
    Rotate,
    /// Start (true) or end of a line.
    End(bool),
    Marquee,
    Pan(Point),
    Text,
    Column(usize),
    Row(usize),
    /// Moves the picture inside its frame.
    CropMove,
    Crop(i8, i8),
}
/// What a press without movement does on release.
#[derive(Clone, Debug, PartialEq)]
enum Tap {
    None,
    Only(u32),
    Toggle(u32),
    Type(u32, Option<(usize, usize)>, Point),
    Picture(u32),
}
pub struct Gesture {
    pub kind: Drag,
    before: Snap,
    /// Crop and typing state to restore.
    start: Point,
    from: Point,
    pub moved: bool,
    touch: bool,
    tap: Tap,
    base: Vec<u32>,
    /// Alignment guides: vertical?, position, from, to.
    guides: Vec<(bool, f32, f32, f32)>,
}
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub r: Rect,
    /// DIPs per point.
    pub k: f32,
    pub o: Point,
}
impl View {
    pub fn to_slide(self, p: Point) -> Point {
        pt((p.x - self.o.x) / self.k, (p.y - self.o.y) / self.k)
    }
    pub fn to_screen(self, p: Point) -> Point {
        pt(self.o.x + p.x * self.k, self.o.y + p.y * self.k)
    }
    pub fn rect(&self, r: Rect) -> Rect {
        let p = self.to_screen(pt(r.x, r.y));
        rect(p.x, p.y, r.w * self.k, r.h * self.k)
    }
    fn matrix(&self) -> Matrix3x2 {
        then(scale(self.k, self.k), translate(self.o.x, self.o.y))
    }
}
const DIP: f32 = 4. / 3.;
const HANDLES: [(i8, i8); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
];
const GUIDE: Color = rgb(0xE0218A);

/// Even-odd point test against path data.
fn inside(d: &str, q: Point) -> bool {
    let mut odd = false;
    let mut edge = |a: Point, b: Point| {
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd
        }
    };
    let (mut at, mut first) = (pt(0., 0.), pt(0., 0.));
    for s in parse(d) {
        match s {
            Seg::Move(p) => {
                edge(at, first);
                (at, first) = (p, p)
            }
            Seg::Line(p) => {
                edge(at, p);
                at = p
            }
            Seg::Cubic(a, b, c) => {
                let o = at;
                for i in 1..=12 {
                    let t = i as f32 / 12.;
                    let u = 1. - t;
                    let f = |w: f32, x: f32, y: f32, z: f32| {
                        u * u * u * w + 3. * u * u * t * x + 3. * u * t * t * y + t * t * t * z
                    };
                    let p = pt(f(o.x, a.x, b.x, c.x), f(o.y, a.y, b.y, c.y));
                    edge(at, p);
                    at = p
                }
            }
            Seg::Close => {
                edge(at, first);
                at = first
            }
        }
    }
    edge(at, first);
    odd
}
fn segment(q: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t = if l > 0. {
        (((q.x - a.x) * dx + (q.y - a.y) * dy) / l).clamp(0., 1.)
    } else {
        0.
    };
    ((q.x - a.x - dx * t).powi(2) + (q.y - a.y - dy * t).powi(2)).sqrt()
}
#[derive(PartialEq, Clone, Copy)]
enum Touch {
    Miss,
    /// Inside the frame, but nothing visible is there.
    Soft,
    Solid,
}
/// How a slide point meets an object. `slack` widens thin lines, in points.
fn touches(o: &Obj, q: Point, slack: f32) -> Touch {
    if o.hidden {
        return Touch::Miss;
    }
    let l = o.local(q);
    let r = o.r;
    let near = r.inset(-slack, -slack).contains(l);
    match &o.kind {
        Kind::Wire(w) => {
            let x = if o.flip_h { r.right() - l.x } else { l.x - r.x };
            let y = if o.flip_v {
                r.bottom() - l.y
            } else {
                l.y - r.y
            };
            let v = render::wire_points(r.w, r.h, w.route);
            let d = v
                .windows(2)
                .map(|s| segment(pt(x, y), s[0], s[1]))
                .fold(f32::MAX, f32::min);
            if d <= w.line.width / 2. + slack {
                Touch::Solid
            } else {
                Touch::Miss
            }
        }
        _ if !near => Touch::Miss,
        Kind::Shape(s) => {
            let box_like = s.geom.as_ref() == "rect" && s.path.is_none();
            let filled = s.fill != Fill::None;
            let hit = box_like || {
                let d = match &s.path {
                    Some(f) => shapes::freeform(f, r.w, r.h),
                    None => shapes::path(&s.geom, r.w, r.h, s.adj).0,
                };
                let x = if o.flip_h { r.right() - l.x } else { l.x - r.x };
                let y = if o.flip_v {
                    r.bottom() - l.y
                } else {
                    l.y - r.y
                };
                let p = pt(x, y);
                inside(&d, p)
                    || [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)]
                        .iter()
                        .any(|s| inside(&d, pt(p.x + s.0 * slack, p.y + s.1 * slack)))
            };
            match (hit, filled) {
                (true, true) => Touch::Solid,
                (true, false) => {
                    let edge = !r.inset(slack, slack).contains(l) && s.line.is_some();
                    if edge || o.ph.is_some() {
                        Touch::Solid
                    } else {
                        Touch::Soft
                    }
                }
                // The corners around a round shape belong to what is behind it.
                (false, _) if s.body.flow.is_empty() => Touch::Miss,
                (false, _) => Touch::Miss,
            }
        }
        Kind::Group(v) => {
            let l = if o.flip_h || o.flip_v {
                let c = r.center();
                pt(
                    if o.flip_h { 2. * c.x - l.x } else { l.x },
                    if o.flip_v { 2. * c.y - l.y } else { l.y },
                )
            } else {
                l
            };
            v.iter()
                .map(|c| touches(c, l, slack))
                .fold(Touch::Miss, |a, b| match (a, b) {
                    (Touch::Solid, _) | (_, Touch::Solid) => Touch::Solid,
                    (Touch::Soft, _) | (_, Touch::Soft) => Touch::Soft,
                    _ => Touch::Miss,
                })
        }
        _ => Touch::Solid,
    }
}

impl Minbar {
    /// Topmost object under a slide point. Visible ink wins over the empty middle of a text box.
    pub fn hit(&mut self, q: Point, k: f32) -> Option<u32> {
        let slack = 5. / k;
        let s = self.slide().clone();
        let mut soft = None;
        for o in s.objs.iter().rev() {
            match touches(o, q, slack) {
                Touch::Solid => return soft.filter(|_| self.is_wide(o)).or(Some(o.id)),
                Touch::Soft => {
                    let l = o.local(q);
                    let t = render::text_rect(o);
                    let cx = Ctx::new(&self.deck, &s, self.cur, true, false);
                    let over = o.body().is_some_and(|b| !b.flow.is_empty())
                        && self
                            .cache
                            .body(o, None, &cx, &cx.number)
                            .is_some_and(|b| b.over_text(pt(l.x - o.r.x - t.x, l.y - o.r.y - t.y)));
                    if over {
                        return Some(o.id);
                    }
                    soft.get_or_insert(o.id);
                }
                Touch::Miss => {}
            }
        }
        soft
    }
    /// A backdrop as large as the slide does not win over a text box in front of it.
    fn is_wide(&self, o: &Obj) -> bool {
        o.r.w * o.r.h > self.deck.w * self.deck.h * 0.6
    }
    fn view(&mut self, r: Rect) -> View {
        let (w, h) = (self.deck.w, self.deck.h);
        let pad = if r.w < 520. { 12. } else { 26. };
        if self.fit {
            let k = ((r.w - 2. * pad) / w).min((r.h - 2. * pad) / h);
            self.zoom = (k / DIP).clamp(0.05, 4.);
            self.pan = pt(0., 0.)
        }
        let k = self.zoom * DIP;
        let over = |s: f32, v: f32| ((s + 2. * pad - v) / 2.).max(0.);
        let (mx, my) = (over(w * k, r.w), over(h * k, r.h));
        self.pan = pt(self.pan.x.clamp(-mx, mx), self.pan.y.clamp(-my, my));
        let c = r.center();
        View {
            r,
            k,
            o: pt(c.x + self.pan.x - w * k / 2., c.y + self.pan.y - h * k / 2.),
        }
    }
    pub fn stage_ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        ui.p.fill(area, ui.t.desk);
        let area = self.find_ui(ui, area, cx);
        let mut r = area;
        let probe = self.view(r);
        let pad = 52.;
        let (cw, ch) = (self.deck.w * probe.k + pad, self.deck.h * probe.k + pad);
        let (tall, broad) = (ch > r.h + 1. && !self.fit, cw > r.w + 1. && !self.fit);
        if tall {
            let (bar, rest) = r.end(12., ui.ar);
            let max = ch - bar.h;
            let id = ui.id("stage-v");
            let old = max / 2. - self.pan.y;
            let new = ui.scrollbar(id, bar, ch, old);
            if (new - old).abs() > 0.01 {
                self.pan.y = max / 2. - new
            }
            r = rest
        }
        if broad {
            let (bar, rest) = r.bottom_strip(12.);
            let max = cw - bar.w;
            let id = ui.id("stage-h");
            let old = max / 2. - self.pan.x;
            let new = ui.scrollbar_h(id, bar, cw, old);
            if (new - old).abs() > 0.01 {
                self.pan.x = max / 2. - new
            }
            r = rest
        }
        let mut v = self.view(r);
        let id = ui.id("stage");
        if std::mem::take(&mut self.focus_stage) {
            ui.focus(id)
        }
        let name = ui.tr("Slide", "الشريحة").to_owned();
        let value = self.typing.as_ref().and_then(|t| {
            self.body_of(t.id, t.cell)
                .map(|b| b.flow.text().replace(BREAK, "\n"))
        });
        let tab = matches!(ui.ev, Event::Key(key::TAB)) && ui.focused(id) && ui.receives_keys();
        let ev = ui.canvas(id, r, &name, value);
        if self.gesture.is_some()
            && !ui.is_active(id)
            && !matches!(ev, Event::Up { .. } | Event::Cancel)
        {
            // The release went elsewhere, for example to another window.
            self.cancel_gesture();
            ui.again()
        }
        if ui.focused(id) {
            self.film.focused = false
        }
        let menu = ui.id("stage-menu");
        let m = ui.mods();
        let p = ui.pos();
        match ev {
            Event::None => {}
            Event::Move => {
                if self.gesture.is_some() {
                    self.drag(p, &v, m);
                    ui.again()
                } else {
                    let c = self.hover_cursor(p, &v);
                    ui.cursor(c)
                }
            }
            Event::Down {
                button: Button::Left,
                clicks,
                touch,
            } => {
                self.press(p, &v, clicks, touch, m, cx);
                ui.again()
            }
            Event::Down {
                button: Button::Right,
                ..
            } => {
                let q = v.to_slide(p);
                let typing_here = self
                    .typing
                    .as_ref()
                    .map(|t| t.id)
                    .is_some_and(|i| self.hit(q, v.k) == Some(i));
                if !typing_here {
                    self.leave_text();
                    match self.hit(q, v.k) {
                        Some(i) if self.sel.contains(&i) => {}
                        Some(i) => {
                            self.sel = vec![i];
                            // The cell menu needs to know which cell was meant.
                            if let Some(c) = self.cell_at(i, q) {
                                self.start_typing(i, Some(c), Some(q))
                            }
                        }
                        None => self.sel.clear(),
                    }
                }
                ui.again()
            }
            Event::Down {
                button: Button::Middle,
                ..
            } => self.gesture = Some(self.begin(Drag::Pan(self.pan), p, &v, false, Tap::None)),
            Event::Up {
                button: Button::Right,
            } => ui.open_menu_at_pointer(menu),
            Event::Up { .. } => {
                self.release(cx);
                ui.again()
            }
            Event::Cancel => {
                self.cancel_gesture();
                ui.again()
            }
            Event::Zoom(f) => {
                let c = r.center();
                self.set_zoom(self.zoom * f, Some(pt(p.x - c.x, p.y - c.y)));
                ui.again()
            }
            Event::Wheel { dx, dy } => {
                if tall || broad {
                    if m.shift && dx == 0. {
                        self.pan.x += dy
                    } else {
                        self.pan = pt(self.pan.x + dx, self.pan.y + dy)
                    }
                } else if self.gesture.is_none() {
                    self.wheel += dy;
                    if self.wheel.abs() >= 90. {
                        let next = self.wheel < 0.;
                        self.wheel = 0.;
                        if next {
                            self.go(self.cur + 1)
                        } else {
                            self.go(self.cur.saturating_sub(1))
                        }
                    }
                }
                ui.again()
            }
            Event::Key(k) => {
                let used = if self.gesture.is_some() {
                    if k == key::ESC {
                        self.cancel_gesture()
                    }
                    true
                } else if k == key::APPS {
                    let at = self
                        .selected()
                        .first()
                        .map_or(r.center(), |o| v.to_screen(o.r.center()));
                    ui.open_popup(menu, rect(at.x, at.y, 0., 0.));
                    true
                } else if self.typing.is_some() {
                    self.key_text(k, m)
                } else {
                    self.key_stage(k, m, cx)
                };
                if used {
                    ui.again()
                } else if tab {
                    ui.give_back(Event::Key(key::TAB))
                }
            }
            Event::Text(s) => {
                let s: String = s.chars().filter(|c| !c.is_control()).collect();
                if !s.is_empty() && (!m.ctrl || m.alt) && self.gesture.is_none() {
                    if self.typing.is_none() {
                        if let Some(o) = self.only().filter(|o| can_type(o)) {
                            self.start_typing(o.id, None, None)
                        }
                    }
                    if self.typing.is_some() {
                        self.type_text(&s, 1)
                    }
                    ui.again()
                }
            }
            Event::Compose(s) => {
                self.compose(&s);
                ui.again()
            }
            e => ui.give_back(e),
        }
        if self.fit {
            v = self.view(r)
        }
        self.paint_stage(ui, &v);
        self.describe_objects(ui, &v);
        let items = if ui.popup_open(menu) {
            self.context_items(ui.ar)
        } else {
            vec![]
        };
        if let Some(i) = ui.menu(menu, &items, 0.) {
            self.command(&i.cmd, &i.arg, cx);
            self.focus_stage = true;
            ui.again()
        }
    }
    /// Lists the objects for screen readers.
    fn describe_objects(&self, ui: &mut Ui, v: &View) {
        for o in self.slide().objs.iter().take(400) {
            let mut label = o.kind_label(ui.ar).to_owned();
            let text = o.body().map(|b| b.flow.text()).unwrap_or_default();
            let more = if o.alt.is_empty() { &text } else { &o.alt };
            if !more.trim().is_empty() {
                label += ": ";
                label.extend(more.chars().take(200))
            }
            ui.mem.access.push(Access {
                id: ui.id(("object", o.id)),
                role: Role::Group,
                label,
                value: None,
                rect: v.rect(o.bounds()),
                on: Some(self.sel.contains(&o.id)),
                enabled: !o.lock,
                focusable: false,
            })
        }
    }
    fn begin(&self, kind: Drag, p: Point, v: &View, touch: bool, tap: Tap) -> Gesture {
        Gesture {
            kind,
            before: self.snap(),
            start: p,
            from: v.to_slide(p),
            moved: false,
            touch,
            tap,
            base: self.sel.clone(),
            guides: vec![],
        }
    }
    /// Handle of the selection under a screen point.
    fn handle_at(&self, p: Point, v: &View) -> Option<Drag> {
        let near = |a: Point, d: f32| (a.x - p.x).abs() <= d && (a.y - p.y).abs() <= d;
        if let Some(o) = self.only() {
            if o.lock {
                return None;
            }
            if o.is_wire() {
                let (a, b) = o.ends();
                if near(v.to_screen(b), 8.) {
                    return Some(Drag::End(false));
                }
                if near(v.to_screen(a), 8.) {
                    return Some(Drag::End(true));
                }
                return None;
            }
            let crop = self.crop == Some(o.id);
            if !crop && near(self.rotor(&o, v), 9.) {
                return Some(Drag::Rotate);
            }
            let hit = HANDLES
                .iter()
                // Corners win over sides on small objects.
                .filter(|h| h.0 != 0 && h.1 != 0)
                .chain(HANDLES.iter().filter(|h| h.0 == 0 || h.1 == 0))
                .find(|h| side_fits(o.r, v.k, **h) && near(handle_point(&o, v, **h), 7.))?;
            return Some(if crop {
                Drag::Crop(hit.0, hit.1)
            } else {
                Drag::Resize(hit.0, hit.1)
            });
        }
        let b = self.group_box()?;
        let g = Obj::new("", b, Kind::Group(vec![]));
        HANDLES
            .iter()
            .filter(|h| h.0 != 0 && h.1 != 0)
            .chain(HANDLES.iter().filter(|h| h.0 == 0 || h.1 == 0))
            .find(|h| near(handle_point(&g, v, **h), 7.))
            .map(|h| Drag::Resize(h.0, h.1))
    }
    /// Common frame of several selected objects.
    fn group_box(&self) -> Option<Rect> {
        if self.sel.len() < 2 {
            return None;
        }
        self.selected()
            .iter()
            .filter(|o| !o.lock)
            .map(|o| o.bounds())
            .reduce(|a, b| a.union(&b))
    }
    fn rotor(&self, o: &Obj, v: &View) -> Point {
        let r = v.rect(o.r);
        turn(pt(r.center().x, r.y - 24.), r.center(), o.rot)
    }
    fn hover_cursor(&mut self, p: Point, v: &View) -> Cursor {
        match self.handle_at(p, v) {
            Some(Drag::Resize(x, y) | Drag::Crop(x, y)) => {
                let rot = self.only().map_or(0., |o| o.rot);
                let a = ((y as f32).atan2(x as f32).to_degrees() + rot).rem_euclid(180.);
                return match a {
                    a if !(22.5..157.5).contains(&a) => Cursor::SizeWE,
                    a if a < 67.5 => Cursor::SizeNWSE,
                    a if a < 112.5 => Cursor::SizeNS,
                    _ => Cursor::SizeNESW,
                };
            }
            Some(Drag::Rotate) => return Cursor::Hand,
            Some(_) => return Cursor::Cross,
            None => {}
        }
        let q = v.to_slide(p);
        match self.border_at(q, v.k) {
            Some(Drag::Column(_)) => return Cursor::SizeWE,
            Some(_) => return Cursor::SizeNS,
            None => {}
        }
        if self.painter.is_some() {
            return Cursor::Cross;
        }
        let Some(id) = self.hit(q, v.k) else {
            return Cursor::Arrow;
        };
        if self.typing.as_ref().is_some_and(|t| t.id == id) {
            return Cursor::Text;
        }
        let Some(o) = self.slide().find(id) else {
            return Cursor::Arrow;
        };
        if o.is_empty_ph() && !o.is_role(PhRole::Picture) {
            Cursor::Text
        } else if o.lock {
            Cursor::Arrow
        } else {
            Cursor::Move
        }
    }
    /// Inner border of the selected table under a slide point.
    fn border_at(&self, q: Point, k: f32) -> Option<Drag> {
        let o = self.only().filter(|o| !o.lock)?;
        let Kind::Table(t) = &o.kind else {
            return None;
        };
        let l = o.local(q);
        let l = pt(l.x - o.r.x, l.y - o.r.y);
        if !rect(0., 0., o.r.w, o.r.h).contains(l) {
            return None;
        }
        let slack = 4. / k;
        let x = if t.rtl { o.r.w - l.x } else { l.x };
        let mut at = 0.;
        for (j, w) in t.cols[..t.cols.len() - 1].iter().enumerate() {
            at += w;
            if (x - at).abs() < slack {
                return Some(Drag::Column(j));
            }
        }
        let mut at = 0.;
        for (i, r) in t.rows[..t.rows.len() - 1].iter().enumerate() {
            at += r.h;
            if (l.y - at).abs() < slack {
                return Some(Drag::Row(i));
            }
        }
        None
    }
    pub fn cell_at(&self, id: u32, q: Point) -> Option<(usize, usize)> {
        let o = obj_ref(&self.slide().objs, id)?;
        let Kind::Table(t) = &o.kind else {
            return None;
        };
        let l = o.local(q);
        t.hit(pt(l.x - o.r.x, l.y - o.r.y))
    }
    #[allow(clippy::too_many_arguments)]
    fn press(&mut self, p: Point, v: &View, clicks: u8, touch: bool, m: Mods, cx: &mut Cx) {
        self.wheel = 0.;
        self.flush_field();
        let q = v.to_slide(p);
        let add = m.shift || m.ctrl;
        if let Some((s, f)) = self.painter.take() {
            // One press paints the copied look and never moves anything.
            if let Some(id) = self.hit(q, v.k) {
                self.leave_text();
                self.sel = vec![id];
                self.style_edit(0, |x| {
                    let (object, link) = (x.object, x.link.clone());
                    *x = s.clone();
                    (x.object, x.link) = (object, link)
                });
                self.para_edit(0, |x| {
                    (x.align, x.line, x.before, x.after) = (f.align, f.line, f.before, f.after)
                })
            }
            return;
        }
        if let Some(h) = self.handle_at(p, v) {
            if matches!(h, Drag::Resize(..) | Drag::Rotate) {
                self.leave_text()
            }
            self.gesture = Some(self.begin(h, p, v, touch, Tap::None));
            return;
        }
        if let Some(id) = self.crop {
            if self.hit(q, v.k) == Some(id) {
                self.gesture = Some(self.begin(Drag::CropMove, p, v, touch, Tap::None));
                return;
            }
            self.crop = None
        }
        if let Some(b) = self.border_at(q, v.k).filter(|_| clicks == 1 && !add) {
            self.leave_text();
            self.gesture = Some(self.begin(b, p, v, touch, Tap::None));
            return;
        }
        let hit = self.hit(q, v.k);
        if let Some(t) = self.typing.clone() {
            let cell = self.cell_at(t.id, q);
            if hit == Some(t.id) || self.nested(t.id, hit) {
                if cell.is_some() && cell != t.cell {
                    self.start_typing(t.id, cell, Some(q))
                } else {
                    self.click_text(q, clicks, m.shift)
                }
                self.gesture = Some(self.begin(Drag::Text, p, v, touch, Tap::None));
                return;
            }
            self.leave_text()
        }
        let Some(id) = hit else {
            let g = self.begin(Drag::Marquee, p, v, touch, Tap::None);
            self.gesture = Some(if touch {
                Gesture {
                    kind: Drag::Pan(self.pan),
                    ..g
                }
            } else {
                g
            });
            if !add {
                self.sel.clear();
                if let Some(g) = &mut self.gesture {
                    g.base.clear()
                }
            }
            return;
        };
        let Some(o) = self.slide().find(id).cloned() else {
            return;
        };
        let was = self.sel.contains(&id);
        if clicks >= 2 && !add {
            self.sel = vec![id];
            return self.open_at(&o, q, cx);
        }
        let single = was && self.sel.len() == 1;
        let tap = if add && was {
            Tap::Toggle(id)
        } else if o.is_empty_ph() && !add && (!was || single) {
            if o.is_role(PhRole::Picture) {
                Tap::Picture(id)
            } else {
                Tap::Type(id, None, q)
            }
        } else if single && !add && !o.lock {
            match &o.kind {
                Kind::Table(_) => match self.cell_at(id, q) {
                    Some(c) => Tap::Type(id, Some(c), q),
                    None => Tap::None,
                },
                Kind::Shape(_) if self.over_text(&o, q) => Tap::Type(id, None, q),
                _ => Tap::None,
            }
        } else if was && !add {
            Tap::Only(id)
        } else {
            Tap::None
        };
        if touch && !was {
            // A finger pans over unselected objects. A tap selects.
            let tap = match tap {
                Tap::None => Tap::Only(id),
                t => t,
            };
            self.gesture = Some(self.begin(Drag::Pan(self.pan), p, v, true, tap));
            return;
        }
        if o.lock {
            // Locked backgrounds let a marquee start on them. A click still selects them.
            let base = if add { self.sel.clone() } else { vec![] };
            let g = self.begin(
                Drag::Marquee,
                p,
                v,
                touch,
                if add { Tap::Toggle(id) } else { Tap::Only(id) },
            );
            self.sel = base.clone();
            self.gesture = Some(Gesture { base, ..g });
            return;
        }
        let g = self.begin(Drag::Move(vec![]), p, v, touch, tap);
        if !was {
            if add {
                self.sel.push(id)
            } else {
                self.sel = vec![id]
            }
        }
        let ids = self
            .selected()
            .iter()
            .filter(|o| !o.lock)
            .map(|o| o.id)
            .collect();
        self.gesture = Some(Gesture {
            kind: Drag::Move(ids),
            ..g
        })
    }
    /// Is `id` inside the group `hit`?
    fn nested(&self, id: u32, hit: Option<u32>) -> bool {
        hit.and_then(|h| self.slide().find(h))
            .is_some_and(|o| matches!(&o.kind, Kind::Group(v) if obj_ref(v, id).is_some()))
    }
    fn over_text(&mut self, o: &Arc<Obj>, q: Point) -> bool {
        let s = self.slide().clone();
        let cx = Ctx::new(&self.deck, &s, self.cur, true, false);
        let (l, t) = (o.local(q), render::text_rect(o));
        o.body().is_some_and(|b| !b.flow.is_empty())
            && self
                .cache
                .body(o, None, &cx, &cx.number)
                .is_some_and(|b| b.over_text(pt(l.x - o.r.x - t.x, l.y - o.r.y - t.y)))
    }
    fn open_at(&mut self, o: &Arc<Obj>, q: Point, cx: &mut Cx) {
        if o.lock {
            return;
        }
        match &o.kind {
            Kind::Table(_) => {
                let c = self.cell_at(o.id, q).unwrap_or_default();
                self.start_typing(o.id, Some(c), Some(q));
                self.click_text(q, 2, false)
            }
            Kind::Shape(_) if can_type(o) => {
                self.start_typing(o.id, None, Some(q));
                self.click_text(q, 2, false)
            }
            Kind::Group(v) => {
                let l = o.local(q);
                let hit = v
                    .iter()
                    .rev()
                    .find(|c| can_type(c) && touches(c, l, 2.) != Touch::Miss);
                if let Some(c) = hit {
                    self.start_typing(c.id, None, Some(q))
                }
            }
            _ => self.edit_or_open(o, cx),
        }
    }
    /// Enter, F2 or a double click on an object.
    pub fn edit_or_open(&mut self, o: &Arc<Obj>, cx: &mut Cx) {
        match &o.kind {
            _ if o.lock => {}
            Kind::Shape(_) if o.is_role(PhRole::Picture) => {
                self.command("picture", "", cx);
            }
            Kind::Shape(_) => self.start_typing(o.id, None, None),
            Kind::Table(t) => {
                let j = t.rows[0].cells.iter().position(|c| !c.merged).unwrap_or(0);
                self.start_typing(o.id, Some((0, j)), None)
            }
            Kind::Picture(p) if p.media.is_some() => {
                self.crop = Some(o.id);
            }
            Kind::Picture(_) => {
                self.command("replacepic", "", cx);
            }
            Kind::Chart(_) => self.open_chart(),
            _ => {}
        }
    }
    /// Snap candidates: slide and object edges and centres, per axis.
    fn targets(&self, skip: &[u32], s: &Slide) -> [Vec<(f32, f32, f32)>; 2] {
        let (w, h) = (self.deck.w, self.deck.h);
        let mut x = vec![(0., 0., h), (w / 2., 0., h), (w, 0., h)];
        let mut y = vec![(0., 0., w), (h / 2., 0., w), (h, 0., w)];
        for o in s
            .objs
            .iter()
            .filter(|o| !skip.contains(&o.id) && !o.is_wire() && !o.hidden)
            .take(300)
        {
            let b = o.bounds();
            for v in [b.x, b.center().x, b.right()] {
                x.push((v, b.y, b.bottom()))
            }
            for v in [b.y, b.center().y, b.bottom()] {
                y.push((v, b.x, b.right()))
            }
        }
        [x, y]
    }
    fn drag(&mut self, p: Point, v: &View, m: Mods) {
        let Some(mut g) = self.gesture.take() else {
            return;
        };
        let far = if g.touch { 6. } else { 3. };
        if !g.moved && (p.x - g.start.x).abs().max((p.y - g.start.y).abs()) < far {
            self.gesture = Some(g);
            return;
        }
        g.moved = true;
        g.guides.clear();
        let q = v.to_slide(p);
        let (dx, dy) = (q.x - g.from.x, q.y - g.from.y);
        let snap = !m.alt;
        let reach = 6. / v.k;
        // Every step starts from the untouched slide.
        if !matches!(g.kind, Drag::Pan(_) | Drag::Text) {
            self.deck = g.before.deck.clone()
        }
        let kind = g.kind.clone();
        match kind {
            Drag::Pan(from) => self.pan = pt(from.x + p.x - g.start.x, from.y + p.y - g.start.y),
            Drag::Text => self.drag_text(q),
            Drag::Marquee => {
                let r = span(g.from, q);
                self.sel = g.base.clone();
                for o in &g.before.deck.slides[self.cur].objs {
                    let b = o.bounds();
                    let inside = b.x >= r.x
                        && b.y >= r.y
                        && b.right() <= r.right()
                        && b.bottom() <= r.bottom();
                    if inside && !o.lock && !o.hidden && !self.sel.contains(&o.id) {
                        self.sel.push(o.id)
                    }
                }
            }
            Drag::Move(ids) => {
                let slide = self.slide().clone();
                let Some(b) = ids
                    .iter()
                    .filter_map(|i| slide.find(*i))
                    .map(|o| o.bounds())
                    .reduce(|a, b| a.union(&b))
                else {
                    self.gesture = Some(g);
                    return;
                };
                let (mut dx, mut dy) = (dx, dy);
                if m.shift {
                    if dx.abs() > dy.abs() {
                        dy = 0.
                    } else {
                        dx = 0.
                    }
                }
                if snap {
                    let skip = if m.ctrl { vec![] } else { ids.clone() };
                    let [tx, ty] = self.targets(&skip, &slide);
                    let n = b.offset(dx, dy);
                    if let Some((d, t)) = nearest(&tx, &[n.x, n.center().x, n.right()], reach)
                        .filter(|_| !m.shift || dx != 0.)
                    {
                        dx += d;
                        g.guides
                            .push((true, t.0, t.1.min(n.y + dy - dy), t.2.max(n.bottom())))
                    }
                    if let Some((d, t)) = nearest(&ty, &[n.y, n.center().y, n.bottom()], reach)
                        .filter(|_| !m.shift || dy != 0.)
                    {
                        dy += d;
                        g.guides
                            .push((false, t.0, t.1.min(n.x), t.2.max(n.right())))
                    }
                }
                if m.ctrl {
                    self.copy_objs(&ids, dx, dy)
                } else {
                    let s = self.slide_mut();
                    for id in &ids {
                        if let Some(o) = obj_mut(&mut s.objs, *id) {
                            if let Kind::Wire(w) = &mut o.kind {
                                for j in [&mut w.from, &mut w.to] {
                                    *j = j.filter(|j| ids.contains(&j.obj))
                                }
                            }
                            o.shift(dx, dy)
                        }
                    }
                    s.reconnect();
                    if self.sel.iter().any(|i| !ids.contains(i)) {
                        self.sel = ids
                    }
                }
            }
            Drag::Resize(hx, hy) => self.resize(&mut g, hx, hy, q, m, reach),
            Drag::Rotate => {
                if let Some(o) = self.only() {
                    let c = o.r.center();
                    let mut a = (q.y - c.y).atan2(q.x - c.x).to_degrees() + 90.;
                    if m.shift {
                        a = (a / 15.).round() * 15.
                    } else if snap {
                        let near = (a / 90.).round() * 90.;
                        if (a - near).abs() < 2. {
                            a = near
                        }
                    }
                    let s = self.slide_mut();
                    if let Some(o) = obj_mut(&mut s.objs, o.id) {
                        o.rot = (a.rem_euclid(360.) * 10.).round() / 10. % 360.
                    }
                    s.reconnect()
                }
            }
            Drag::End(start) => self.drag_end(&mut g, start, q, m, reach),
            Drag::Column(j) => self.table_drag(
                |t, o| {
                    let d = o.0 * if t.rtl { -1. } else { 1. };
                    let (a, b) = (t.cols[j], t.cols[j + 1]);
                    let d = d.clamp(12f32.min(a) - a, b - 12f32.min(b));
                    t.cols[j] += d;
                    t.cols[j + 1] -= d
                },
                (dx, dy),
            ),
            Drag::Row(i) => {
                self.table_drag(|t, o| t.rows[i].h = (t.rows[i].h + o.1).max(12.), (dx, dy))
            }
            Drag::CropMove => {
                if let Some(o) = self.only() {
                    let d = turn(pt(dx, dy), pt(0., 0.), -o.rot);
                    let d = pt(
                        if o.flip_h { -d.x } else { d.x },
                        if o.flip_v { -d.y } else { d.y },
                    );
                    if let Some(o) = obj_mut(&mut self.slide_mut().objs, o.id) {
                        let r = o.r;
                        if let Kind::Picture(p) = &mut o.kind {
                            let c = &mut p.crop;
                            let (sw, sh) = (1. - c[0] - c[2], 1. - c[1] - c[3]);
                            let x = (-d.x / r.w * sw).clamp((-c[0]).min(0.), c[2].max(0.));
                            let y = (-d.y / r.h * sh).clamp((-c[1]).min(0.), c[3].max(0.));
                            c[0] += x;
                            c[2] -= x;
                            c[1] += y;
                            c[3] -= y
                        }
                    }
                }
            }
            Drag::Crop(hx, hy) => {
                if let Some(o) = self.only() {
                    let old = o.r;
                    let n = stretch(&o, hx, hy, pt(dx, dy), false, false, 12.);
                    if let Some(o) = obj_mut(&mut self.slide_mut().objs, o.id) {
                        let (fx, fy) = (o.flip_h, o.flip_v);
                        if let Kind::Picture(p) = &mut o.kind {
                            let c = p.crop;
                            let (sw, sh) = (
                                (1. - c[0] - c[2]) / old.w.max(0.1),
                                (1. - c[1] - c[3]) / old.h.max(0.1),
                            );
                            let mut grow = [0.; 4];
                            // Positive values hide more of that side.
                            if hx != 0 {
                                let left = (hx < 0) != fx;
                                grow[if left { 0 } else { 2 }] = (old.w - n.w) * sw
                            }
                            if hy != 0 {
                                let top = (hy < 0) != fy;
                                grow[if top { 1 } else { 3 }] = (old.h - n.h) * sh
                            }
                            let mut r = n;
                            for i in 0..4 {
                                let want = c[i] + grow[i];
                                let v = want.max(0f32.min(c[i]));
                                p.crop[i] = v;
                                let back = v - want;
                                if back > 0. {
                                    // The frame stops at the edge of the picture.
                                    if i % 2 == 0 {
                                        let d = back / sw;
                                        r.w -= d;
                                        if hx < 0 {
                                            r.x += d
                                        }
                                    } else {
                                        let d = back / sh;
                                        r.h -= d;
                                        if hy < 0 {
                                            r.y += d
                                        }
                                    }
                                }
                            }
                            o.r = r
                        }
                    }
                }
            }
        }
        self.gesture = Some(g)
    }
    fn table_drag(&mut self, f: impl Fn(&mut Table, (f32, f32)), d: (f32, f32)) {
        let Some(id) = self.only().map(|o| o.id) else {
            return;
        };
        let (pal, rtl) = (self.deck.pal(self.slide()).clone(), self.deck.rtl);
        if let Some(o) = obj_mut(&mut self.slide_mut().objs, id) {
            if let Kind::Table(t) = &mut o.kind {
                f(t, d)
            }
            render::settle(o, &pal, rtl)
        }
    }
    fn resize(&mut self, g: &mut Gesture, hx: i8, hy: i8, q: Point, m: Mods, reach: f32) {
        let slide = self.slide().clone();
        let (mut dx, mut dy) = (q.x - g.from.x, q.y - g.from.y);
        let snap = !m.alt;
        let free: Vec<_> = self.selected().into_iter().filter(|o| !o.lock).collect();
        let box0 = match &free[..] {
            [] => return,
            [o] => o.r,
            _ => match free.iter().map(|o| o.bounds()).reduce(|a, b| a.union(&b)) {
                Some(b) => b,
                None => return,
            },
        };
        let rot = if free.len() == 1 { free[0].rot } else { 0. };
        // Pictures keep their proportions from a corner unless Shift asks otherwise.
        let photo = free.iter().all(|o| matches!(o.kind, Kind::Picture(_)));
        let keep = hx != 0 && hy != 0 && (m.shift != photo);
        if snap && rot == 0. && !keep {
            let [tx, ty] = self.targets(&self.sel.clone(), &slide);
            if hx != 0 {
                let e = if hx > 0 { box0.right() } else { box0.x } + dx;
                if let Some((d, t)) = nearest(&tx, &[e], reach) {
                    dx += d;
                    g.guides
                        .push((true, t.0, t.1.min(box0.y), t.2.max(box0.bottom())))
                }
            }
            if hy != 0 {
                let e = if hy > 0 { box0.bottom() } else { box0.y } + dy;
                if let Some((d, t)) = nearest(&ty, &[e], reach) {
                    dy += d;
                    g.guides
                        .push((false, t.0, t.1.min(box0.x), t.2.max(box0.right())))
                }
            }
        }
        let (pal, rtl) = (self.deck.pal(&slide).clone(), self.deck.rtl);
        let s = self.slide_mut();
        if let [o] = &free[..] {
            let n = stretch(o, hx, hy, pt(dx, dy), keep, m.ctrl, 8.);
            if let Some(o) = obj_mut(&mut s.objs, o.id) {
                o.set_frame(n);
                render::settle(o, &pal, rtl)
            }
        } else {
            let f = Obj::new("", box0, Kind::Group(vec![]));
            let n = stretch(&f, hx, hy, pt(dx, dy), keep, m.ctrl, 8.);
            let (kx, ky) = (n.w / box0.w.max(0.1), n.h / box0.h.max(0.1));
            for o in &free {
                if let Some(o) = obj_mut(&mut s.objs, o.id) {
                    unglue(o);
                    let c = o.r.center();
                    let c = pt(n.x + (c.x - box0.x) * kx, n.y + (c.y - box0.y) * ky);
                    // A quarter-turned object trades its axes.
                    let side = (o.rot / 90.).round() as i32 % 2 != 0;
                    let (sx, sy) = if side { (ky, kx) } else { (kx, ky) };
                    let (w, h) = (o.r.w * sx, o.r.h * sy);
                    o.set_frame(rect(c.x - w / 2., c.y - h / 2., w, h));
                    render::settle(o, &pal, rtl)
                }
            }
        }
        s.reconnect()
    }
    fn drag_end(&mut self, g: &mut Gesture, start: bool, q: Point, m: Mods, reach: f32) {
        let Some(o) = self.only() else { return };
        let slide = self.slide().clone();
        let (a, b) = o.ends();
        let fixed = if start { b } else { a };
        let mut q = q;
        let mut joint = None;
        if !m.alt {
            let mut best = reach * 2.;
            for t in slide.objs.iter().filter(|t| !t.is_wire()) {
                for i in 0..4u8 {
                    let s = t.site(i);
                    let d = ((s.x - q.x).powi(2) + (s.y - q.y).powi(2)).sqrt();
                    if d < best {
                        best = d;
                        joint = Some((Joint { obj: t.id, site: i }, s))
                    }
                }
            }
        }
        if let Some((_, s)) = joint {
            q = s
        } else if m.shift {
            let (dx, dy) = (q.x - fixed.x, q.y - fixed.y);
            let l = (dx * dx + dy * dy).sqrt();
            let a = (dy.atan2(dx).to_degrees() / 15.).round() * 15.;
            let (s, c) = a.to_radians().sin_cos();
            q = pt(fixed.x + c * l, fixed.y + s * l)
        } else if !m.alt {
            // Nearly level or upright lines become exactly so.
            if (q.y - fixed.y).abs() < reach {
                q.y = fixed.y
            }
            if (q.x - fixed.x).abs() < reach {
                q.x = fixed.x
            }
        }
        g.guides.clear();
        let s = self.slide_mut();
        if let Some(o) = obj_mut(&mut s.objs, o.id) {
            if start {
                o.set_ends(q, b)
            } else {
                o.set_ends(a, q)
            }
            if let Kind::Wire(w) = &mut o.kind {
                let j = joint.map(|j| j.0);
                if start {
                    w.from = j
                } else {
                    w.to = j
                }
            }
        }
        s.reconnect()
    }
    fn release(&mut self, cx: &mut Cx) {
        let Some(g) = self.gesture.take() else {
            return;
        };
        if g.moved {
            if !matches!(g.kind, Drag::Pan(_) | Drag::Text | Drag::Marquee) {
                self.commit(g.before, 0);
            }
            return;
        }
        match g.tap {
            Tap::None => {}
            Tap::Only(id) => self.sel = vec![id],
            Tap::Toggle(id) => {
                if self.sel.contains(&id) {
                    self.sel.retain(|i| *i != id)
                } else {
                    self.sel.push(id)
                }
            }
            Tap::Type(id, cell, q) => {
                self.sel = vec![id];
                self.start_typing(id, cell, Some(q))
            }
            Tap::Picture(id) => {
                self.sel = vec![id];
                self.command("picture", "", cx);
            }
        }
    }
    /// Returns to the state before the press.
    pub fn cancel_gesture(&mut self) {
        if let Some(g) = self.gesture.take() {
            if let Drag::Pan(p) = g.kind {
                self.pan = p
            }
            if g.kind != Drag::Text {
                let s = g.before;
                (self.deck, self.sel, self.rev) = (s.deck, s.sel, s.rev)
            }
        }
    }
    fn key_stage(&mut self, k: u16, m: Mods, cx: &mut Cx) -> bool {
        if self.crop.is_some() && matches!(k, key::ESC | key::ENTER) {
            self.crop = None;
            return true;
        }
        let step = if m.shift { 10. } else { 1. };
        let mut nudge = |dx: f32, dy: f32| {
            if self.sel.is_empty() {
                let ahead = dy > 0. || (dx > 0.) != self.deck.rtl && dx != 0.;
                if ahead {
                    self.go(self.cur + 1)
                } else {
                    self.go(self.cur.saturating_sub(1))
                }
                return true;
            }
            let ids = self.sel.clone();
            self.edit_sel(key_of("nudge"), |o| {
                if !o.lock {
                    if let Kind::Wire(w) = &mut o.kind {
                        for j in [&mut w.from, &mut w.to] {
                            *j = j.filter(|j| ids.contains(&j.obj))
                        }
                    }
                    o.shift(dx * step, dy * step)
                }
            });
            true
        };
        match k {
            _ if m.ctrl && !matches!(k, key::HOME | key::END) => false,
            key::LEFT => nudge(-1., 0.),
            key::RIGHT => nudge(1., 0.),
            key::UP => nudge(0., -1.),
            key::DOWN => nudge(0., 1.),
            key::DELETE | key::BACK => {
                if self.sel.is_empty() {
                    return true;
                }
                self.command("delete", "", cx)
            }
            key::ESC => {
                self.sel.clear();
                self.painter = None;
                true
            }
            key::ENTER | key::F2 => {
                if let Some(o) = self.only() {
                    self.edit_or_open(&o, cx)
                }
                true
            }
            key::TAB => {
                let v: Vec<u32> = self
                    .slide()
                    .objs
                    .iter()
                    .filter(|o| !o.lock && !o.hidden)
                    .map(|o| o.id)
                    .collect();
                let n = v.len();
                let at = self.sel.first().and_then(|s| v.iter().position(|i| i == s));
                let next = match (at, m.shift) {
                    (None, false) => 0,
                    (None, true) => n.wrapping_sub(1),
                    // Past the last object Tab leaves the slide.
                    (Some(i), false) => i + 1,
                    (Some(i), true) => i.wrapping_sub(1),
                };
                match v.get(next) {
                    Some(i) => {
                        self.sel = vec![*i];
                        true
                    }
                    None => {
                        self.sel.clear();
                        false
                    }
                }
            }
            key::PGUP => {
                self.go(self.cur.saturating_sub(1));
                true
            }
            key::PGDN => {
                self.go(self.cur + 1);
                true
            }
            key::HOME => {
                self.go(0);
                true
            }
            key::END => {
                self.go(self.deck.slides.len() - 1);
                true
            }
            _ => false,
        }
    }
    pub fn fit_picture(&mut self, how: &str) {
        let Some(o) = self.only() else { return };
        let Kind::Picture(p) = &o.kind else { return };
        let Some(m) = p.media.clone() else { return };
        self.cache.wait = true;
        let i = self.cache.image(&m).flatten();
        self.cache.wait = false;
        let Some(i) = i else { return };
        let (w, h) = i.size();
        let (sw, sh) = (self.deck.w, self.deck.h);
        self.edit(0, &[o.id], |o| {
            let (r, c) = (o.r, o.r.center());
            let k = match how {
                "fit" => (r.w / w).min(r.h / h),
                "original" => (0.75f32).min(sw * 0.9 / w).min(sh * 0.9 / h),
                _ => 0.,
            };
            if k > 0. {
                o.r = rect(c.x - w * k / 2., c.y - h * k / 2., w * k, h * k)
            }
            let r = o.r;
            if let Kind::Picture(p) = &mut o.kind {
                p.crop = cover_crop(w, h, r.w, r.h)
            }
        })
    }

    // ---- painting ----
    fn paint_stage(&mut self, ui: &mut Ui, v: &View) {
        let t = ui.t;
        let s = self.slide().clone();
        let page = v.rect(rect(0., 0., self.deck.w, self.deck.h));
        let painter = ui.p;
        painter.push_clip(v.r);
        painter.shadow(
            page,
            0.,
            14.,
            Color::BLACK.alpha(if t.dark { 0.5 } else { 0.16 }),
        );
        let mut cx = Ctx::new(&self.deck, &s, self.cur, true, ui.ar);
        cx.typing = self.typing.as_ref().map(|t| t.id);
        let cache = &mut self.cache;
        painter.with(v.matrix(), |p| {
            render::slide(p, &cx, &s, self.cur, cache);
        });
        if s.hide {
            painter.fill(page, t.desk.alpha(0.45))
        }
        self.paint_crop(painter, v, &s);
        self.paint_text_selection(ui, v, &s);
        self.paint_selection(ui, v);
        if let Some(g) = &self.gesture {
            if g.kind == Drag::Marquee && g.moved {
                let a = v.to_screen(g.from);
                let r = span(a, ui.pos());
                painter.fill(r, t.accent.alpha(0.1));
                painter.stroke(r, t.accent, 1.)
            }
            for (up, at, a, b) in &g.guides {
                let (a, b) = if *up {
                    (pt(*at, *a), pt(*at, *b))
                } else {
                    (pt(*a, *at), pt(*b, *at))
                };
                painter.line(v.to_screen(a), v.to_screen(b), GUIDE, 1.)
            }
        }
        painter.pop_clip()
    }
    fn paint_crop(&mut self, p: &Painter, v: &View, s: &Slide) {
        let Some(o) = self.crop.and_then(|c| s.find(c)) else {
            return;
        };
        let Kind::Picture(x) = &o.kind else { return };
        let Some(i) = x.media.as_ref().and_then(|m| self.cache.image(m)).flatten() else {
            return;
        };
        let c = x.crop;
        let (w, h) = (
            o.r.w / (1. - c[0] - c[2]).max(0.01),
            o.r.h / (1. - c[1] - c[3]).max(0.01),
        );
        let left = if o.flip_h { c[2] } else { c[0] };
        let top = if o.flip_v { c[3] } else { c[1] };
        let full = rect(o.r.x - left * w, o.r.y - top * h, w, h);
        let flip = |f: bool| if f { -1. } else { 1. };
        p.with(v.matrix(), |p| {
            p.with(rotate(o.rot, o.r.center()), |p| {
                let m = full.center();
                let f = then(
                    then(translate(-m.x, -m.y), scale(flip(o.flip_h), flip(o.flip_v))),
                    translate(m.x, m.y),
                );
                p.with(f, |p| p.image_part(&i, full, None, 0.35));
                p.stroke(full, GUIDE.alpha(0.6), 1. / v.k)
            })
        })
    }
    /// Transform from the frame of a possibly nested object to the slide.
    fn chain(objs: &[Arc<Obj>], id: u32) -> Option<Matrix3x2> {
        objs.iter().find_map(|o| {
            let own = rotate(o.rot, o.r.center());
            if o.id == id {
                return Some(own);
            }
            match &o.kind {
                Kind::Group(v) => Self::chain(v, id).map(|m| then(m, own)),
                _ => None,
            }
        })
    }
    /// A slide point in the unrotated space of a possibly nested object.
    fn into_obj(objs: &[Arc<Obj>], id: u32, q: Point) -> Option<Point> {
        objs.iter().find_map(|o| {
            let l = o.local(q);
            if o.id == id {
                return Some(l);
            }
            match &o.kind {
                Kind::Group(v) => Self::into_obj(v, id, l),
                _ => None,
            }
        })
    }
    /// Corner of the text frame being edited, in slide space.
    fn text_corner(&self, t: &Typing) -> Option<Point> {
        let o = obj_ref(&self.slide().objs, t.id)?;
        let r = match (&o.kind, t.cell) {
            (Kind::Table(tb), Some((i, j))) => tb.cell_rect(i, j),
            _ => render::text_rect(o),
        };
        Some(pt(o.r.x + r.x, o.r.y + r.y))
    }
    fn paint_text_selection(&mut self, ui: &mut Ui, v: &View, s: &Slide) {
        let Some(t) = self.typing.clone() else { return };
        let (Some(l), Some(at), Some(m)) = (
            self.typing_layout(),
            self.text_corner(&t),
            Self::chain(&s.objs, t.id),
        ) else {
            return;
        };
        let m = then(m, v.matrix());
        let c = l.caret(t.b).offset(at.x, at.y);
        let dark = self.deck.pal(s).dark();
        let ink = if dark { Color::WHITE } else { Color::BLACK };
        let accent = ui.t.accent;
        let stage = ui.id("stage");
        let focused = ui.focused(stage);
        ui.p.with(m, |p| {
            if let (Some(cell), Some(o)) = (t.cell, obj_ref(&s.objs, t.id)) {
                if let Kind::Table(tb) = &o.kind {
                    let q = tb.cell_rect(cell.0, cell.1).offset(o.r.x, o.r.y);
                    p.stroke(q, accent, 2. / v.k)
                }
            }
            if t.a != t.b {
                for r in l.selection(t.a, t.b) {
                    p.fill(r.offset(at.x, at.y), accent.alpha(0.3))
                }
            } else if focused {
                let w = 1.6 / v.k;
                if c.h > c.w {
                    p.fill(rect(c.x - w / 2., c.y, w, c.h), ink)
                } else {
                    p.fill(rect(c.x, c.y - w / 2., c.w, w), ink)
                }
            }
        });
        // The input method places its window at the caret.
        let x = pt(
            c.x * m.M11 + c.y * m.M21 + m.M31,
            c.x * m.M12 + c.y * m.M22 + m.M32,
        );
        if focused {
            ui.mem.ime = Some(rect(x.x, x.y, 1., c.h.max(c.w) * v.k))
        }
    }
    fn paint_selection(&mut self, ui: &mut Ui, v: &View) {
        let t = ui.t;
        let p = ui.p;
        let sel = self.selected();
        let many = sel.len() > 1;
        let busy = self
            .gesture
            .as_ref()
            .is_some_and(|g| g.moved && matches!(g.kind, Drag::Move(_)));
        let knob = |c: Point, round: bool| {
            let r = rect(c.x - 4.5, c.y - 4.5, 9., 9.);
            if round {
                p.ellipse(r.inset(-0.5, -0.5), t.accent);
                p.ellipse(r.inset(1., 1.), Color::WHITE)
            } else {
                p.round(r, 2., t.accent);
                p.round(r.inset(1.5, 1.5), 1., Color::WHITE)
            }
        };
        for o in &sel {
            if o.is_wire() {
                let (a, b) = o.ends();
                if !o.lock {
                    knob(v.to_screen(a), true);
                    knob(v.to_screen(b), true)
                }
                continue;
            }
            let r = v.rect(o.r);
            let c = if o.lock { t.ink3 } else { t.accent };
            p.with(rotate(o.rot, r.center()), |p| {
                let dash = if self.typing.is_some() || o.lock {
                    Dash::Dash
                } else {
                    Dash::Solid
                };
                p.round_dash(r, 0., c, if many { 1. } else { 1.5 }, dash);
                if o.lock {
                    p.icon("lock", rect(r.x + 2., r.y + 2., 18., 18.), 14., c)
                }
            });
            if many || o.lock || busy {
                continue;
            }
            let crop = self.crop == Some(o.id);
            if !crop {
                let (top, c) = (handle_point(o, v, (0, -1)), self.rotor(o, v));
                p.line(top, c, t.accent, 1.);
                knob(c, true)
            }
            for h in HANDLES {
                if side_fits(o.r, v.k, h) {
                    knob(handle_point(o, v, h), false)
                }
            }
        }
        if let Some(b) = self.group_box().filter(|_| !busy) {
            let g = Obj::new("", b, Kind::Group(vec![]));
            p.stroke(v.rect(b), t.accent, 1.5);
            for h in HANDLES {
                knob(handle_point(&g, v, h), false)
            }
        }
        // Connection points show while a line end is dragged.
        if let Some(Gesture {
            kind: Drag::End(_),
            moved: true,
            ..
        }) = &self.gesture
        {
            for o in self.slide().objs.iter().filter(|o| !o.is_wire()) {
                for i in 0..4 {
                    let c = v.to_screen(o.site(i));
                    p.ellipse(rect(c.x - 3.5, c.y - 3.5, 7., 7.), GUIDE.alpha(0.75))
                }
            }
        }
    }

    // ---- typing ----
    pub fn start_typing(&mut self, id: u32, cell: Option<(usize, usize)>, at: Option<Point>) {
        self.leave_text();
        self.crop = None;
        let Some(end) = self.body_of(id, cell).map(|b| b.flow.end()) else {
            return;
        };
        let top = self
            .slide()
            .objs
            .iter()
            .find(|o| o.id == id || matches!(&o.kind, Kind::Group(v) if obj_ref(v, id).is_some()))
            .map(|o| (o.id, o.lock));
        let Some((top, false)) = top else { return };
        self.sel = vec![top];
        self.typing = Some(Typing {
            id,
            cell,
            a: end,
            b: end,
            style: None,
            goal: None,
        });
        self.hist.seal();
        self.focus_stage = true;
        if let Some(q) = at {
            self.click_text(q, 1, false)
        }
    }
    /// Ends typing. A text box left empty disappears.
    pub fn leave_text(&mut self) {
        self.compose("");
        let Some(t) = self.typing.take() else { return };
        self.hist.seal();
        let gone = self.slide().find(t.id).is_some_and(|o| {
            o.ph.is_none()
                && matches!(&o.kind, Kind::Shape(s) if s.text_box
                    && s.fill == Fill::None
                    && s.line.is_none()
                    && s.body.flow.is_empty())
        });
        if gone {
            self.change(0, |m| m.slide_mut().objs.retain(|o| o.id != t.id));
            self.sel.retain(|i| *i != t.id)
        }
    }
    fn text_pos(&mut self, q: Point) -> Option<Pos> {
        let t = self.typing.clone()?;
        let l = Self::into_obj(&self.slide().objs, t.id, q)?;
        let at = self.text_corner(&t)?;
        Some(self.typing_layout()?.hit(pt(l.x - at.x, l.y - at.y)))
    }
    fn click_text(&mut self, q: Point, clicks: u8, extend: bool) {
        let Some(c) = self.text_pos(q) else { return };
        self.hist.seal();
        let Some(mut t) = self.typing.clone() else {
            return;
        };
        let Some(text) = self
            .body_of(t.id, t.cell)
            .map(|b| b.flow.paras[c.para].text.clone())
        else {
            return;
        };
        (t.style, t.goal) = (None, None);
        match clicks {
            1 => {
                t.b = c;
                if !extend {
                    t.a = c
                }
            }
            2 => {
                let w = word_at(&text, c.byte);
                (t.a, t.b) = (pos(c.para, w.start), pos(c.para, w.end))
            }
            _ => (t.a, t.b) = (pos(c.para, 0), pos(c.para, text.len())),
        }
        self.typing = Some(t)
    }
    fn drag_text(&mut self, q: Point) {
        if let (Some(c), Some(t)) = (self.text_pos(q), &mut self.typing) {
            t.b = c;
            t.style = None
        }
    }
    /// Changes the text being edited. The closure keeps the caret valid.
    pub fn edit_text(&mut self, key: u64, f: impl FnOnce(&mut Body, &mut Typing)) {
        let Some(mut t) = self.typing.clone() else {
            return;
        };
        let (pal, rtl) = (self.deck.pal(self.slide()).clone(), self.deck.rtl);
        self.change(key, |m| {
            let s = m.slide_mut();
            let Some(o) = obj_mut(&mut s.objs, t.id) else {
                return;
            };
            let b = match (&mut o.kind, t.cell) {
                (Kind::Shape(s), None) => &mut s.body,
                (Kind::Table(tb), Some((i, j))) => &mut tb.rows[i].cells[j].body,
                _ => return,
            };
            f(b, &mut t);
            t.a = b.flow.clamp(t.a);
            t.b = b.flow.clamp(t.b);
            render::settle(o, &pal, rtl);
            s.reconnect()
        });
        t.goal = None;
        self.typing = Some(t)
    }
    /// Types text at the caret. `join` groups keystrokes into one undo step per word.
    pub fn type_text(&mut self, s: &str, join: u64) {
        self.compose("");
        let Some(t) = &self.typing else { return };
        let Some(b) = self.body_of(t.id, t.cell) else {
            return;
        };
        let at = t.a.min(t.b);
        let p = &b.flow.paras[at.para];
        let mut st = t.style.clone().unwrap_or_else(|| {
            let byte = if t.a == t.b { at.byte } else { at.byte + 1 };
            p.style_at(byte.min(p.len())).clone()
        });
        st.object = 0;
        let after_space = p.text[..at.byte].ends_with(char::is_whitespace);
        if join != 0 && after_space && !s.starts_with(char::is_whitespace) {
            self.hist.seal()
        }
        let key = if join == 0 { 0 } else { key_of("typing") };
        self.edit_text(key, |b, t| {
            let at = b.flow.delete(t.a, t.b);
            t.b = b.flow.insert(at, s, &st);
            t.a = t.b;
            t.style = None
        })
    }
    pub fn paste_flow(&mut self, f: Text) {
        self.edit_text(0, |b, t| {
            let at = b.flow.delete(t.a, t.b);
            t.b = b.flow.paste(at, f);
            t.a = t.b
        })
    }
    /// Shows unfinished input-method text in place without recording it.
    fn compose(&mut self, s: &str) {
        if let Some((snap, a, b)) = self.composing.take() {
            self.deck = snap.deck;
            self.rev = snap.rev;
            if let Some(t) = &mut self.typing {
                (t.a, t.b) = (a, b)
            }
        }
        if s.is_empty() {
            return;
        }
        let Some(t) = self.typing.clone() else { return };
        let snap = self.snap();
        let (pal, rtl) = (self.deck.pal(self.slide()).clone(), self.deck.rtl);
        if let Some(o) = obj_mut(&mut self.slide_mut().objs, t.id) {
            let b = match (&mut o.kind, t.cell) {
                (Kind::Shape(s), None) => &mut s.body,
                (Kind::Table(tb), Some((i, j))) => &mut tb.rows[i].cells[j].body,
                _ => return,
            };
            let at = b.flow.delete(t.a, t.b);
            let mut st = b.flow.paras[at.para].style_at(at.byte).clone();
            st.underline = true;
            let e = b.flow.insert(at, s, &st);
            render::settle(o, &pal, rtl);
            if let Some(t) = &mut self.typing {
                (t.a, t.b) = (e, e)
            }
        }
        self.composing = Some((snap, t.a, t.b))
    }
    fn move_caret(&mut self, to: Pos, extend: bool) {
        self.hist.seal();
        if let Some(t) = &mut self.typing {
            t.b = to;
            if !extend {
                t.a = to
            }
            (t.style, t.goal) = (None, None)
        }
    }
    fn key_text(&mut self, k: u16, m: Mods) -> bool {
        self.compose("");
        let Some(t) = self.typing.clone() else {
            return false;
        };
        let Some(b) = self.body_of(t.id, t.cell).cloned() else {
            return false;
        };
        let Some(l) = self.typing_layout() else {
            return false;
        };
        let f = &b.flow;
        let (lo, hi) = (t.a.min(t.b), t.a.max(t.b));
        match k {
            key::ESC => self.leave_text(),
            key::LEFT | key::RIGHT => {
                let ahead = (k == key::RIGHT) != l.rtl_at(t.b);
                let to = if t.a != t.b && !m.shift {
                    if ahead {
                        hi
                    } else {
                        lo
                    }
                } else {
                    match (ahead, m.ctrl) {
                        (true, false) => f.right(t.b),
                        (true, true) => f.word_right(t.b),
                        (false, false) => f.left(t.b),
                        (false, true) => f.word_left(t.b),
                    }
                };
                self.move_caret(to, m.shift)
            }
            key::UP | key::DOWN if !m.ctrl && !m.alt => {
                let down = k == key::DOWN;
                let goal = t.goal.unwrap_or_else(|| l.goal(t.b));
                match l.vertical(t.b, goal, down) {
                    Some(to) => {
                        self.move_caret(to, m.shift);
                        if let Some(t) = &mut self.typing {
                            t.goal = Some(goal)
                        }
                    }
                    None if t.cell.is_some() && !m.shift => {
                        let (i, j) = t.cell.unwrap_or_default();
                        let i = if down { i + 1 } else { i.wrapping_sub(1) };
                        if self.body_of(t.id, Some((i, j))).is_some() {
                            self.start_typing(t.id, Some((i, j)), None)
                        }
                    }
                    None => {
                        let to = if down { f.end() } else { pos(0, 0) };
                        self.move_caret(to, m.shift)
                    }
                }
            }
            key::HOME | key::END => {
                let line = l.line(t.b);
                let to = match (k == key::HOME, m.ctrl) {
                    (true, true) => pos(0, 0),
                    (false, true) => f.end(),
                    (true, false) => pos(t.b.para, line.start),
                    (false, false) => {
                        // A wrapped line ends before the space that wrapped it.
                        let p = &f.paras[t.b.para].text;
                        let e = line.end.min(p.len());
                        let wrapped = e < p.len() && p[..e].ends_with(' ');
                        pos(t.b.para, if wrapped { e - 1 } else { e })
                    }
                };
                self.move_caret(to, m.shift)
            }
            key::BACK => {
                let p = &f.paras[t.b.para];
                if t.a == t.b && t.b.byte == 0 && (p.fmt.bullet != Bullet::None || p.fmt.level > 0)
                {
                    self.edit_text(0, |b, t| {
                        let f = &mut b.flow.paras[t.b.para].fmt;
                        if f.bullet != Bullet::None {
                            f.bullet = Bullet::None
                        } else {
                            f.level -= 1
                        }
                        f.margin = None
                    })
                } else {
                    self.edit_text(key_of("erase"), |b, t| {
                        if t.a == t.b {
                            t.a = if m.ctrl {
                                b.flow.word_left(t.b)
                            } else if t.b.byte > 0 {
                                // Backspace removes a vowel mark before its letter.
                                let s = &b.flow.paras[t.b.para].text[..t.b.byte];
                                let c = s.chars().next_back().map_or(0, char::len_utf8);
                                let mark = s
                                    .chars()
                                    .next_back()
                                    .is_some_and(|c| ('\u{64b}'..='\u{65f}').contains(&c));
                                if mark {
                                    pos(t.b.para, t.b.byte - c)
                                } else {
                                    b.flow.left(t.b)
                                }
                            } else {
                                b.flow.left(t.b)
                            }
                        }
                        t.b = b.flow.delete(t.a, t.b);
                        t.a = t.b
                    })
                }
            }
            key::DELETE => self.edit_text(key_of("delete"), |b, t| {
                if t.a == t.b {
                    t.b = if m.ctrl {
                        b.flow.word_right(t.b)
                    } else {
                        b.flow.right(t.b)
                    }
                }
                t.b = b.flow.delete(t.a, t.b);
                t.a = t.b
            }),
            key::ENTER if m.ctrl || m.alt => return false,
            key::ENTER if m.shift => {
                let s = BREAK.to_string();
                self.type_text(&s, 0)
            }
            key::ENTER => {
                let p = &f.paras[t.b.para];
                let listed = p.fmt.bullet != Bullet::None;
                let style = t.style.clone();
                self.edit_text(0, |b, t| {
                    if t.a == t.b && listed && b.flow.paras[t.b.para].is_empty() {
                        // Enter on an empty item leaves the list.
                        let f = &mut b.flow.paras[t.b.para].fmt;
                        f.bullet = Bullet::None;
                        f.level = 0;
                        f.margin = None;
                        return;
                    }
                    let at = b.flow.delete(t.a, t.b);
                    t.b = b.flow.split(at);
                    t.a = t.b;
                    t.style = style
                })
            }
            key::TAB if m.ctrl || m.alt => return false,
            key::TAB => {
                if let Some(c) = t.cell {
                    self.next_cell(t.id, c, !m.shift)
                } else {
                    let p = &f.paras[t.b.para];
                    if p.fmt.bullet != Bullet::None
                        || t.b.byte == 0
                        || lo.para != hi.para
                        || m.shift
                    {
                        let up = !m.shift;
                        self.para_edit(0, |f| {
                            f.level = if up {
                                (f.level + 1).min(8)
                            } else {
                                f.level.saturating_sub(1)
                            };
                            f.margin = None
                        })
                    } else {
                        self.type_text("\t", 0)
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn next_cell(&mut self, id: u32, from: (usize, usize), ahead: bool) {
        let Some(o) = self.slide().find(id).cloned() else {
            return;
        };
        let Kind::Table(t) = &o.kind else { return };
        let n = t.cols.len();
        let mut at = from.0 * n + from.1;
        loop {
            if ahead {
                at += 1
            } else if at == 0 {
                return;
            } else {
                at -= 1
            }
            if at >= n * t.rows.len() {
                if t.rows.len() < MAX_ROWS {
                    self.leave_text();
                    self.edit(0, &[id], |o| {
                        if let Kind::Table(t) = &mut o.kind {
                            let last = &t.rows[t.rows.len() - 1];
                            let row = Row {
                                h: last.h,
                                cells: last.cells.iter().map(Cell::like).collect(),
                            };
                            t.rows.push(row);
                            t.repair()
                        }
                    });
                    self.start_typing(id, Some((at / n, 0)), None)
                }
                return;
            }
            if !t.rows[at / n].cells[at % n].merged {
                return self.start_typing(id, Some((at / n, at % n)), None);
            }
        }
    }
    pub fn table_command(&mut self, arg: &str) -> bool {
        // "3,4" inserts a new table.
        if let Some((r, c)) = arg.split_once(',') {
            let (Ok(r), Ok(c)) = (r.parse::<usize>(), c.parse::<usize>()) else {
                return false;
            };
            let w = (self.deck.w - 120.).min(c as f32 * 150.);
            let h = r as f32 * 40.;
            let t = Table::new(r, c, w, h, self.deck.rtl);
            let f = rect(
                ((self.deck.w - w) / 2.).round(),
                ((self.deck.h - h) / 2.).round().max(20.),
                w,
                h,
            );
            let id = self.add(Obj::new("Table", f, Kind::Table(t)));
            self.start_typing(id, Some((0, 0)), None);
            return true;
        }
        let Some(o) = self.only() else { return true };
        let Kind::Table(tb) = &o.kind else {
            return true;
        };
        let cell = self
            .typing
            .as_ref()
            .and_then(|t| t.cell)
            .unwrap_or((tb.rows.len() - 1, tb.cols.len() - 1));
        let (i, j) = cell;
        self.leave_text();
        let mut to = cell;
        self.edit(0, &[o.id], |o| {
            let Kind::Table(t) = &mut o.kind else { return };
            let c = t.rows[i].cells[j].clone();
            match arg {
                "above" | "below" if t.rows.len() < MAX_ROWS => {
                    let at = if arg == "above" {
                        i
                    } else {
                        i + c.rows as usize
                    };
                    let at = at.min(t.rows.len());
                    let row = Row {
                        h: t.rows[i].h,
                        cells: t.rows[i].cells.iter().map(Cell::like).collect(),
                    };
                    // A merged cell crossing the new row grows over it.
                    for (k, r) in t.rows[..at].iter_mut().enumerate() {
                        for c in &mut r.cells {
                            if !c.merged && k + c.rows as usize > at {
                                c.rows += 1
                            }
                        }
                    }
                    t.rows.insert(at, row);
                    to.0 = at
                }
                "before" | "after" if t.cols.len() < MAX_COLS => {
                    let at = if arg == "before" {
                        j
                    } else {
                        j + c.cols as usize
                    };
                    let at = at.min(t.cols.len());
                    for r in &mut t.rows {
                        for (k, c) in r.cells[..at].iter_mut().enumerate() {
                            if !c.merged && k + c.cols as usize > at {
                                c.cols += 1
                            }
                        }
                        let like = r.cells[j].like();
                        r.cells.insert(at, like)
                    }
                    // The table keeps its width.
                    let w: f32 = t.cols.iter().sum();
                    let n = t.cols[j];
                    t.cols.insert(at, n);
                    let k = w / (w + n);
                    t.cols.iter_mut().for_each(|c| *c *= k);
                    to.1 = at
                }
                "delrow" if t.rows.len() > 1 => {
                    for (k, r) in t.rows[..i].iter_mut().enumerate() {
                        for c in &mut r.cells {
                            if !c.merged && k + c.rows as usize > i {
                                c.rows -= 1
                            }
                        }
                    }
                    let gone = t.rows.remove(i);
                    // A cell that spanned down continues in the next row.
                    if let Some(next) = t.rows.get_mut(i) {
                        for (k, c) in gone.cells.into_iter().enumerate() {
                            if !c.merged && c.rows > 1 {
                                next.cells[k] = Cell {
                                    rows: c.rows - 1,
                                    ..c
                                }
                            }
                        }
                    }
                    to.0 = i.min(t.rows.len() - 1)
                }
                "delcol" if t.cols.len() > 1 => {
                    for r in &mut t.rows {
                        for (k, c) in r.cells[..j].iter_mut().enumerate() {
                            if !c.merged && k + c.cols as usize > j {
                                c.cols -= 1
                            }
                        }
                        let gone = r.cells.remove(j);
                        if !gone.merged && gone.cols > 1 {
                            r.cells[j] = Cell {
                                cols: gone.cols - 1,
                                ..gone
                            }
                        }
                    }
                    let w: f32 = t.cols.iter().sum();
                    let n = t.cols.remove(j);
                    let k = w / (w - n).max(1.);
                    t.cols.iter_mut().for_each(|c| *c *= k);
                    to.1 = j.min(t.cols.len() - 1)
                }
                "right" | "down" => {
                    let (a, b) = if arg == "right" {
                        (i, j + c.cols as usize)
                    } else {
                        (i + c.rows as usize, j)
                    };
                    if a >= t.rows.len() || b >= t.cols.len() {
                        return;
                    }
                    let n = t.rows[a].cells[b].clone();
                    let level = if arg == "right" {
                        n.rows == c.rows
                    } else {
                        n.cols == c.cols
                    };
                    if n.merged || !level {
                        return;
                    }
                    let d = &mut t.rows[i].cells[j];
                    if arg == "right" {
                        d.cols += n.cols
                    } else {
                        d.rows += n.rows
                    }
                    if !n.body.flow.is_empty() {
                        if d.body.flow.is_empty() {
                            d.body.flow = n.body.flow
                        } else {
                            d.body.flow.paras.extend(n.body.flow.paras)
                        }
                    }
                    t.rows[a].cells[b].body.set_text("")
                }
                "split" => {
                    let d = &mut t.rows[i].cells[j];
                    (d.cols, d.rows) = (1, 1);
                    for r in &mut t.rows {
                        r.cells.iter_mut().for_each(|c| {
                            if c.merged {
                                (c.cols, c.rows) = (1, 1)
                            }
                        })
                    }
                }
                _ => {}
            }
            t.repair();
            o.r.w = t.cols.iter().sum();
            o.r.h = t.height()
        });
        if self.body_of(o.id, Some(to)).is_some() {
            self.start_typing(o.id, Some(to), None)
        }
        true
    }
}
pub fn can_type(o: &Obj) -> bool {
    matches!(o.kind, Kind::Shape(_)) && !o.lock && !o.is_role(PhRole::Picture)
}
fn span(a: Point, b: Point) -> Rect {
    rect(
        a.x.min(b.x),
        a.y.min(b.y),
        (a.x - b.x).abs(),
        (a.y - b.y).abs(),
    )
}
type Target = (f32, f32, f32);
/// Smallest correction that puts one of `v` on a target.
fn nearest(t: &[Target], v: &[f32], reach: f32) -> Option<(f32, Target)> {
    let mut best: Option<(f32, Target)> = None;
    for a in t {
        for x in v {
            let d = a.0 - x;
            if d.abs() <= reach && best.is_none_or(|b| d.abs() < b.0.abs()) {
                best = Some((d, *a))
            }
        }
    }
    best
}
/// Side handles hide when the object is too small on screen to hold them.
fn side_fits(r: Rect, k: f32, h: (i8, i8)) -> bool {
    (h.0 != 0 || r.w * k > 28.) && (h.1 != 0 || r.h * k > 28.)
}
fn handle_point(o: &Obj, v: &View, h: (i8, i8)) -> Point {
    let r = v.rect(o.r);
    let c = r.center();
    let p = pt(c.x + h.0 as f32 * r.w / 2., c.y + h.1 as f32 * r.h / 2.);
    turn(p, c, o.rot)
}
/// New frame after dragging a handle by `d` in slide space. The opposite side, or the centre,
/// stays where it is even when the object is rotated.
fn stretch(o: &Obj, hx: i8, hy: i8, d: Point, keep: bool, centre: bool, min: f32) -> Rect {
    let r = o.r;
    let l = turn(d, pt(0., 0.), -o.rot);
    let two = if centre { 2. } else { 1. };
    let mut w = r.w + hx as f32 * l.x * two;
    let mut h = r.h + hy as f32 * l.y * two;
    let (mw, mh) = (min.min(r.w), min.min(r.h));
    if keep && r.w > 0. && r.h > 0. {
        let k = (w / r.w).max(h / r.h).max(mw / r.w).max(mh / r.h);
        (w, h) = (r.w * k, r.h * k)
    }
    (w, h) = (w.max(mw), h.max(mh));
    if o.rot == 0. && !centre {
        // The far edge keeps its exact value.
        let x = if hx < 0 { r.right() - w } else { r.x };
        let y = if hy < 0 { r.bottom() - h } else { r.y };
        return rect(x, y, w, h);
    }
    let c = r.center();
    let c = if centre {
        c
    } else {
        let s = turn(
            pt(hx as f32 * (w - r.w) / 2., hy as f32 * (h - r.h) / 2.),
            pt(0., 0.),
            o.rot,
        );
        pt(c.x + s.x, c.y + s.y)
    };
    rect(c.x - w / 2., c.y - h / 2., w, h)
}
