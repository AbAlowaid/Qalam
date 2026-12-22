//! The document canvas: scrolling, painting, pointer and keyboard input.
use crate::{editor::*, find, layout::*, model::*, ops, paint};
use std::{
    collections::HashSet,
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use warraq_ui::{
    edit::*,
    editor::{Cx, Request},
    gfx::{scale, then, translate, Dash, Painter},
    text::Align,
    theme::*,
    ui::*,
};
pub const PAD: f32 = 24.;
pub const RULER_H: f32 = 22.;
pub const ZOOM: (f32, f32) = (0.25, 4.);
/// Colours on paper stay the same in both themes.
pub const SELECT: Color = rgb(0xbcd3f5);
const COMMENT: Color = rgb(0xfdf0c3);
pub const ACCENT: Color = rgb(0x2D5FA8);
type LineAt = (usize, Path, Rc<ParaM>, usize, f32, f32);
impl Midad {
    // ---- geometry ----
    pub fn origin(&self, i: usize) -> Point {
        let (w, y) = self.pages.list.get(i).map_or((0., 0.), |p| (p.w, p.y));
        let z = self.zoom;
        let free = self.view.w - w * z;
        let wide = self.pages.width() * z + 2. * PAD > self.view.w;
        let x = if wide {
            self.view.x + PAD + (self.pages.width() - w) * z / 2. - self.scroll.x
        } else {
            self.view.x + free / 2.
        };
        // Whole pixels keep page edges and text sharp while scrolling.
        pt(
            x.round(),
            (self.view.y + PAD + y * z - self.scroll.y).round(),
        )
    }
    fn page_point(&self, p: Point) -> (usize, Point) {
        let y = (p.y - self.view.y - PAD + self.scroll.y) / self.zoom;
        let i = self.pages.page_at(y);
        (i, self.on_page(i, p))
    }
    fn on_page(&self, i: usize, p: Point) -> Point {
        let o = self.origin(i);
        pt((p.x - o.x) / self.zoom, (p.y - o.y) / self.zoom)
    }
    pub fn screen(&self, i: usize, r: Rect) -> Rect {
        let o = self.origin(i);
        let z = self.zoom;
        rect(o.x + r.x * z, o.y + r.y * z, r.w * z, r.h * z)
    }
    fn story_frags(&mut self, i: usize) -> Rc<Vec<Frag>> {
        match self.story {
            Story::Hf(_) => self.eng.hf(&self.shown, &self.pages, i),
            _ => Rc::new(self.pages.list.get(i).map_or(vec![], |p| p.frags.clone())),
        }
    }
    pub fn caret_box(&mut self) -> Option<(usize, Rect)> {
        let at = self.head.with(self.head.byte + self.compose.len());
        self.pages
            .caret(&mut self.eng, &self.shown, self.story, &at, self.near)
    }
    fn visible(&self) -> Range<usize> {
        if self.pages.list.is_empty() {
            return 0..0;
        }
        let top = (self.scroll.y - PAD) / self.zoom;
        let a = self.pages.page_at(top.max(0.));
        let b = self.pages.page_at(top + self.view.h / self.zoom);
        a..b + 1
    }
    // ---- layout ----
    pub fn relayout(&mut self, ui: Option<&mut Ui>) {
        let web = self.web.then(|| {
            ((self.view.w / self.zoom) - 2. * PAD / self.zoom)
                .clamp(280., 860.)
                .round()
        });
        if web != self.eng.web {
            self.eng.web = web;
            self.eng.clear();
            self.dirty = true
        }
        if !self.dirty {
            return;
        }
        self.shown = self.doc.clone();
        if !self.compose.is_empty() {
            let mut s = self.caret_style();
            s.underline = true;
            s.object = 0;
            ops::insert_text(
                self.shown.story_mut(self.story),
                &self.head,
                &self.compose,
                &s,
            );
        }
        let (deadline, low) = match &ui {
            Some(_) => (
                Some(Instant::now() + Duration::from_millis(self.budget as u64)),
                (self.scroll.y + self.view.h) / self.zoom + 400.,
            ),
            None => (None, 0.),
        };
        self.pages = self.eng.run(&self.shown, deadline, low);
        self.dirty = !self.pages.complete;
        if self.dirty {
            // Measured paragraphs are cached, so every pass gets further.
            self.budget = (self.budget * 2).min(60);
            if let Some(ui) = ui {
                ui.wake(1)
            }
        } else {
            self.budget = 12
        }
    }
    fn limits(&self) -> (f32, f32) {
        let z = self.zoom;
        (
            (self.pages.width() * z + 2. * PAD - self.view.w).max(0.),
            (self.pages.height() * z + 2. * PAD - self.view.h).max(0.),
        )
    }
    fn clamp_scroll(&mut self) {
        let (x, y) = self.limits();
        self.scroll.x = self.scroll.x.clamp(0., x);
        if !self.dirty {
            self.scroll.y = self.scroll.y.clamp(0., y)
        } else {
            self.scroll.y = self.scroll.y.max(0.)
        }
    }
    pub fn show_caret(&mut self) {
        if !self.reveal {
            return;
        }
        let Some((i, r)) = self.caret_box() else {
            // The caret's page may not be laid out yet.
            self.reveal = self.dirty;
            return;
        };
        self.reveal = false;
        self.near = i;
        let s = self.screen(i, r);
        let v = self.view;
        let m = (v.h * 0.12).min(48.);
        if s.y < v.y + m {
            self.scroll.y -= v.y + m - s.y
        } else if s.bottom() > v.bottom() - m {
            self.scroll.y += s.bottom() - (v.bottom() - m)
        }
        if s.x < v.x + 16. {
            self.scroll.x -= v.x + 16. - s.x
        } else if s.x > v.right() - 28. {
            self.scroll.x += s.x - (v.right() - 28.)
        }
        self.clamp_scroll()
    }
    /// Zooms about a point on screen.
    pub fn zoom_to(&mut self, z: f32, at: Point) {
        let z = z.clamp(ZOOM.0, ZOOM.1);
        let (i, p) = self.page_point(at);
        self.zoom = z;
        self.fit = false;
        let o = self.origin(i);
        self.scroll.y += o.y + p.y * z - at.y;
        self.scroll.x += o.x + p.x * z - at.x;
        if self.web {
            self.relayout(None)
        }
        self.clamp_scroll()
    }
    pub fn fit_width(&mut self) {
        let w = self.pages.width().max(100.);
        let z = ((self.view.w - 2. * PAD - 12.) / w).clamp(ZOOM.0, 2.);
        let c = self.view.center();
        self.zoom_to(z, c);
        self.scroll.x = 0.;
        self.fit = true
    }
    // ---- caret movement by line ----
    fn lines_on(&mut self, i: usize) -> Vec<LineAt> {
        let story = self.story;
        let mut v = vec![];
        for f in self.story_frags(i).iter().filter(|f| f.story == story) {
            if let FragKind::Lines {
                m,
                path,
                x,
                y,
                lines,
                ..
            } = &f.kind
            {
                for k in lines.clone() {
                    v.push((i, path.clone(), m.clone(), k, *x, *y))
                }
            }
        }
        v
    }
    pub fn vertical(&mut self, dist: f32, extend: bool) {
        self.relayout(None);
        let Some((page, r)) = self.caret_box() else {
            return;
        };
        let goal = self.goal.unwrap_or(r.x);
        let top = |s: &Self, i: usize| s.pages.list.get(i).map_or(0., |p| p.y);
        let down = dist > 0.;
        // A whole screen, or just past the current line.
        let from = top(self, page) + if down { r.bottom() } else { r.y };
        let want = from + if dist.abs() > 1. { dist } else { 0. };
        let mut best: Option<(f32, LineAt)> = None;
        let lo = self.pages.page_at(want.min(from)).saturating_sub(1);
        let hi = (self.pages.page_at(want.max(from)) + 1).min(self.pages.list.len() - 1);
        let hf = matches!(self.story, Story::Hf(_));
        for i in if hf { page..=page } else { lo..=hi } {
            let y0 = top(self, i);
            for l in self.lines_on(i) {
                let q = &l.2.lines[l.3];
                let (a, b) = (y0 + l.5 + q.y, y0 + l.5 + q.y + q.h);
                let c = (a + b) / 2.;
                if (down && c <= from) || (!down && c >= from) {
                    continue;
                }
                let gap = if dist.abs() > 1. {
                    (c - want).abs()
                } else if down {
                    (a - from).max(0.)
                } else {
                    (from - b).max(0.)
                };
                let dx = (l.4 - goal).max(goal - l.4 - l.2.width).max(0.);
                let s = gap + dx * 3.;
                if best.as_ref().is_none_or(|x| s < x.0) {
                    best = Some((s, l))
                }
            }
        }
        let to = match best {
            Some((_, (_, path, m, k, x, _))) => At {
                byte: m.hit(&self.shown, k, goal - x),
                path,
            },
            // Past the first or last line the caret goes to its end.
            None => {
                let len = self.para_at(&self.head.path).map_or(0, |p| p.len());
                self.head.with(if down { len } else { 0 })
            }
        };
        self.go(to, extend);
        self.goal = Some(goal)
    }
    pub fn line_edge(&mut self, end: bool, extend: bool) {
        self.relayout(None);
        let Some((page, _)) = self.caret_box() else {
            return;
        };
        let head = self.head.clone();
        let line = self
            .lines_on(page)
            .into_iter()
            .find(|l| l.1 == head.path && l.2.line_of(head.byte) == l.3);
        if let Some((_, _, m, k, ..)) = line {
            let l = &m.lines[k];
            let last = k + 1 == m.lines.len() && !l.newline;
            let to = if !end {
                l.range.start
            } else if last {
                l.range.end
            } else {
                prev_char(&m.para.text, l.range.end).max(l.range.start)
            };
            self.go(head.with(to), extend)
        }
    }
    // ---- hit testing ----
    fn text_at(&mut self, p: Point) -> Option<At> {
        let (i, q) = self.page_point(p);
        let i = if matches!(self.story, Story::Hf(_)) {
            self.near
        } else {
            i
        };
        let q = if i == self.near && matches!(self.story, Story::Hf(_)) {
            self.on_page(i, p)
        } else {
            q
        };
        let v = self.story_frags(i);
        self.pages.hit(&self.shown, &v, self.story, q)
    }
    fn picture_at(&mut self, p: Point) -> Option<(At, u32, Rect)> {
        let (i, q) = self.page_point(p);
        let v = self.story_frags(i);
        let mut under = None;
        for f in v.iter().filter(|f| f.story == self.story) {
            match &f.kind {
                FragKind::Float { r, id, path, byte } if r.contains(q) => {
                    let hit = (
                        At {
                            path: path.clone(),
                            byte: *byte,
                        },
                        *id,
                        *r,
                    );
                    if self
                        .shown
                        .picture(*id)
                        .is_some_and(|p| p.wrap == ImgWrap::Behind)
                    {
                        under = Some(hit)
                    } else {
                        return Some(hit);
                    }
                }
                _ => {}
            }
        }
        for f in v.iter().filter(|f| f.story == self.story) {
            if let FragKind::Lines {
                m,
                path,
                x,
                y,
                lines,
                ..
            } = &f.kind
            {
                if !m.para.text.contains(OBJ) || !f.rect().inset(-2., -2.).contains(q) {
                    continue;
                }
                for (b, r, id) in self.inline_pictures(m, *x, *y, lines.clone()) {
                    if r.contains(q) {
                        return Some((
                            At {
                                path: path.clone(),
                                byte: b,
                            },
                            id,
                            r,
                        ));
                    }
                }
            }
        }
        // Text wins over a picture behind it.
        under.filter(|_| {
            !v.iter()
                .any(|f| matches!(f.kind, FragKind::Lines { .. }) && f.rect().contains(q))
        })
    }
    fn inline_pictures(
        &self,
        m: &ParaM,
        x: f32,
        y: f32,
        lines: Range<usize>,
    ) -> Vec<(usize, Rect, u32)> {
        let mut out = vec![];
        for (b, _) in m.para.text.match_indices(OBJ) {
            let id = m.para.style_at(b + 3).object;
            let Some(p) = self.shown.picture(id).filter(|p| p.wrap == ImgWrap::Inline) else {
                continue;
            };
            let k = m.line_of(b);
            if !lines.contains(&k) {
                continue;
            }
            if let Some(r) = m.rects(&self.shown, b..b + 3, k..k + 1).first() {
                let base = y + m.lines[k].base;
                out.push((b, rect(x + r.x, base - p.h, r.w, p.h), id))
            }
        }
        out
    }
    /// Page and box of the selected picture.
    pub fn picture_box(&mut self) -> Option<(usize, Rect)> {
        let (at, _) = self.picture()?;
        let v = self.visible();
        for i in v.start.saturating_sub(1)..(v.end + 1).min(self.pages.list.len()) {
            for f in self.story_frags(i).iter().filter(|f| f.story == self.story) {
                match &f.kind {
                    FragKind::Float { r, path, byte, .. }
                        if *path == at.path && *byte == at.byte =>
                    {
                        return Some((i, *r))
                    }
                    FragKind::Lines {
                        m,
                        path,
                        x,
                        y,
                        lines,
                        ..
                    } if *path == at.path => {
                        if let Some(p) = self
                            .inline_pictures(m, *x, *y, lines.clone())
                            .into_iter()
                            .find(|p| p.0 == at.byte)
                        {
                            return Some((i, p.1));
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }
    fn handles(r: Rect) -> [(usize, Point); 8] {
        let c = r.center();
        [
            (0, pt(r.x, r.y)),
            (1, pt(c.x, r.y)),
            (2, pt(r.right(), r.y)),
            (3, pt(r.right(), c.y)),
            (4, pt(r.right(), r.bottom())),
            (5, pt(c.x, r.bottom())),
            (6, pt(r.x, r.bottom())),
            (7, pt(r.x, c.y)),
        ]
    }
    fn handle_at(&mut self, p: Point) -> Option<(usize, usize, Rect)> {
        let (i, r) = self.picture_box()?;
        let s = self.screen(i, r);
        Self::handles(s)
            .into_iter()
            .find(|h| (h.1.x - p.x).abs() < 7. && (h.1.y - p.y).abs() < 7.)
            .map(|h| (h.0, i, r))
    }
    /// A column or row border under the pointer.
    fn border_at(&mut self, p: Point) -> Option<Drag> {
        let (i, q) = self.page_point(p);
        let near = 4. / self.zoom;
        for f in self.story_frags(i).iter().filter(|f| f.story == self.story) {
            if let FragKind::Cell {
                m,
                path,
                row,
                cell,
                r,
                ends,
            } = &f.kind
            {
                if !r.inset(-near, -near).contains(q) {
                    continue;
                }
                let g = ops::col_of(&m.t.rows[*row], *cell) + m.t.rows[*row].cells[*cell].span;
                let side = if m.t.rtl { r.x } else { r.right() };
                if (q.x - side).abs() < near && q.y > r.y && q.y < r.bottom() {
                    return Some(Drag::Column {
                        table: path.clone(),
                        edge: g - 1,
                        from: q.x,
                        now: q.x,
                    });
                }
                if ends.1 && (q.y - r.bottom()).abs() < near * 0.6 && q.x > r.x && q.x < r.right() {
                    let k = row + ops::row_span(&m.t, *row, *cell).max(1) - 1;
                    return Some(Drag::Row {
                        table: path.clone(),
                        row: k,
                        from: q.y,
                        now: q.y,
                        h: m.rows[k].h,
                    });
                }
            }
        }
        None
    }
    fn link_under(&mut self, p: Point) -> Option<Arc<str>> {
        let at = self.text_at(p)?;
        let q = para(self.shown.story(self.story), &at.path)?;
        let l = q.style_at(next_char(&q.text, at.byte)).link.clone()?;
        // The nearest text can be far from the pointer.
        let (i, x) = self.page_point(p);
        let hit = self.story_frags(i).iter().any(|f| {
            matches!(&f.kind, FragKind::Lines { path, .. } if *path == at.path)
                && f.rect().contains(x)
        });
        hit.then_some(l)
    }
    pub fn open_link(&mut self, l: &str, cx: &mut Cx) {
        match l.strip_prefix('#') {
            Some(b) => {
                if !self.goto_bookmark(b) {
                    cx.toast(cx.tr(
                        "The place this link points to is not in the document.",
                        "الموضع الذي يشير إليه هذا الرابط غير موجود في المستند.",
                    ))
                }
            }
            None => cx.requests.push(Request::Link(l.into())),
        }
    }
    // ---- frame ----
    pub fn canvas(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        self.view = rect(r.x, r.y, r.w - if ui.ar { 0. } else { 12. }, r.h);
        if ui.ar {
            self.view.x += 12.;
            self.view.w -= 12.
        }
        let bar = rect(if ui.ar { r.x } else { r.right() - 12. }, r.y, 12., r.h);
        self.relayout(Some(ui));
        if self.fit {
            let keep = self.scroll;
            self.fit_width();
            self.scroll.y = keep.y
        }
        let id = ui.id("midad-page");
        if self.focus {
            ui.focus(id);
            self.focus = false
        }
        let value = self
            .para_at(&self.head.path)
            .map(|p| p.text.replace(OBJ, ""));
        let label = ui.tr("Document", "المستند").to_owned();
        let menu = ui.id("midad-context");
        let ev = ui.canvas(id, self.view, &label, value);
        self.event(ui, ev, id, menu, cx);
        self.relayout(Some(ui));
        self.show_caret();
        self.clamp_scroll();
        if let Drag::Text { .. } = self.drag {
            let p = ui.pos();
            let v = self.view;
            let d = (p.y - v.bottom()).max(0.) - (v.y - p.y).max(0.);
            if d != 0. {
                self.scroll.y += d.clamp(-60., 60.) * 0.35;
                self.clamp_scroll();
                self.drag_text(p);
                self.reveal = false;
                ui.wake(16)
            }
        }
        let v = self.view;
        ui.clip(v, |ui| self.paint(ui, id));
        let c = self.pages.height() * self.zoom + 2. * PAD;
        let sid = ui.id("midad-scroll");
        self.scroll.y = ui.scrollbar(sid, bar, c, self.scroll.y);
        let wide = self.pages.width() * self.zoom + 2. * PAD;
        if wide > v.w + 1. {
            let sid = ui.id("midad-scroll-h");
            self.scroll.x = ui.scrollbar_h(sid, v, wide, self.scroll.x)
        }
        let items = if ui.popup_open(menu) {
            self.context(cx.ar)
        } else {
            vec![]
        };
        if let Some(i) = ui.menu(menu, &items, 230.) {
            self.focus = true;
            self.run(&i.cmd, &i.arg, cx);
            ui.again()
        }
        for data in self.img.wanted.drain(..) {
            cx.requests.push(Request::Work {
                tag: "midad-image",
                job: Box::new(move || Box::new(paint::decode_job(data))),
            })
        }
    }
    fn event(&mut self, ui: &mut Ui, ev: Event, id: Id, menu: Id, cx: &mut Cx) {
        let p = ui.pos();
        let m = ui.mods();
        match ev {
            Event::Down {
                touch: true,
                clicks: 1,
                ..
            } => {
                self.drag = Drag::Pan {
                    scroll: self.scroll,
                    moved: false,
                }
            }
            Event::Down {
                button: Button::Left,
                clicks,
                ..
            } => self.press(ui, p, clicks, m, cx),
            Event::Down {
                button: Button::Right,
                ..
            } => {
                self.context_at(p, cx);
                ui.open_menu_at_pointer(menu)
            }
            Event::Move => self.moved(ui, p, m),
            Event::Up { .. } => self.release(p, cx),
            Event::Cancel => self.drag = Drag::None,
            Event::Wheel { dx, dy } => {
                let (dx, dy) = if m.shift { (dy, 0.) } else { (dx, dy) };
                self.scroll.y -= dy;
                self.scroll.x -= dx;
                self.clamp_scroll();
                ui.again()
            }
            Event::Zoom(k) => self.zoom_to(self.zoom * k, p),
            Event::Text(s) => {
                let s: String = s.chars().filter(|c| !c.is_control()).collect();
                if !s.is_empty() {
                    self.insert_text(&s, 1);
                    // Undo goes back a word at a time.
                    if s.ends_with(' ') {
                        self.hist.seal()
                    }
                }
            }
            Event::Compose(s) => {
                if self.has_sel() && !s.is_empty() {
                    self.edit(0, |e| e.remove())
                }
                self.compose = s;
                self.dirty = true;
                self.reveal = true
            }
            Event::Key(k) => {
                if !self.key(ui, k, m, menu, cx) {
                    ui.give_back(Event::Key(k))
                }
            }
            _ => {}
        }
        if ui.focused(id) && !ui.is_active(id) && self.drag != Drag::None {
            // The release went elsewhere, for example to a dialog.
            self.drag = Drag::None
        }
        if ui.over(self.view) && self.drag == Drag::None {
            let c = if let Some((h, ..)) = self.handle_at(p) {
                size_cursor(h)
            } else if self.picture_at(p).is_some() {
                Cursor::Move
            } else if let Some(d) = self.border_at(p) {
                if matches!(d, Drag::Column { .. }) {
                    Cursor::SizeWE
                } else {
                    Cursor::SizeNS
                }
            } else if m.ctrl && self.link_under(p).is_some() {
                Cursor::Hand
            } else {
                Cursor::Text
            };
            ui.cursor(c)
        }
    }
    fn press(&mut self, ui: &mut Ui, p: Point, clicks: u8, m: Mods, cx: &mut Cx) {
        self.compose.clear();
        if self.pages.list.is_empty() {
            return;
        }
        let (i, q) = self.page_point(p);
        let page = &self.pages.list[i];
        // Above and below the text area live the header and footer.
        if !self.web {
            let (top, low) = (page.sec.margin[0], page.h - page.sec.margin[2]);
            let zone = if q.y < top && q.y >= 0. {
                Some(true)
            } else if q.y > low && q.y <= page.h {
                Some(false)
            } else {
                None
            };
            let inside = matches!(self.story, Story::Hf(_));
            let id = zone.and_then(|h| if h { page.header } else { page.footer });
            match zone {
                Some(h) if clicks == 2 && !inside => {
                    self.enter_hf(h, i);
                    return;
                }
                Some(_) if inside && id.is_some_and(|x| self.story != Story::Hf(x)) => {
                    self.story = Story::Hf(id.unwrap_or(0));
                    self.near = i;
                    let path = first_para(self.blocks());
                    self.go(At { path, byte: 0 }, false)
                }
                Some(h) if inside && id.is_none() => {
                    self.enter_hf(h, i);
                    return;
                }
                Some(_) if inside => self.near = i,
                None if inside && clicks == 2 => {
                    self.leave_story();
                    if let Some(at) = self.text_at(p) {
                        self.go(at, false)
                    }
                    return;
                }
                _ => {}
            }
        }
        if !matches!(self.story, Story::Hf(_)) {
            // A click in a footnote edits the note.
            let y = q.y;
            let list = &self.pages.list[i].frags;
            let note = list
                .iter()
                .filter(|f| matches!(f.story, Story::Note(_)))
                .find(|f| {
                    let r = f.rect();
                    y >= r.y - 1. && y <= r.bottom() + 1.
                })
                .map(|f| f.story);
            let to = note.unwrap_or(Story::Body);
            if to != self.story {
                self.story = to;
                let path = first_para(self.blocks());
                self.go(At { path, byte: 0 }, false)
            }
        }
        if let Some((corner, _, r)) = self.handle_at(p) {
            if let Some((at, _)) = self.picture() {
                self.drag = Drag::Size {
                    at,
                    corner,
                    start: r,
                    now: r,
                };
                return;
            }
        }
        if let Some((at, _, r)) = self.picture_at(p) {
            self.go(at.clone(), false);
            self.go(at.with(at.byte + 3), true);
            self.reveal = false;
            if clicks == 2 {
                self.run("pictureProps", "", cx);
                return;
            }
            self.drag = Drag::MovePic {
                at,
                grab: q,
                start: r,
                now: r,
                on: false,
            };
            return;
        }
        if clicks == 1 {
            if let Some(d) = self.border_at(p) {
                self.drag = d;
                return;
            }
        }
        if m.ctrl {
            if let Some(l) = self.link_under(p) {
                return self.open_link(&l, cx);
            }
        }
        let Some(at) = self.text_at(p) else { return };
        let from = match clicks {
            1 if m.shift => {
                let a = self.anchor.clone();
                self.go(at, true);
                (a.clone(), a)
            }
            1 => {
                self.go(at.clone(), false);
                (at.clone(), at)
            }
            n => {
                let r = if n == 2 {
                    self.word_range(&at)
                } else {
                    self.para_range(&at)
                };
                self.go(r.0.clone(), false);
                self.go(r.1.clone(), true);
                r
            }
        };
        self.reveal = false;
        self.drag = Drag::Text {
            unit: clicks.min(3),
            from,
        };
        ui.again()
    }
    fn drag_text(&mut self, p: Point) {
        let Drag::Text { unit, from } = self.drag.clone() else {
            return;
        };
        let Some(at) = self.text_at(p) else { return };
        let (a, b) = match unit {
            1 => (at.clone(), at),
            2 => self.word_range(&at),
            _ => self.para_range(&at),
        };
        if b > from.1 {
            self.anchor = from.0;
            self.head = b
        } else if a < from.0 {
            self.anchor = from.1;
            self.head = a
        } else {
            self.anchor = from.0;
            self.head = from.1
        }
        self.pending = None;
        self.blink = Instant::now()
    }
    fn moved(&mut self, ui: &mut Ui, p: Point, m: Mods) {
        let z = self.zoom;
        let crop = self.crop;
        let page = |s: &Self| {
            let i = s.page_point(ui.press_pos()).0;
            s.on_page(i, p)
        };
        match self.drag.clone() {
            Drag::Text { .. } => self.drag_text(p),
            Drag::Pan { scroll, moved } => {
                let a = ui.press_pos();
                let far = (p.x - a.x).abs().max((p.y - a.y).abs()) > 6.;
                if moved || far {
                    self.scroll = pt(scroll.x - (p.x - a.x), scroll.y - (p.y - a.y));
                    self.drag = Drag::Pan {
                        scroll,
                        moved: true,
                    };
                    self.clamp_scroll()
                }
            }
            Drag::Size {
                at, corner, start, ..
            } => {
                let q = page(self);
                let (mut l, mut t, mut r, mut b) =
                    (start.x, start.y, start.right(), start.bottom());
                if matches!(corner, 0 | 6 | 7) {
                    l = q.x.min(r - 8.)
                }
                if matches!(corner, 2..=4) {
                    r = q.x.max(l + 8.)
                }
                if matches!(corner, 0..=2) {
                    t = q.y.min(b - 8.)
                }
                if matches!(corner, 4..=6) {
                    b = q.y.max(t + 8.)
                }
                if crop {
                    // Cropping can only take away, or give back what was cut.
                    let c = self
                        .picture()
                        .and_then(|p| self.doc.picture(p.1))
                        .map_or([0.; 4], |p| p.crop);
                    let (fw, fh) = (
                        start.w / (1. - c[0] - c[2]).max(0.01),
                        start.h / (1. - c[1] - c[3]).max(0.01),
                    );
                    l = l.max(start.x - c[0] * fw);
                    t = t.max(start.y - c[1] * fh);
                    r = r.min(start.right() + c[2] * fw);
                    b = b.min(start.bottom() + c[3] * fh)
                } else if corner % 2 == 0 && !m.shift {
                    // Corners keep the proportions.
                    let k = ((r - l) / start.w).max((b - t) / start.h);
                    let (w, h) = (start.w * k, start.h * k);
                    if matches!(corner, 0 | 6) {
                        l = r - w
                    } else {
                        r = l + w
                    }
                    if matches!(corner, 0 | 2) {
                        t = b - h
                    } else {
                        b = t + h
                    }
                }
                self.drag = Drag::Size {
                    at,
                    corner,
                    start,
                    now: rect(l, t, r - l, b - t),
                };
                ui.cursor(size_cursor(corner))
            }
            Drag::MovePic {
                at,
                grab,
                start,
                on,
                ..
            } => {
                let q = page(self);
                let (dx, dy) = (q.x - grab.x, q.y - grab.y);
                let on = on || dx.abs().max(dy.abs()) * z > 4.;
                self.drag = Drag::MovePic {
                    at,
                    grab,
                    start,
                    now: start.offset(dx, dy),
                    on,
                };
                ui.cursor(Cursor::Move)
            }
            Drag::Column {
                table, edge, from, ..
            } => {
                let q = page(self);
                self.drag = Drag::Column {
                    table,
                    edge,
                    from,
                    now: q.x,
                };
                ui.cursor(Cursor::SizeWE)
            }
            Drag::Row {
                table,
                row,
                from,
                h,
                ..
            } => {
                let q = page(self);
                self.drag = Drag::Row {
                    table,
                    row,
                    from,
                    now: q.y.max(from - h + 8.),
                    h,
                };
                ui.cursor(Cursor::SizeNS)
            }
            _ => {}
        }
    }
    fn release(&mut self, p: Point, cx: &mut Cx) {
        match std::mem::take(&mut self.drag) {
            Drag::Text { .. } => {
                if self.painter.is_some() {
                    self.paint_format()
                }
            }
            Drag::Pan { moved: false, .. } => {
                if let Some(l) = self.link_under(p) {
                    return self.open_link(&l, cx);
                }
                if let Some(at) = self.text_at(p) {
                    self.go(at, false)
                }
            }
            Drag::Size { start, now, .. } if start != now => {
                let crop = self.crop;
                self.set_picture(|x| {
                    if crop {
                        let c = x.crop;
                        let (fw, fh) = (
                            start.w / (1. - c[0] - c[2]).max(0.01),
                            start.h / (1. - c[1] - c[3]).max(0.01),
                        );
                        x.crop = [
                            c[0] + (now.x - start.x) / fw,
                            c[1] + (now.y - start.y) / fh,
                            c[2] + (start.right() - now.right()) / fw,
                            c[3] + (start.bottom() - now.bottom()) / fh,
                        ]
                        .map(|v| if v < 0.0005 { 0. } else { v.min(0.98) })
                    } else if let Place::At(v) = &mut x.x.1 {
                        *v += now.x - start.x
                    }
                    if let (false, Place::At(v)) = (crop, &mut x.y.1) {
                        *v += now.y - start.y
                    }
                    x.w = now.w;
                    x.h = now.h
                });
                self.reveal = false
            }
            Drag::MovePic {
                at, now, on: true, ..
            } => self.drop_picture(at, now, p),
            Drag::Column {
                table: path,
                edge,
                from,
                now,
            } if (now - from).abs() > 0.5 => {
                self.edit(0, |e| {
                    if let Some(t) = table_mut(e.doc.story_mut(e.story), &path) {
                        let d = if t.rtl { from - now } else { now - from };
                        let d = d.max(12. - t.cols[edge]);
                        match t.cols.get(edge + 1).copied() {
                            // The neighbour gives the space, so the table keeps its width.
                            Some(n) => {
                                let d = d.min(n - 12.);
                                t.cols[edge] += d;
                                t.cols[edge + 1] -= d
                            }
                            None => t.cols[edge] += d,
                        }
                    }
                });
                self.reveal = false
            }
            Drag::Row {
                table: path,
                row,
                from,
                now,
                h,
            } if (now - from).abs() > 0.5 => {
                self.edit(0, |e| {
                    if let Some(r) =
                        table_mut(e.doc.story_mut(e.story), &path).and_then(|t| t.rows.get_mut(row))
                    {
                        r.height = (h + now - from).max(8.)
                    }
                });
                self.reveal = false
            }
            _ => {}
        }
    }
    fn drop_picture(&mut self, at: At, now: Rect, p: Point) {
        let Some((_, id)) = self.picture() else {
            return;
        };
        let Some(pic) = self.doc.picture(id).cloned() else {
            return;
        };
        let Some(to) = self.text_at(p) else { return };
        let moved = |e: &mut Self, to: At| {
            // Takes the character out and puts it back at the new place.
            let mut to = to;
            let b = e.doc.story_mut(e.story);
            let Some(q) = para_mut(b, &at.path) else {
                return;
            };
            let s = q.style_at(at.byte + 3).clone();
            q.delete(at.byte..at.byte + 3);
            if to.path == at.path && to.byte > at.byte {
                to.byte = to.byte.saturating_sub(3).max(at.byte)
            }
            if let Some(q) = para_mut(b, &to.path) {
                let i = to.byte.min(q.len());
                q.insert(i, "\u{fffc}", &s);
                e.anchor = to.with(i);
                e.head = to.with(i + 3)
            }
        };
        if pic.wrap == ImgWrap::Inline {
            let same = to.path == at.path && (at.byte..=at.byte + 3).contains(&to.byte);
            if !same {
                self.edit(0, |e| moved(e, to))
            }
            return;
        }
        // The nearest paragraph becomes the anchor, so the picture travels with the text beside it.
        let (i, _) = self.page_point(p);
        let Some(page) = self.pages.list.get(i) else {
            return;
        };
        let (left, page_y) = (page.sec.margin[3], page.y);
        let top = self.story_frags(i).iter().find_map(|f| match &f.kind {
            FragKind::Lines { path, y, lines, .. }
                if f.story == self.story && *path == to.path && lines.start == 0 =>
            {
                Some(*y)
            }
            _ => None,
        });
        // `now` is in the coordinates of the page the drag began on.
        let (from, _) = self.picture_box().unwrap_or((i, now));
        let dy = self.pages.list.get(from).map_or(0., |p| p.y) - page_y;
        let r = now.offset(0., dy);
        self.edit(0, |e| {
            let new = Picture {
                x: (Anchor::Margin, Place::At(r.x - left)),
                y: match top {
                    Some(t) => (Anchor::Text, Place::At(r.y - t)),
                    None => (Anchor::Page, Place::At(r.y)),
                },
                xml: None,
                ..pic
            };
            let n = e.doc.intern(Obj::Picture(new));
            if to.path != at.path {
                moved(e, to.with(0))
            }
            let a = e.sel().0;
            if let Some(q) = para_mut(e.doc.story_mut(e.story), &a.path) {
                q.apply(a.byte..a.byte + 3, |s| s.object = n)
            }
        });
        self.reveal = false
    }
    fn key(&mut self, ui: &mut Ui, k: u16, m: Mods, menu: Id, cx: &mut Cx) -> bool {
        if !self.compose.is_empty() {
            return true;
        }
        let page = (self.view.h / self.zoom * 0.85).max(60.);
        match k {
            key::LEFT | key::RIGHT if !m.alt => self.arrow(k == key::RIGHT, m.ctrl, m.shift),
            key::UP | key::DOWN if m.ctrl => self.para_edge(k == key::DOWN, m.shift),
            key::UP => self.vertical(-1., m.shift),
            key::DOWN => self.vertical(1., m.shift),
            key::PGUP if !m.ctrl => self.vertical(-page, m.shift),
            key::PGDN if !m.ctrl => self.vertical(page, m.shift),
            key::HOME | key::END if m.ctrl => self.doc_edge(k == key::END, m.shift),
            key::HOME | key::END => self.line_edge(k == key::END, m.shift),
            key::BACK if !m.alt => self.backspace(m.ctrl),
            key::DELETE if !m.shift => self.delete_forward(m.ctrl),
            key::ENTER if m.shift => self.insert_text("\u{2028}", 0),
            key::ENTER if !m.ctrl && !m.alt => {
                if self.picture().is_some() {
                    self.run("pictureProps", "", cx);
                } else {
                    self.enter()
                }
            }
            key::TAB if !m.ctrl && !m.alt => self.tab_key(m.shift),
            key::ESC => {
                if self.drag != Drag::None {
                    self.drag = Drag::None
                } else if self.painter.is_some() {
                    self.painter = None
                } else if self.crop {
                    self.crop = false
                } else if self.find.is_some() {
                    self.find = None
                } else if self.story != Story::Body {
                    self.leave_story()
                } else if self.has_sel() {
                    self.go(self.head.clone(), false)
                } else {
                    return false;
                }
            }
            key::APPS => self.open_context(ui, menu, cx),
            key::F10 if m.shift => self.open_context(ui, menu, cx),
            _ => return false,
        }
        true
    }
    fn open_context(&mut self, ui: &mut Ui, menu: Id, cx: &mut Cx) {
        self.relayout(None);
        self.reveal = true;
        self.show_caret();
        if let Some((i, r)) = self.caret_box() {
            self.misspelled(cx);
            ui.open_popup(menu, self.screen(i, r))
        }
    }
    /// Right click keeps a selection it lands in.
    fn context_at(&mut self, p: Point, cx: &mut Cx) {
        if let Some((at, ..)) = self.picture_at(p) {
            self.go(at.clone(), false);
            self.go(at.with(at.byte + 3), true);
            self.reveal = false;
            return;
        }
        if let Some(at) = self.text_at(p) {
            let (a, b) = self.sel();
            let cells = matches!(self.span(), ops::Span::Cells { .. });
            if !(self.has_sel() && at >= a && at <= b) && !cells {
                self.go(at, false);
                self.reveal = false
            }
        }
        self.misspelled(cx)
    }
    /// Loads suggestions when the caret is in a misspelled word.
    fn misspelled(&mut self, cx: &mut Cx) {
        self.spell.hints = None;
        if self.has_sel() {
            return;
        }
        let Some(p) = self.para_at(&self.head.path).cloned() else {
            return;
        };
        let i = self.head.byte;
        if let Some(r) = self
            .spell
            .errors(&p)
            .into_iter()
            .find(|r| r.start <= i && i <= r.end)
        {
            self.spell.suggest(&p.text[r], cx)
        }
    }
    /// Replaces the misspelled word at the caret.
    pub fn correct(&mut self, to: &str) {
        let Some(p) = self.para_at(&self.head.path).cloned() else {
            return;
        };
        let i = self.head.byte;
        let word = self.spell.hints.as_ref().map(|h| h.0.clone());
        if let Some(r) = self
            .spell
            .errors(&p)
            .into_iter()
            .find(|r| r.start <= i && i <= r.end && Some(&p.text[r.clone()]) == word.as_deref())
        {
            let s = p.style_at(next_char(&p.text, r.start)).clone();
            let path = self.head.path.clone();
            let to = to.to_owned();
            self.edit(0, |e| {
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &path) {
                    p.delete(r.clone());
                    p.insert(r.start, &to, &s)
                }
                e.head.byte = r.start + to.len();
                e.anchor = e.head.clone()
            })
        }
    }
    // ---- painting ----
    fn selection_marks(&self) -> Vec<(Path, Range<usize>)> {
        if !self.has_sel() || self.picture().is_some() {
            return vec![];
        }
        match self.span() {
            s @ ops::Span::Text { .. } => ops::span_paras(self.blocks(), &s),
            _ => vec![],
        }
    }
    fn comment_marks(&self, p: &Para) -> Vec<Range<usize>> {
        let mut v = vec![];
        if self.doc.comments.is_empty() || !p.text.contains(OBJ) {
            return v;
        }
        let (mut at, mut from) = (0, None);
        for r in &p.runs {
            at += r.0;
            match self.shown.obj(r.1.object).map(|o| &**o) {
                Some(Obj::Mark {
                    kind: MarkKind::CommentStart(_),
                    ..
                }) => from = Some(at),
                Some(Obj::Mark {
                    kind: MarkKind::CommentEnd(_),
                    ..
                }) => v.push(from.take().unwrap_or(0)..at),
                _ => {}
            }
        }
        if let Some(f) = from {
            v.push(f..p.len())
        }
        v
    }
    fn paint(&mut self, ui: &mut Ui, id: Id) {
        let v = self.view;
        ui.p.fill(v, ui.t.desk);
        let vis = self.visible();
        let sel = self.selection_marks();
        let find = self.find.take();
        let mut img = std::mem::take(&mut self.img);
        let story = self.story;
        let mut keep = HashSet::new();
        let mut words = vec![];
        let ar = ui.ar;
        for i in vis.clone() {
            let page = &self.pages.list[i];
            let (w, h, sec) = (page.w, page.h, page.sec.clone());
            let r = self.screen(i, rect(0., 0., w, h));
            ui.p.shadow(
                r,
                0.,
                6.,
                Color::BLACK.alpha(if ui.t.dark { 0.45 } else { 0.18 }),
            );
            ui.p.fill(r, Color::WHITE);
            let hf = if self.web {
                Rc::new(vec![])
            } else {
                self.eng.hf(&self.shown, &self.pages, i)
            };
            let body = &self.pages.list[i].frags;
            for f in body.iter().chain(hf.iter()) {
                if let FragKind::Lines { m, .. } = &f.kind {
                    keep.insert(Arc::as_ptr(&m.para) as usize);
                    words.push(m.para.clone())
                }
            }
            let marks = |s: Story, path: &Path| {
                let mut out: Vec<(Range<usize>, Color)> = vec![];
                if let Some(p) = para(self.shown.story(s), path) {
                    out.extend(self.comment_marks(p).into_iter().map(|r| (r, COMMENT)))
                }
                if let Some(f) = &find {
                    out.extend(find::marks(f, s, path))
                }
                if s == story {
                    out.extend(
                        sel.iter()
                            .filter(|x| x.0 == *path)
                            .map(|x| (x.1.clone(), SELECT)),
                    )
                }
                out
            };
            let o = self.origin(i);
            let z = self.zoom;
            let editing = matches!(story, Story::Hf(_));
            let mat = then(scale(z, z), translate(o.x, o.y));
            ui.p.clip(r.intersect(&v), |p| {
                p.with(mat, |p| {
                    let veil = Color::WHITE.alpha(0.5);
                    paint::frags(p, &self.shown, &self.pages, &hf, &mut img, &marks);
                    if !editing && !hf.is_empty() {
                        p.fill(rect(0., 0., w, sec.margin[0]), veil);
                        p.fill(rect(0., h - sec.margin[2], w, sec.margin[2]), veil)
                    }
                    paint::frags(p, &self.shown, &self.pages, body, &mut img, &marks);
                    if editing {
                        let q = rect(0., sec.margin[0], w, h - sec.margin[0] - sec.margin[2]);
                        p.fill(q, veil);
                        for y in [q.y, q.bottom()] {
                            p.line_dash(pt(0., y), pt(w, y), ACCENT.alpha(0.6), 1. / z, Dash::Dash)
                        }
                    }
                    let cur = if editing { &hf[..] } else { &body[..] };
                    self.overlays(p, cur, &sel)
                })
            });
            if editing {
                self.hf_tags(ui, r, &sec, i, ar)
            }
        }
        self.img = img;
        self.find = find;
        if !self.dirty {
            self.eng.trim(&keep)
        }
        words.dedup_by(|a, b| Arc::ptr_eq(a, b));
        self.visible_words = words;
        self.drag_preview(ui);
        self.paint_caret(ui, id)
    }
    /// Labels beside the header and footer while they are edited.
    fn hf_tags(&self, ui: &mut Ui, r: Rect, sec: &Section, i: usize, ar: bool) {
        let p = &self.pages.list[i];
        let z = self.zoom;
        for (head, id) in [(true, p.header), (false, p.footer)] {
            let mut t = match (head, ar) {
                (true, false) => "Header",
                (true, true) => "الترويسة",
                (false, false) => "Footer",
                _ => "التذييل",
            }
            .to_owned();
            if p.first {
                t = if ar {
                    format!("{t}: الصفحة الأولى")
                } else {
                    format!("First page {}", t.to_lowercase())
                }
            }
            let w = ui.measure(&t, 11.5, 500) + 14.;
            let y = if head {
                r.y + sec.margin[0] * z
            } else {
                r.bottom() - sec.margin[2] * z - 18.
            };
            let q = rect(r.x, y, r.w, 18.).start(w, ar).0;
            let on = id.map(Story::Hf) == Some(self.story) && self.near == i;
            ui.p.fill(q, if on { ACCENT } else { rgb(0x8a94a3) });
            ui.label(q, &t, 11.5, 500, Color::WHITE, Align::Center)
        }
    }
    /// Cell selection, empty selected lines and spelling, in page coordinates.
    fn overlays(&self, p: &Painter, v: &[Frag], sel: &[(Path, Range<usize>)]) {
        let z = self.zoom;
        let cells = match self.span() {
            ops::Span::Cells { table, rows, cols } if self.has_sel() => Some((table, rows, cols)),
            _ => None,
        };
        for f in v {
            match &f.kind {
                FragKind::Cell {
                    m,
                    path,
                    row,
                    cell,
                    r,
                    ..
                } if f.story == self.story => {
                    if let Some((t, rows, cols)) = &cells {
                        let g = ops::col_of(&m.t.rows[*row], *cell);
                        let e = g + m.t.rows[*row].cells[*cell].span - 1;
                        if t == path
                            && (rows.0..=rows.1).contains(row)
                            && e >= cols.0
                            && g <= cols.1
                        {
                            p.fill(*r, ACCENT.alpha(0.22))
                        }
                    }
                }
                FragKind::Lines {
                    m,
                    path,
                    x,
                    y,
                    lines,
                    ..
                } => {
                    if f.story == self.story {
                        // Selected line ends show even without text.
                        for (q, r) in sel.iter().filter(|s| s.0 == *path) {
                            let last = sel.last().is_some_and(|l| l.0 == *q);
                            if r.end == m.para.len()
                                && !last
                                && lines.contains(&(m.lines.len() - 1))
                            {
                                let c = m.caret(&self.shown, r.end).offset(*x, *y);
                                let w = 5.;
                                let cx = if m.res.rtl { c.x - w } else { c.x };
                                p.fill(rect(cx, c.y, w, c.h), SELECT.alpha(0.8))
                            }
                        }
                    }
                    for e in self.spell.errors(&m.para) {
                        // The word being typed is not marked yet.
                        if self.head.path == *path
                            && e.end == self.head.byte
                            && f.story == self.story
                            && !self.has_sel()
                        {
                            continue;
                        }
                        for r in m.rects(&self.shown, e, lines.clone()) {
                            let k = m.lines.iter().find(|l| (l.y - r.y).abs() < 0.5);
                            let y = y + k.map_or(r.bottom(), |l| l.base) + 2.5;
                            wave(p, x + r.x, x + r.right(), y, 1. / z)
                        }
                    }
                }
                _ => {}
            }
        }
    }
    fn drag_preview(&mut self, ui: &mut Ui) {
        let line = ui.t.accent;
        match self.drag.clone() {
            Drag::Column { now, .. } => {
                let i = self.page_point(ui.press_pos()).0;
                let x = self.screen(i, rect(now, 0., 0., 0.)).x;
                ui.p.line(pt(x, self.view.y), pt(x, self.view.bottom()), line, 1.)
            }
            Drag::Row { now, .. } => {
                let i = self.page_point(ui.press_pos()).0;
                let y = self.screen(i, rect(0., now, 0., 0.)).y;
                ui.p.line(pt(self.view.x, y), pt(self.view.right(), y), line, 1.)
            }
            _ => {}
        }
        let (now, moving) = match &self.drag {
            Drag::Size { now, .. } => (Some(*now), false),
            Drag::MovePic { now, on: true, .. } => (Some(*now), true),
            _ => (None, false),
        };
        let Some((i, r)) = self.picture_box() else {
            return;
        };
        if let Some(n) = now {
            let q = self.screen(i, n);
            ui.p.round_dash(q, 0., ACCENT, 1.5, Dash::Dash);
            if moving {
                return;
            }
            let t =
                digits(format!("{:.1} × {:.1}", n.w / CM, n.h / CM), ui.ar) + ui.tr(" cm", " سم");
            let w = ui.measure(&t, 11.5, 500) + 14.;
            let b = rect(q.x, q.bottom() + 6., w, 20.);
            ui.p.round(b, 4., ui.t.ink);
            ui.label(b, &t, 11.5, 500, ui.t.paper, Align::Center);
            return;
        }
        let s = self.screen(i, r);
        ui.p.stroke(s.inset(-0.5, -0.5), ACCENT, 1.5);
        for (k, h) in Self::handles(s) {
            if self.crop {
                let (w, t) = if k % 4 == 1 {
                    (18., 4.)
                } else if k % 4 == 3 {
                    (4., 18.)
                } else {
                    (8., 8.)
                };
                ui.p.fill(rect(h.x - w / 2., h.y - t / 2., w, t), rgb(0x1b1b1b));
                ui.p.stroke(rect(h.x - w / 2., h.y - t / 2., w, t), Color::WHITE, 1.)
            } else {
                let q = rect(h.x - 4.5, h.y - 4.5, 9., 9.);
                ui.p.ellipse(q, Color::WHITE);
                ui.p.round_stroke(q, 4.5, ACCENT, 1.5)
            }
        }
    }
    fn paint_caret(&mut self, ui: &mut Ui, id: Id) {
        let Some((i, r)) = self.caret_box() else {
            return;
        };
        self.near = if self.reveal { self.near } else { i };
        let s = self.screen(i, r);
        if !ui.focused(id) {
            return;
        }
        ui.mem.ime = Some(rect(s.x, s.y, 1., s.h));
        if self.picture().is_some() {
            return;
        }
        let t = self.blink.elapsed().as_millis() as u64;
        let on = t % 1060 < 530;
        ui.wake((530 - t % 530) as u32 + 1);
        if on {
            let w = (1.4 * self.zoom).clamp(1.2, 3.);
            ui.p.fill(rect((s.x - w / 2.).round(), s.y, w, s.h), Color::BLACK)
        }
    }
}
fn size_cursor(h: usize) -> Cursor {
    match h {
        0 | 4 => Cursor::SizeNWSE,
        2 | 6 => Cursor::SizeNESW,
        1 | 5 => Cursor::SizeNS,
        _ => Cursor::SizeWE,
    }
}
fn wave(p: &Painter, a: f32, b: f32, y: f32, px: f32) {
    let c = rgb(0xd93025);
    let (mut x, mut up) = (a, false);
    while x < b {
        let n = (x + 2.).min(b);
        let (y0, y1) = if up {
            (y + 1., y - 1.)
        } else {
            (y - 1., y + 1.)
        };
        p.line(pt(x, y0), pt(n, y1), c, px.max(0.9));
        x = n;
        up = !up
    }
}
