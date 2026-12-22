//! Input and painting of the sheet surface.
use super::view::*;
use super::*;
use crate::engine::cf;
use crate::engine::edit::*;
use warraq_ui::gfx::Dash;
use warraq_ui::text::Align;

impl Daftar {
    pub fn grid(&mut self, ui: &mut Ui, all: Rect, cx: &mut Cx) {
        let id = ui.id("grid");
        if std::mem::take(&mut self.refocus) {
            ui.focus(id);
        }
        // Bars come first so that a press on them does not reach the cells.
        let (side, rest) = all.end(12., self.sheet().rtl);
        let (under, area) = rest.bottom_strip(12.);
        self.area = area;
        ui.p.fill(side, ui.t.paper);
        ui.p.fill(under, ui.t.paper);
        self.bars_of(ui, side, under);
        let at = self.at();
        let value = format!(
            "{} {}",
            cell_name(at.r, at.c),
            self.book().text(self.sheet(), at.r, at.c)
        );
        let tick = matches!(ui.ev, Event::Tick);
        let label = ui.tr("Sheet", "الورقة").to_string();
        let ev = ui.canvas(id, area, &label, Some(value));
        if tick && self.drag != Drag::None {
            self.drag_to(ui, cx);
        }
        self.input(ui, ev, cx);
        self.paint(ui, id);
        if self
            .edit
            .as_ref()
            .is_some_and(|e| self.sheet().id == e.sheet)
        {
            self.cell_box(ui, id);
        }
        self.hints(ui);
    }
    fn bars_of(&mut self, ui: &mut Ui, side: Rect, under: Rect) {
        let s = self.sheet().clone();
        let g = self.geo();
        let (er, ec) = s.extent();
        let c = g.cells();
        let (vw, vh) = (c.w - g.frozen().0, c.h - g.frozen().1);
        let z = g.z as f64;
        // A little empty space always follows the data, and scrolling further adds more.
        let far = |sz: &Sizes, last: u32, spare: u32, pos: f64, view: f32, frozen: f64| {
            let used = sz.offset((last + spare).min(sz.count)) - frozen;
            (used.max(pos + view as f64 / z * 1.25)).min(sz.total() - frozen) * z
        };
        let h = far(&s.heights, er, 40, g.y, vh, g.fy) as f32;
        let w = far(&s.widths, ec, 8, g.x, vw, g.fx) as f32;
        let (id, track) = (
            ui.id("bar-v"),
            rect(side.x, side.y + g.hh, side.w, side.h - 12. - g.hh),
        );
        let y = ui.scrollbar(id, track, h, (g.y * z) as f32);
        let id = ui.id("bar-h");
        let w = w.max(under.w);
        // The bar measures from the left, and right-to-left sheets start on the right.
        let pos = |x: f32| if g.rtl { w - under.w - x } else { x };
        let x = ui.scrollbar_h(id, under, w, pos((g.x * z) as f32));
        let v = self.view();
        if (y - (g.y * z) as f32).abs() > 0.5 {
            v.y = (y as f64 / z).max(0.);
        }
        if (x - pos((g.x * z) as f32)).abs() > 0.5 {
            v.x = (pos(x) as f64 / z).max(0.);
        }
    }

    fn input(&mut self, ui: &mut Ui, ev: Event, cx: &mut Cx) {
        match ev {
            Event::None => self.hover(ui),
            Event::Wheel { dx, dy } => {
                let z = self.zoom() as f64;
                let dx = if self.sheet().rtl { -dx } else { dx };
                self.scroll_by(-dx as f64 / z, -dy as f64 / z);
                self.close_floating(ui);
            }
            Event::Zoom(f) => {
                let (z, p) = (self.zoom() * f, ui.pos());
                self.set_zoom(z, Some(p));
            }
            Event::Down {
                button,
                clicks,
                touch,
            } => self.press(ui, button, clicks, touch, cx),
            Event::Move => {
                if self.drag == Drag::None {
                    self.hover(ui);
                } else {
                    self.drag_to(ui, cx);
                }
            }
            Event::Up { .. } => self.release(ui, cx),
            Event::Cancel => {
                self.drag = Drag::None;
                self.doc.seal();
            }
            Event::Key(_) | Event::Text(_) | Event::Compose(_) => self.keys(ui, ev, cx),
            _ => {}
        }
    }
    pub fn close_floating(&mut self, ui: &mut Ui) {
        if self.popup.take().is_some() || ui.mem.popup_open() {
            ui.mem.close_popups();
        }
    }
    /// The small square at the end of the selection.
    fn handle(&self, g: &Geo) -> Option<Rect> {
        let sel = self.sel();
        if sel.ranges.len() != 1 || self.edit.is_some() || self.object.is_some() {
            return None;
        }
        let r = g.rect(self.sheet(), sel.last());
        let (x, y) = (if g.rtl { r.x } else { r.right() }, r.bottom());
        Some(rect(x - 4., y - 4., 7., 7.))
            .filter(|h| g.cells().inset(-4., -4.).contains(h.center()))
    }
    /// The filter button inside a heading cell.
    fn button_in(&self, g: &Geo, at: Cell) -> Rect {
        let r = g.rect(self.sheet(), at.into());
        let d = 18_f32.min(r.h);
        rect(
            if g.rtl { r.x + 2. } else { r.right() - d - 2. },
            r.bottom() - d - (r.h - d).min(4.) / 2.,
            d,
            d,
        )
    }
    fn is_filter_head(&self, at: Cell) -> bool {
        self.sheet()
            .filter
            .as_ref()
            .is_some_and(|f| f.range.r1 == at.r && at.c >= f.range.c1 && at.c <= f.range.c2)
    }
    fn is_tick(&self, at: Cell) -> bool {
        self.sheet().check_at(at.r, at.c).is_some_and(is_tick_box)
            && matches!(self.sheet().value(at.r, at.c), Value::Bool(_))
    }
    /// The list button beside the active cell.
    fn list_button(&self, g: &Geo) -> Option<Rect> {
        let at = self.at();
        let k = self.sheet().check_at(at.r, at.c)?;
        if k.kind != CheckKind::List || !k.dropdown || is_tick_box(k) || self.edit.is_some() {
            return None;
        }
        let r = g.rect(self.sheet(), self.sheet().block(at.r, at.c));
        let h = r.h.clamp(18., 26.);
        Some(rect(
            if g.rtl { r.x - 21. } else { r.right() + 1. },
            r.bottom() - h,
            20.,
            h,
        ))
    }
    fn on_border(&self, g: &Geo, p: Point) -> bool {
        let sel = self.sel();
        if sel.ranges.len() != 1 || self.edit.is_some() || self.object.is_some() {
            return false;
        }
        let r = g.rect(self.sheet(), sel.last());
        g.cells().contains(p)
            && r.inset(-3., -3.).contains(p)
            && !r.inset(3., 3.).contains(p)
            && r.w > 14.
            && r.h > 14.
    }
    fn hover(&mut self, ui: &mut Ui) {
        let (p, g) = (ui.pos(), self.geo());
        if !ui.over(self.area) || self.drag != Drag::None {
            return;
        }
        let s = self.sheet();
        let c = if self.object_at(&g, p).is_some() {
            self.object_cursor(&g, p)
        } else if let Some((rows, _)) = g.edge(s, p, 4.) {
            if rows {
                Cursor::SizeNS
            } else {
                Cursor::SizeWE
            }
        } else if self.list_button(&g).is_some_and(|r| r.contains(p)) {
            Cursor::Hand
        } else {
            match g.hit(s, p) {
                Place::Cell(_)
                    if self
                        .handle(&g)
                        .is_some_and(|h| h.inset(-3., -3.).contains(p)) =>
                {
                    Cursor::Cross
                }
                Place::Cell(at)
                    if self.is_tick(at)
                        || (self.is_filter_head(at) && self.button_in(&g, at).contains(p)) =>
                {
                    Cursor::Hand
                }
                Place::Cell(at) if ui.mods().ctrl && s.links.get(&at).is_some() => Cursor::Hand,
                Place::Cell(_) if self.on_border(&g, p) => Cursor::Move,
                Place::Cell(_) if self.edit_rect(ui).is_some_and(|r| r.contains(p)) => Cursor::Text,
                _ => Cursor::Arrow,
            }
        };
        ui.cursor(c);
    }
    fn press(&mut self, ui: &mut Ui, button: Button, clicks: u8, touch: bool, cx: &mut Cx) {
        let (p, m, g) = (ui.pos(), ui.mods(), self.geo());
        self.close_floating(ui);
        if let Some(r) = self
            .edit_rect(ui)
            .filter(|r| r.contains(p) && button == Button::Left)
        {
            return self.press_text(ui, r, clicks);
        }
        let s = self.sheet().clone();
        let place = g.hit(&s, p);
        if self.edit.is_some() && button == Button::Left {
            if let Place::Cell(at) = place {
                if self.point_at(s.block(at.r, at.c).start(), m.shift) {
                    self.drag = Drag::Point;
                    return;
                }
            }
        }
        if !self.close_edit_for_command(cx) {
            return;
        }
        if button == Button::Middle {
            return;
        }
        if let Some((id, handle)) = self.object_at(&g, p) {
            return self.press_object(ui, &g, id, handle, button, clicks);
        }
        self.object = None;
        if button == Button::Right {
            let menu = match place {
                Place::Corner => {
                    self.run("selectall", "", cx);
                    Menu::Cells
                }
                Place::Col(c) => {
                    if !self
                        .sel()
                        .ranges
                        .iter()
                        .any(|g| g.whole_cols() && g.has(0, c))
                    {
                        self.select_range(range(0, c, MAX_ROWS - 1, c));
                    }
                    Menu::Cols
                }
                Place::Row(r) => {
                    if !self
                        .sel()
                        .ranges
                        .iter()
                        .any(|g| g.whole_rows() && g.has(r, 0))
                    {
                        self.select_range(range(r, 0, r, MAX_COLS - 1));
                    }
                    Menu::Rows
                }
                Place::Cell(at) => {
                    if !self.sel().has(at.r, at.c) {
                        self.select(at);
                    }
                    Menu::Cells
                }
            };
            return self.open_menu(ui, menu);
        }
        if let Some((rows, line)) = g.edge(&s, p, if touch { 12. } else { 4. }) {
            if clicks == 2 {
                let lines = self.lines_with(rows, line);
                self.fit(rows, &lines);
            } else {
                let size = if rows {
                    s.heights.get(line)
                } else {
                    s.widths.get(line)
                };
                self.drag = Drag::Size { rows, line, size };
            }
            return;
        }
        if self.list_button(&g).is_some_and(|r| r.contains(p)) {
            return self.open_list(ui);
        }
        match place {
            Place::Corner => {
                self.run("selectall", "", cx);
            }
            Place::Col(c) => {
                let g = range(0, c, MAX_ROWS - 1, c);
                if m.shift {
                    let a = self.sel().anchor.c;
                    let at = self.at();
                    self.extend_lines(range(0, a.min(c), MAX_ROWS - 1, a.max(c)), at);
                } else if m.ctrl {
                    self.add_range(g, g.start());
                } else {
                    self.select_range(g);
                }
                self.drag = Drag::Cols;
            }
            Place::Row(r) => {
                let g = range(r, 0, r, MAX_COLS - 1);
                if m.shift {
                    let a = self.sel().anchor.r;
                    let at = self.at();
                    self.extend_lines(range(a.min(r), 0, a.max(r), MAX_COLS - 1), at);
                } else if m.ctrl {
                    self.add_range(g, g.start());
                } else {
                    self.select_range(g);
                }
                self.drag = Drag::Rows;
            }
            Place::Cell(at) => {
                if self
                    .handle(&g)
                    .is_some_and(|h| h.inset(-4., -4.).contains(p))
                {
                    if clicks == 2 {
                        self.fill_beside();
                    } else {
                        self.drag = Drag::Fill(self.sel().last());
                    }
                    return;
                }
                if touch {
                    // A finger scrolls. A tap selects when it lifts.
                    self.drag = Drag::Pan {
                        from: p,
                        moved: false,
                    };
                    return;
                }
                if self.is_filter_head(at) && self.button_in(&g, at).contains(p) {
                    self.select(at);
                    return self.open_filter(ui, at.c, self.button_in(&g, at));
                }
                if self.on_border(&g, p) && !m.shift {
                    self.drag = Drag::Move {
                        grab: at,
                        to: self.sel().last(),
                    };
                    return;
                }
                if m.ctrl && s.links.get(&at).is_some() {
                    return self.follow(at, cx);
                }
                if clicks == 2 && !m.shift && !m.ctrl {
                    if let Some(p) = &s.pivot {
                        if p.sheet != s.id {
                            self.run("pivot", "", cx);
                            return;
                        }
                    }
                    return self.begin(None, false);
                }
                if self.is_tick(at) && self.at() == at {
                    self.toggle_ticks(cx);
                    return;
                }
                if m.shift {
                    self.extend(at);
                } else if m.ctrl {
                    let g = s.block(at.r, at.c);
                    self.add_range(g, g.start());
                } else {
                    self.select(at);
                }
                self.drag = Drag::Cells;
            }
        }
    }
    fn extend_lines(&mut self, g: Range, at: Cell) {
        let v = self.view();
        if let Some(l) = v.sel.ranges.last_mut() {
            *l = g;
        }
        if !g.has(at.r, at.c) {
            v.sel.at = g.start();
        }
        v.sel.head = g.end();
    }
    /// The selected lines when `line` is one of them, else only that line.
    pub fn lines_with(&self, rows: bool, line: u32) -> Vec<Range> {
        let whole: Vec<Range> = self
            .sel()
            .ranges
            .into_iter()
            .filter(|g| if rows { g.whole_rows() } else { g.whole_cols() })
            .collect();
        if whole
            .iter()
            .any(|g| if rows { g.has(line, 0) } else { g.has(0, line) })
        {
            return whole;
        }
        vec![if rows {
            range(line, 0, line, MAX_COLS - 1)
        } else {
            range(0, line, MAX_ROWS - 1, line)
        }]
    }
    fn drag_to(&mut self, ui: &mut Ui, _cx: &mut Cx) {
        let p = ui.pos();
        let before = self.geo();
        let c = before.cells();
        // Past an edge the sheet keeps moving while the button is held.
        let past = |a: f32, lo: f32, hi: f32| {
            if a < lo {
                a - lo
            } else if a > hi {
                a - hi
            } else {
                0.
            }
        };
        let auto = matches!(
            self.drag,
            Drag::Cells | Drag::Cols | Drag::Rows | Drag::Fill(_) | Drag::Move { .. } | Drag::Point
        );
        if auto {
            let (dx, dy) = (past(p.x, c.x, c.right()), past(p.y, c.y, c.bottom()));
            let (dx, dy) = (
                if self.drag == Drag::Rows { 0. } else { dx },
                if self.drag == Drag::Cols { 0. } else { dy },
            );
            if dx != 0. || dy != 0. {
                let speed = |d: f32| (d * 0.6).clamp(-60., 60.) as f64;
                let dx = if before.rtl { -dx } else { dx };
                self.scroll_by(speed(dx), speed(dy));
                ui.wake(30);
            }
        }
        let g = self.geo();
        let s = self.sheet().clone();
        let near = pt(
            p.x.clamp(c.x + 1., (c.right() - 1.).max(c.x + 1.)),
            p.y.clamp(c.y + 1., (c.bottom() - 1.).max(c.y + 1.)),
        );
        let at = cell(g.row_at(&s, near.y), g.col_at(&s, near.x));
        match self.drag.clone() {
            Drag::None => {}
            Drag::Cells => self.extend(at),
            Drag::Cols => {
                let (a, act) = (self.sel().anchor.c, self.at());
                self.extend_lines(range(0, a.min(at.c), MAX_ROWS - 1, a.max(at.c)), act);
            }
            Drag::Rows => {
                let (a, act) = (self.sel().anchor.r, self.at());
                self.extend_lines(range(a.min(at.r), 0, a.max(at.r), MAX_COLS - 1), act);
            }
            Drag::Size { rows, line, .. } => {
                let r = g.rect(
                    &s,
                    if rows {
                        range(line, 0, line, 0)
                    } else {
                        range(0, line, 0, line)
                    },
                );
                let px = if rows {
                    p.y - r.y
                } else if g.rtl {
                    r.right() - p.x
                } else {
                    p.x - r.x
                };
                self.drag = Drag::Size {
                    rows,
                    line,
                    size: (px / g.z).round().clamp(0., 1600.),
                };
                ui.cursor(if rows { Cursor::SizeNS } else { Cursor::SizeWE });
            }
            Drag::Fill(_) => {
                let src = self.sel().last();
                let away = |v: u32, a: u32, b: u32| {
                    if v < a {
                        (a - v) as i64
                    } else {
                        v as i64 - b.min(v) as i64
                    }
                };
                let (dr, dc) = (away(at.r, src.r1, src.r2), away(at.c, src.c1, src.c2));
                let mut to = src;
                if dr * 2 >= dc && dr > 0 {
                    (to.r1, to.r2) = (src.r1.min(at.r), src.r2.max(at.r));
                } else if dc > 0 {
                    (to.c1, to.c2) = (src.c1.min(at.c), src.c2.max(at.c));
                } else if src.has(at.r, at.c) && at.r < src.r2 && src.rows() > 1 {
                    // Dragging back into the block clears the cells left behind.
                    to.r2 = at.r;
                } else if src.has(at.r, at.c) && at.c < src.c2 && src.cols() > 1 {
                    to.c2 = at.c;
                }
                self.drag = Drag::Fill(to);
                ui.cursor(Cursor::Cross);
            }
            Drag::Move { grab, .. } => {
                let src = self.sel().last();
                let shift = |v: u32, a: u32, b: u32, from: u32, max: u32| {
                    (v as i64 - from as i64).clamp(-(a as i64), (max - 1 - b) as i64)
                };
                let dr = if src.whole_cols() {
                    0
                } else {
                    shift(at.r, src.r1, src.r2, grab.r, MAX_ROWS)
                };
                let dc = if src.whole_rows() {
                    0
                } else {
                    shift(at.c, src.c1, src.c2, grab.c, MAX_COLS)
                };
                let mv = |v: u32, d: i64| (v as i64 + d) as u32;
                self.drag = Drag::Move {
                    grab,
                    to: range(
                        mv(src.r1, dr),
                        mv(src.c1, dc),
                        mv(src.r2, dr),
                        mv(src.c2, dc),
                    ),
                };
                ui.cursor(Cursor::Move);
            }
            Drag::Point => {
                self.point_at(at, true);
            }
            Drag::Text => self.drag_text(ui),
            Drag::Pan { from, moved } => {
                let (dx, dy) = (p.x - from.x, p.y - from.y);
                if moved || dx.hypot(dy) > 8. {
                    let z = g.z as f64;
                    self.scroll_by(if g.rtl { dx } else { -dx } as f64 / z, -dy as f64 / z);
                    self.drag = Drag::Pan {
                        from: p,
                        moved: true,
                    };
                }
            }
            Drag::Object { .. } => self.drag_object(ui),
        }
    }
    fn release(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let copy = ui.mods().ctrl;
        match std::mem::take(&mut self.drag) {
            Drag::Size { rows, line, size } => {
                let s = self.sheet();
                let was = if rows {
                    s.heights.get(line)
                } else {
                    s.widths.get(line)
                };
                if size != was {
                    let lines = self.lines_with(rows, line);
                    self.change(|b, i| {
                        for g in lines {
                            let (a, z) = if rows { (g.r1, g.r2) } else { (g.c1, g.c2) };
                            if size < 3. {
                                b.hide(i, rows, a, z, true);
                            } else {
                                b.resize(i, rows, a..=z, size.max(6.), true);
                            }
                        }
                    });
                    if !rows {
                        self.refit_wrapped();
                    }
                }
            }
            Drag::Fill(to) => {
                let src = self.sel().last();
                if to != src {
                    if src.covers(&to) {
                        let gone = if to.r2 < src.r2 {
                            range(to.r2 + 1, src.c1, src.r2, src.c2)
                        } else {
                            range(src.r1, to.c2 + 1, src.r2, src.c2)
                        };
                        self.change(|b, i| b.clear(i, &[gone], Clear::Values));
                    } else {
                        self.change(|b, i| b.fill(i, src, to, copy));
                    }
                    self.select_range(to);
                }
            }
            Drag::Move { to, .. } => {
                let src = self.sel().last();
                if to != src {
                    self.move_cells(src, to, copy, cx);
                }
            }
            Drag::Pan { moved: false, .. } => {
                let g = self.geo();
                if let Place::Cell(at) = g.hit(self.sheet(), ui.pos()) {
                    if self.is_filter_head(at)
                        && self.button_in(&g, at).inset(-6., -6.).contains(ui.pos())
                    {
                        self.select(at);
                        self.open_filter(ui, at.c, self.button_in(&g, at));
                    } else if self.at() == at && self.is_tick(at) {
                        self.toggle_ticks(cx);
                    } else if self.at() == at && self.sel().last() == self.sheet().block(at.r, at.c)
                    {
                        self.begin(None, false);
                    } else {
                        self.select(at);
                    }
                }
            }
            Drag::Object { id, start, now, .. } if start != now => self.drop_object(id, now),
            Drag::Cells | Drag::Cols | Drag::Rows if self.brush.is_some() => {
                self.paint_format(cx);
            }
            _ => {}
        }
        self.doc.seal();
    }
    /// Fills down as far as the column beside the selection goes.
    fn fill_beside(&mut self) {
        let src = self.sel().last();
        let s = self.sheet();
        let full = |r: u32, c: u32| !s.value(r, c).is_empty();
        let side = [src.c1.checked_sub(1), Some(src.c2 + 1)]
            .into_iter()
            .flatten()
            .find(|c| *c < MAX_COLS && full(src.r2 + 1, *c));
        let Some(c) = side else { return };
        let last = s.extent().0;
        let mut r = src.r2 + 1;
        while r + 1 < last && full(r + 1, c) {
            r += 1;
        }
        let to = Range { r2: r, ..src };
        self.change(|b, i| b.fill(i, src, to, false));
        self.select_range(to);
    }

    fn keys(&mut self, ui: &mut Ui, ev: Event, cx: &mut Cx) {
        if self.edit.is_some() {
            if !self.edit_key(ui, &ev, cx) {
                ui.give_back(ev);
            }
            return;
        }
        let m = ui.mods();
        match &ev {
            Event::Text(t) if !m.ctrl || m.alt => {
                if t.chars().any(|c| !c.is_control()) && self.object.is_none() {
                    if t == " " && self.is_tick(self.at()) {
                        return self.toggle_ticks(cx);
                    }
                    self.begin(Some(""), true);
                    self.edit_key(ui, &ev, cx);
                }
            }
            Event::Compose(t) if !t.is_empty() && self.object.is_none() => {
                self.begin(Some(""), true);
                self.edit_key(ui, &ev, cx);
            }
            Event::Key(k) => {
                if self.object.is_some() && self.object_key(*k, m) {
                    return;
                }
                if !self.key(ui, *k, m, cx) {
                    ui.give_back(ev);
                }
            }
            _ => {}
        }
    }
    fn key(&mut self, ui: &mut Ui, k: u16, m: Mods, cx: &mut Cx) -> bool {
        let sel = self.sel();
        let from = if m.shift { sel.head } else { sel.at };
        // The left arrow moves towards the end on right-to-left sheets.
        let end = if self.sheet().rtl { -1 } else { 1 };
        let arrow = |dr: i32, dc: i32| {
            if m.ctrl {
                self.jump(from, dr, dc)
            } else {
                self.step(from, dr, dc)
            }
        };
        let page = {
            let g = self.geo();
            let c = g.cells();
            (self
                .sheet()
                .heights
                .at(g.y + g.fy + ((c.h - g.frozen().1) / g.z) as f64) as i64
                - self.sheet().heights.at(g.y + g.fy) as i64
                - 1)
            .max(1)
        };
        match k {
            key::DOWN if m.alt => self.open_list(ui),
            _ if m.alt => return false,
            key::LEFT => self.go(arrow(0, -end), m.shift),
            key::RIGHT => self.go(arrow(0, end), m.shift),
            key::UP => self.go(arrow(-1, 0), m.shift),
            key::DOWN => self.go(arrow(1, 0), m.shift),
            key::HOME => {
                let f = self.sheet().freeze;
                self.go(if m.ctrl { f } else { cell(from.r, 0) }, m.shift)
            }
            key::END => {
                let (r, c) = self.sheet().extent();
                self.go(
                    cell(if m.ctrl { r.max(1) - 1 } else { from.r }, c.max(1) - 1),
                    m.shift,
                )
            }
            key::PGUP | key::PGDN if m.ctrl => self.next_sheet(k == key::PGDN),
            key::PGUP | key::PGDN => {
                let d = if k == key::PGUP { -page } else { page };
                let r = (from.r as i64 + d).clamp(0, MAX_ROWS as i64 - 1) as u32;
                self.scroll_by(0., d as f64 * self.sheet().heights.default as f64);
                self.go(cell(r, from.c), m.shift)
            }
            key::ENTER if m.ctrl => return false,
            key::ENTER => {
                if self.copied.as_ref().is_some_and(|c| c.cut) {
                    self.run("paste", "", cx);
                } else {
                    self.advance_from(true, m.shift)
                }
            }
            key::TAB if !m.ctrl => self.advance_from(false, m.shift),
            key::F2 => self.begin(None, false),
            key::BACK => self.begin(Some(""), true),
            key::ESC => {
                if self.copied.take().is_none() && self.brush.take().is_none() {
                    self.object = None;
                }
                self.brush = None;
            }
            key::SPACE if m.ctrl && m.shift => {
                self.run("selectall", "", cx);
            }
            key::SPACE if m.ctrl => {
                self.select_range(range(0, sel.last().c1, MAX_ROWS - 1, sel.last().c2))
            }
            key::SPACE if m.shift => {
                self.select_range(range(sel.last().r1, 0, sel.last().r2, MAX_COLS - 1))
            }
            key::APPS => self.open_menu(ui, Menu::Cells),
            key::F10 if m.shift => self.open_menu(ui, Menu::Cells),
            _ => return false,
        }
        if m.shift && k == key::SPACE {
            // The character half of this press must not start typing.
            ui.ev = Event::None;
        }
        true
    }
    pub fn next_sheet(&mut self, fwd: bool) {
        let n = self.book().sheets.len();
        let mut i = self.i();
        for _ in 0..n {
            i = if fwd {
                (i + 1).min(n - 1)
            } else {
                i.saturating_sub(1)
            };
            if !self.book().sheets[i].hidden {
                return self.go_sheet(i);
            }
        }
    }

    fn paint(&mut self, ui: &mut Ui, id: Id) {
        self.rules();
        let (t, p) = (ui.t, ui.p);
        // The preview of a resize is drawn with the new size.
        let mut s = self.sheet().clone();
        if let Drag::Size { rows, line, size } = self.drag {
            let x = Arc::make_mut(&mut s);
            Arc::make_mut(if rows { &mut x.heights } else { &mut x.widths })
                .edit([line], |_, z| z.size = size.max(1.));
        }
        let g = Geo::new(
            &s,
            self.area,
            {
                let v = self.view();
                (v.x, v.y)
            },
            self.zoom(),
        );
        let paper = if t.dark { t.desk } else { Color::WHITE };
        let cells = g.cells();
        p.fill(self.area, paper);
        let i = self.i();
        let rules = &self.rules.as_ref().expect("built above").2;
        let skip = self.edit.as_ref().filter(|e| e.sheet == s.id).map(|e| e.at);
        let resized;
        let book = if matches!(self.drag, Drag::Size { .. }) {
            let mut b = self.doc.book.clone();
            b.sheets[i] = s.clone();
            resized = b;
            &resized
        } else {
            &self.doc.book
        };
        let paint = Paint {
            p,
            b: book,
            i,
            rules,
            t: &t,
            z: g.z,
            arabic: ui.ar,
            texts: &self.texts,
            grid: s.grid,
            formulas: self.formulas,
            skip,
            paper,
        };
        let panes = g.panes(&s);
        for q in &panes {
            paint.cells(q.cells, q.clip, &|r| g.rect_in(&s, r, q.part));
        }
        let sel = self.sel();
        let focus = ui.focused(id) || self.edit.is_some() || !ui.mem.overlay_open();
        for q in &panes {
            p.push_clip(q.clip);
            let near = q.clip.inset(-8., -8.);
            let place = |r: Range| g.rect_in(&s, r, q.part).intersect(&near);
            self.marks(ui, &s, &g, q.cells, &|r| g.rect_in(&s, r, q.part));
            if self.object.is_none() {
                let one = sel.ranges.len() == 1;
                for r in &sel.ranges {
                    let single = one && *r == s.block(sel.at.r, sel.at.c);
                    let b = place(*r);
                    if b.w <= 0. || b.h <= 0. {
                        continue;
                    }
                    if !single {
                        // The active cell stays clear inside the tint.
                        let a = place(s.block(sel.at.r, sel.at.c));
                        let tint = t.accent.alpha(0.12);
                        if r.has(sel.at.r, sel.at.c) && a.w > 0. && a.h > 0. {
                            for part in [
                                rect(b.x, b.y, b.w, a.y - b.y),
                                rect(b.x, a.bottom(), b.w, b.bottom() - a.bottom()),
                                rect(b.x, a.y, a.x - b.x, a.h),
                                rect(a.right(), a.y, b.right() - a.right(), a.h),
                            ] {
                                if part.w > 0. && part.h > 0. {
                                    p.fill(part, tint);
                                }
                            }
                        } else {
                            p.fill(b, tint);
                        }
                    }
                    if one && self.edit.is_none() {
                        p.stroke(
                            rect(
                                p.snap(b.x) - 1.,
                                p.snap(b.y) - 1.,
                                p.snap(b.w) + 1.,
                                p.snap(b.h) + 1.,
                            )
                            .inset(0.5, 0.5),
                            if focus { t.accent } else { t.ink3 },
                            2.,
                        );
                        // Keeps the frame visible on a fill of its own colour.
                        p.stroke(
                            rect(
                                p.snap(b.x) + 1.,
                                p.snap(b.y) + 1.,
                                p.snap(b.w) - 3.,
                                p.snap(b.h) - 3.,
                            )
                            .inset(0.5, 0.5),
                            paper.alpha(0.85),
                            1.,
                        );
                    }
                }
                if !one {
                    let a = place(s.block(sel.at.r, sel.at.c));
                    p.stroke(a.inset(0.5, 0.5), t.accent, 1.5);
                }
            }
            let dashed = |r: Range, c: Color, w: f32| {
                let b = place(r);
                if b.w > 0. && b.h > 0. {
                    p.round_dash(b.inset(0., 0.), 0., c, w, Dash::Dash);
                }
            };
            if let Some(c) = self.copied.as_ref().filter(|c| c.sheet == s.id) {
                dashed(c.range, t.accent, 2.);
            }
            match &self.drag {
                Drag::Fill(to) | Drag::Move { to, .. } => {
                    p.fill(place(*to), t.accent.alpha(0.08));
                    dashed(*to, t.accent, 1.5);
                }
                _ => {}
            }
            if let Some(e) = &self.edit {
                for (k, (_, sheet, r)) in e.refs(&self.doc.book).into_iter().enumerate() {
                    if sheet == s.id {
                        let c = cell::ref_color(k, t.dark);
                        let b = place(r);
                        if b.w > 0. && b.h > 0. {
                            p.fill(b, c.alpha(0.1));
                            p.stroke(b.inset(0.5, 0.5), c, 1.5);
                        }
                    }
                }
            }
            p.pop_clip();
        }
        // Frozen lines end in a stronger rule.
        let (fw, fh) = g.frozen();
        if g.freeze.c > 0 {
            p.fill(
                g.flip(g.hw + fw - 1., 2., self.area.y, self.area.h),
                t.line_strong,
            );
        }
        if g.freeze.r > 0 {
            p.fill(
                rect(self.area.x, cells.y + fh - 1., self.area.w, 2.),
                t.line_strong,
            );
        }
        p.push_clip(cells);
        self.paint_objects(ui, &g);
        p.pop_clip();
        if s.headings {
            self.headings(ui, &s, &g, &panes, &sel);
        }
        p.push_clip(cells.inset(-1., -1.));
        if let Some(h) = self.handle(&g).filter(|_| self.drag == Drag::None) {
            p.fill(h.inset(-1., -1.), paper);
            p.fill(h, t.accent);
        }
        if let Some(r) = self.list_button(&g) {
            p.round(r, 4., t.raised);
            p.round_stroke(r, 4., t.line_strong, 1.);
            p.icon("chevD", r, 14., t.ink2);
        }
        p.pop_clip();
        if let Drag::Size { rows, line, size } = &self.drag {
            let r = g.rect(
                &s,
                if *rows {
                    range(*line, 0, *line, 0)
                } else {
                    range(0, *line, 0, *line)
                },
            );
            if *rows {
                p.fill(
                    rect(self.area.x, r.bottom() - 1., self.area.w, 2.),
                    t.accent,
                );
            } else {
                p.fill(
                    rect(
                        if g.rtl { r.x } else { r.right() - 2. },
                        self.area.y,
                        2.,
                        self.area.h,
                    ),
                    t.accent,
                );
            }
            let text = digits(*size as i32, ui.ar);
            let at = ui.pos();
            let b = rect(
                at.x + 12.,
                at.y + 14.,
                ui.measure(&text, 12., 500) + 16.,
                24.,
            );
            p.round(b, 6., t.ink);
            ui.label(b, &text, 12., 500, t.paper, Align::Center);
        }
    }
    /// Small signs in cells: notes, filter buttons, tick boxes and sparklines.
    fn marks(&self, ui: &Ui, s: &Sheet, g: &Geo, cells: Range, place: &dyn Fn(Range) -> Rect) {
        let (p, t) = (ui.p, ui.t);
        for (at, _) in s
            .notes
            .range(cell(cells.r1, 0)..=cell(cells.r2, MAX_COLS))
            .filter(|x| cells.has(x.0.r, x.0.c))
        {
            let r = place(s.block(at.r, at.c));
            let (x, d) = if g.rtl {
                (r.x, 7.)
            } else {
                (r.right() - 1., -7.)
            };
            p.path(
                &format!("M{} {} L{} {} L{} {} Z", x, r.y, x + d, r.y, x, r.y + 7.),
                Some(rgb(0xD6452B)),
                None,
            );
        }
        for k in s.sparks.iter().filter(|k| cells.has(k.at.r, k.at.c)) {
            let r = place(s.block(k.at.r, k.at.c)).inset(4. * g.z.min(1.), 3. * g.z.min(1.));
            spark(p, &self.doc.book, s, k, r, &t);
        }
        if let Some(f) = s
            .filter
            .as_ref()
            .filter(|f| f.range.r1 >= cells.r1 && f.range.r1 <= cells.r2)
        {
            for c in f.range.c1.max(cells.c1)..=f.range.c2.min(cells.c2) {
                if s.widths.get(c) < 12. {
                    continue;
                }
                let r = self.button_in(g, cell(f.range.r1, c));
                let on = f.cols.contains_key(&c);
                p.round(r, 4., if on { t.accent } else { t.raised });
                p.round_stroke(r, 4., if on { t.accent } else { t.line_strong }, 1.);
                p.icon(
                    if on { "filter" } else { "chevD" },
                    r,
                    12.,
                    if on { t.accent_ink } else { t.ink2 },
                );
            }
        }
    }
    fn headings(&self, ui: &mut Ui, s: &Sheet, g: &Geo, panes: &[Pane], sel: &Sel) {
        let (p, t, a) = (ui.p, ui.t, self.area);
        p.fill(rect(a.x, a.y, a.w, g.hh), t.paper2);
        p.fill(g.flip(0., g.hw, a.y, a.h), t.paper2);
        let hide = self.object.is_some();
        let mut done = (vec![], vec![]);
        for q in panes {
            if !done.0.contains(&q.part.1) {
                done.0.push(q.part.1);
                p.push_clip(rect(q.clip.x, a.y, q.clip.w, g.hh));
                for c in q.cells.c1..=q.cells.c2 {
                    let w = s.widths.get(c);
                    let r = g.rect_in(s, range(q.cells.r1, c, q.cells.r1, c), q.part);
                    let r = rect(r.x, a.y, r.w, g.hh);
                    if w == 0. {
                        continue;
                    }
                    let on = !hide && sel.ranges.iter().any(|g| c >= g.c1 && c <= g.c2);
                    let full = on && sel.ranges.iter().any(|g| g.whole_cols() && g.has(0, c));
                    if on {
                        p.fill(r, if full { t.accent } else { t.accent_soft });
                    }
                    p.fill(
                        rect(
                            if g.rtl {
                                p.snap(r.x)
                            } else {
                                p.snap(r.right()) - p.px()
                            },
                            r.y,
                            p.px(),
                            r.h,
                        ),
                        t.line_strong,
                    );
                    // A double line shows that columns are hidden beyond this one.
                    if s.widths.hidden(c + 1) {
                        p.fill(
                            rect(
                                if g.rtl { r.x } else { r.right() - 3. },
                                r.y + 5.,
                                3.,
                                r.h - 10.,
                            ),
                            t.accent_line,
                        );
                    }
                    if r.w > 8. {
                        ui.label(
                            r,
                            &col_name(c),
                            12.,
                            if on { 600 } else { 400 },
                            if full {
                                t.accent_ink
                            } else if on {
                                t.accent
                            } else {
                                t.ink2
                            },
                            Align::Center,
                        );
                    }
                }
                p.pop_clip();
            }
            if !done.1.contains(&q.part.0) {
                done.1.push(q.part.0);
                let col = g.flip(0., g.hw, q.clip.y, q.clip.h);
                p.push_clip(col);
                for n in q.cells.r1..=q.cells.r2 {
                    let h = s.heights.get(n);
                    if h == 0. {
                        continue;
                    }
                    let r = g.rect_in(s, range(n, q.cells.c1, n, q.cells.c1), q.part);
                    let r = rect(col.x, r.y, g.hw, r.h);
                    let on = !hide && sel.ranges.iter().any(|g| n >= g.r1 && n <= g.r2);
                    let full = on && sel.ranges.iter().any(|g| g.whole_rows() && g.has(n, 0));
                    if on {
                        p.fill(r, if full { t.accent } else { t.accent_soft });
                    }
                    p.fill(
                        rect(r.x, p.snap(r.bottom()) - p.px(), r.w, p.px()),
                        t.line_strong,
                    );
                    if s.heights.hidden(n + 1) {
                        p.fill(
                            rect(r.x + 8., r.bottom() - 3., r.w - 16., 3.),
                            t.accent_line,
                        );
                    }
                    if r.h > 8. {
                        ui.label(
                            r,
                            &(n + 1).to_string(),
                            12.,
                            if on { 600 } else { 400 },
                            if full {
                                t.accent_ink
                            } else if on {
                                t.accent
                            } else {
                                t.ink2
                            },
                            Align::Center,
                        );
                    }
                }
                p.pop_clip();
            }
        }
        p.fill(g.flip(0., g.hw, a.y, g.hh), t.paper2);
        p.fill(rect(a.x, a.y + g.hh - p.px(), a.w, p.px()), t.line_strong);
        p.fill(g.flip(g.hw - p.px(), p.px(), a.y, a.h), t.line_strong);
    }
    /// A card with the note, link or error of the cell under the pointer.
    fn hints(&mut self, ui: &mut Ui) {
        let p = ui.pos();
        if self.drag != Drag::None
            || self.edit.is_some()
            || !self.area.contains(p)
            || ui.mem.overlay_open()
        {
            return;
        }
        let g = self.geo();
        let (s, b) = (self.sheet().clone(), self.book());
        let Place::Cell(at) = g.hit(&s, p) else {
            return;
        };
        if self.object_at(&g, p).is_some() {
            return;
        }
        let mut lines: Vec<(String, bool)> = vec![];
        if let Some(n) = s.notes.get(&at) {
            if !n.author.is_empty() {
                lines.push((n.author.to_string(), true));
            }
            lines.push((n.text.chars().take(600).collect(), false));
        }
        if let Some(l) = s.links.get(&at) {
            lines.push((
                if l.tip.is_empty() {
                    l.url.to_string()
                } else {
                    l.tip.to_string()
                },
                false,
            ));
            lines.push((
                ui.tr("Ctrl+click to open", "اضغط Ctrl مع النقر للفتح")
                    .into(),
                true,
            ));
        }
        if let Value::Err(e) = s.value(at.r, at.c) {
            lines.push((e.explain(ui.ar).into(), false));
        }
        if let Some(k) = s
            .check_at(at.r, at.c)
            .filter(|k| at == self.at() && !(k.prompt.is_empty() && k.prompt_title.is_empty()))
        {
            lines.push((k.prompt_title.clone(), true));
            lines.push((k.prompt.clone(), false));
        }
        lines.retain(|l| !l.0.is_empty());
        let _ = b;
        if lines.is_empty() {
            return;
        }
        let w = 240.;
        let lay: Vec<_> = lines
            .iter()
            .map(|(t, quiet)| {
                let rtl = warraq_ui::text::first_strong(t).unwrap_or(ui.ar);
                (
                    ui.layout(
                        t,
                        &warraq_ui::text::Style::ui(
                            if *quiet { 11.5 } else { 13. },
                            if *quiet { 500 } else { 400 },
                        ),
                        &warraq_ui::text::Para {
                            width: w - 24.,
                            wrap: true,
                            rtl,
                            ..Default::default()
                        },
                    ),
                    *quiet,
                )
            })
            .collect();
        let h = lay.iter().map(|l| l.0.height + 4.).sum::<f32>() + 16.;
        let c = g.rect(&s, s.block(at.r, at.c));
        let x = if g.rtl { c.x - w - 4. } else { c.right() + 4. };
        let x = if x < self.area.x || x + w > self.area.right() {
            (if g.rtl { c.right() + 4. } else { c.x - w - 4. })
                .clamp(self.area.x, (self.area.right() - w).max(self.area.x))
        } else {
            x
        };
        let r = rect(x, c.y.min(self.area.bottom() - h).max(self.area.y), w, h);
        ui.float(5, r, |ui| {
            ui.p.shadow(r, 8., 12., Color::BLACK.alpha(0.2));
            ui.p.round(r, 8., ui.t.raised);
            ui.p.round_stroke(r, 8., ui.t.line, 1.);
            let mut y = r.y + 8.;
            for (l, quiet) in &lay {
                ui.p.text(
                    l,
                    pt(r.x + 12., y),
                    if *quiet { ui.t.ink3 } else { ui.t.ink },
                );
                y += l.height + 4.;
            }
        });
    }
    /// The values the active cell may hold, or those already in its column.
    pub fn list_values(&self) -> Vec<String> {
        let at = self.at();
        let s = self.sheet();
        if let Some(k) = s.check_at(at.r, at.c).filter(|k| k.kind == CheckKind::List) {
            return cf::list_items(self.book(), self.i(), k, at.r, at.c);
        }
        let mut out: Vec<String> = vec![];
        s.each_value(
            range(at.r.saturating_sub(2000), at.c, at.r + 2000, at.c),
            |r, _, v| {
                if let Value::Text(t) = v {
                    if r != at.r && !out.iter().any(|x| **x == **t) {
                        out.push(t.to_string());
                    }
                }
                out.len() < 60
            },
        );
        out.sort();
        out
    }
    fn open_list(&mut self, ui: &mut Ui) {
        if self.list_values().is_empty() {
            return;
        }
        let g = self.geo();
        let at = self.at();
        let r = g.rect(self.sheet(), self.sheet().block(at.r, at.c));
        self.menu = Some(Menu::List);
        let id = ui.id("grid-menu");
        ui.open_popup(id, r);
    }
    pub fn open_menu(&mut self, ui: &mut Ui, m: Menu) {
        self.menu = Some(m);
        let id = ui.id("grid-menu");
        ui.open_menu_at_pointer(id);
    }
}
/// A list of only true and false is shown as a box to tick.
pub fn is_tick_box(k: &Check) -> bool {
    k.kind == CheckKind::List
        && k.a
            .trim_matches('"')
            .replace(' ', "")
            .eq_ignore_ascii_case("TRUE,FALSE")
}
pub fn spark(p: &warraq_ui::gfx::Painter, b: &Book, own: &Sheet, k: &Spark, r: Rect, t: &Theme) {
    let from = k
        .sheet
        .and_then(|id| b.by_id(id))
        .map_or(own, |i| &b.sheets[i]);
    let v: Vec<Option<f64>> = k
        .src
        .cells()
        .take(2000)
        .map(|(r, c)| from.value(r, c).num())
        .collect();
    let nums: Vec<f64> = v.iter().flatten().copied().collect();
    if nums.is_empty() || r.w < 4. || r.h < 4. {
        return;
    }
    let color = k.color.map_or(t.accent, to_color);
    let (lo, hi) = nums
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |a, n| {
            (a.0.min(*n), a.1.max(*n))
        });
    let n = v.len() as f32;
    // Points run with the sheet, so the first is at the right on right-to-left sheets.
    let x = |i: f32| {
        if own.rtl {
            r.right() - i / n * r.w
        } else {
            r.x + i / n * r.w
        }
    };
    match k.kind {
        SparkKind::Line => {
            let y = |a: f64| {
                r.bottom()
                    - if hi > lo {
                        ((a - lo) / (hi - lo)) as f32 * r.h
                    } else {
                        r.h / 2.
                    }
            };
            let mut last: Option<Point> = None;
            for (i, a) in v.iter().enumerate() {
                let now = a.map(|a| pt(x(i as f32 + 0.5), y(a)));
                if let (Some(a), Some(b)) = (last, now) {
                    p.line(a, b, color, 1.6);
                }
                if now.is_some() {
                    last = now;
                }
            }
            if let Some(q) = last {
                p.ellipse(rect(q.x - 2., q.y - 2., 4., 4.), color);
            }
        }
        SparkKind::Column | SparkKind::WinLoss => {
            let win = k.kind == SparkKind::WinLoss;
            let (lo, hi) = if win {
                (-1., 1.)
            } else {
                (lo.min(0.), hi.max(0.))
            };
            let span = (hi - lo).max(1e-12);
            let zero = r.bottom() - ((0. - lo) / span) as f32 * r.h;
            for (i, a) in v.iter().enumerate() {
                let Some(a) = a else { continue };
                let a = if win {
                    if *a == 0. {
                        0.
                    } else {
                        a.signum()
                    }
                } else {
                    *a
                };
                let y = r.bottom() - ((a - lo) / span) as f32 * r.h;
                let (x0, x1) = (x(i as f32 + 0.12), x(i as f32 + 0.88));
                p.fill(
                    rect(
                        x0.min(x1),
                        y.min(zero),
                        (x1 - x0).abs(),
                        (y - zero).abs().max(1.),
                    ),
                    if a < 0. { rgb(0xC0392B) } else { color },
                );
            }
        }
    }
}
