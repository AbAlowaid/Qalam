//! Charts and pictures that float over the cells.
use super::view::*;
use super::*;
use crate::engine::edit::chart_refs;
use crate::engine::link;
use warraq_chart::{Axis, Chart, Grouping, Kind, Legend, Look, Plan, Series};
use warraq_ui::edit::TextEdit;
use warraq_ui::gfx::{scale, then, translate, Image};
use warraq_ui::text::Align;

/// Builds a chart from cells. Text in the first row names the series and text in the first column names the points.
pub fn chart_from(b: &Book, i: usize, g: Range, kind: Kind, ar: bool) -> Option<Chart> {
    let s = &b.sheets[i];
    let g = s.clamp(g)?;
    let text = |r: u32, c: u32| matches!(s.value(r, c), Value::Text(_));
    let dated = |r: u32, c: u32| warraq_chart::numfmt::is_date(b.style_at(s, r, c).code());
    let num = |r: u32, c: u32| s.value(r, c).num().is_some();
    let head = g.rows() > 1
        && (g.c1..=g.c2).any(|c| text(g.r1, c))
        && (g.c1..=g.c2).any(|c| (g.r1 + 1..=g.r2.min(g.r1 + 40)).any(|r| num(r, c)));
    let first = g.r1 + head as u32;
    let labels = g.cols() > 1
        && ((first..=g.r2.min(first + 40)).any(|r| text(r, g.c1) || dated(r, g.c1))
            || kind == Kind::Scatter);
    let left = g.c1 + labels as u32;
    let q = quote_sheet(&s.name);
    let name = |r: Range| Some(format!("{q}!{}", r.abs_name()));
    // More columns than rows means each row is a series.
    let by_row = g.c2 + 1 - left > g.r2 + 1 - first && kind != Kind::Scatter;
    let mut c = Chart {
        kind,
        rtl: s.rtl,
        ..Chart::sample(kind, ar)
    };
    c.series.clear();
    c.categories.clear();
    let mut add = |head: Option<Range>, vals: Range, x: Option<Range>| {
        if c.series.len() < 24 {
            c.series.push(Series {
                name_ref: head.and_then(name),
                values_ref: name(vals),
                x_ref: x.and_then(name),
                ..Default::default()
            });
        }
    };
    if by_row {
        (first..=g.r2)
            .filter(|r| (left..=g.c2).any(|c| num(*r, c)))
            .for_each(|r| {
                add(
                    labels.then(|| range(r, g.c1, r, g.c1)),
                    range(r, left, r, g.c2),
                    None,
                )
            });
        c.categories_ref = head.then(|| name(range(g.r1, left, g.r1, g.c2))).flatten();
    } else {
        let x = range(first, g.c1, g.r2, g.c1);
        (left..=g.c2)
            .filter(|c| (first..=g.r2).any(|r| num(r, *c)))
            .for_each(|k| {
                add(
                    head.then(|| range(g.r1, k, g.r1, k)),
                    range(first, k, g.r2, k),
                    (kind == Kind::Scatter && labels).then_some(x),
                )
            });
        c.categories_ref = (labels && kind != Kind::Scatter).then(|| name(x)).flatten();
    }
    if c.series.is_empty() {
        return None;
    }
    if kind.round() {
        c.series.truncate(1);
    }
    link::refresh(b, i, &mut c);
    c.title = if c.series.len() == 1 {
        c.series[0].name.clone()
    } else {
        String::new()
    };
    if c.series.len() == 1 && !kind.round() {
        c.legend = Legend::None;
    }
    Some(c)
}

impl Daftar {
    fn object(&self) -> Option<&Object> {
        let id = self.object?;
        self.sheet().objects.iter().find(|o| o.id == id)
    }
    pub fn chart(&self) -> Option<Arc<Chart>> {
        match &self.object()?.kind {
            ObjectKind::Chart(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn object_rect(&self, g: &Geo, o: &Object) -> Rect {
        if let Drag::Object { id, now, .. } = &self.drag {
            if *id == o.id {
                return *now;
            }
        }
        let r = g.rect(self.sheet(), o.at.into());
        let (w, h) = (o.w * g.z, o.h * g.z);
        rect(
            if g.rtl {
                r.right() - o.dx * g.z - w
            } else {
                r.x + o.dx * g.z
            },
            r.y + o.dy * g.z,
            w,
            h,
        )
    }
    fn handles(r: Rect) -> [Rect; 8] {
        let (cx, cy) = (r.center().x, r.center().y);
        [
            (r.x, r.y),
            (cx, r.y),
            (r.right(), r.y),
            (r.right(), cy),
            (r.right(), r.bottom()),
            (cx, r.bottom()),
            (r.x, r.bottom()),
            (r.x, cy),
        ]
        .map(|(x, y)| rect(x - 4., y - 4., 8., 8.))
    }
    pub fn object_at(&self, g: &Geo, p: Point) -> Option<(u32, Option<u8>)> {
        if self.sheet().objects.is_empty() || !g.cells().contains(p) {
            return None;
        }
        if let Some(o) = self.object() {
            if let Some(k) = Self::handles(self.object_rect(g, o))
                .iter()
                .position(|h| h.inset(-3., -3.).contains(p))
            {
                return Some((o.id, Some(k as u8)));
            }
        }
        self.sheet()
            .objects
            .iter()
            .rev()
            .find(|o| self.object_rect(g, o).contains(p))
            .map(|o| (o.id, None))
    }
    pub fn object_cursor(&self, g: &Geo, p: Point) -> Cursor {
        match self.object_at(g, p) {
            Some((_, Some(k))) => [
                Cursor::SizeNWSE,
                Cursor::SizeNS,
                Cursor::SizeNESW,
                Cursor::SizeWE,
            ][k as usize % 4],
            _ => Cursor::Move,
        }
    }
    pub fn press_object(
        &mut self,
        ui: &mut Ui,
        g: &Geo,
        id: u32,
        handle: Option<u8>,
        button: Button,
        clicks: u8,
    ) {
        self.object = Some(id);
        if button == Button::Right {
            return self.open_menu(ui, Menu::Object);
        }
        if clicks == 2 && self.chart().is_some() {
            self.chart_panel = true;
            return;
        }
        if let Some(o) = self.object() {
            let r = self.object_rect(g, o);
            self.drag = Drag::Object {
                id,
                handle,
                start: r,
                now: r,
            };
        }
    }
    pub fn drag_object(&mut self, ui: &mut Ui) {
        let Drag::Object {
            id, handle, start, ..
        } = self.drag
        else {
            return;
        };
        let (p, from) = (ui.pos(), ui.press_pos());
        let (dx, dy) = (p.x - from.x, p.y - from.y);
        if dx.hypot(dy) < 3. {
            return;
        }
        let g = self.geo();
        let c = g.cells();
        let picture = self.chart().is_none();
        let now = match handle {
            None => {
                let x = if g.rtl {
                    (start.x + dx).min(c.right() - start.w)
                } else {
                    (start.x + dx).max(c.x)
                };
                rect(x, (start.y + dy).max(c.y), start.w, start.h)
            }
            Some(k) => {
                let (mut x0, mut y0, mut x1, mut y1) =
                    (start.x, start.y, start.right(), start.bottom());
                if matches!(k, 0 | 6 | 7) {
                    x0 = (x0 + dx).min(x1 - 24.);
                }
                if matches!(k, 2..=4) {
                    x1 = (x1 + dx).max(x0 + 24.);
                }
                if matches!(k, 0..=2) {
                    y0 = (y0 + dy).min(y1 - 24.);
                }
                if matches!(k, 4..=6) {
                    y1 = (y1 + dy).max(y0 + 24.);
                }
                // Corners keep the shape of a picture.
                if k % 2 == 0 && picture != ui.mods().shift {
                    let ratio = start.h / start.w;
                    let h = (x1 - x0) * ratio;
                    if k <= 2 {
                        y0 = y1 - h
                    } else {
                        y1 = y0 + h
                    }
                }
                rect(x0, y0, x1 - x0, y1 - y0)
            }
        };
        self.drag = Drag::Object {
            id,
            handle,
            start,
            now,
        };
        ui.cursor(self.object_cursor(&g, p));
    }
    pub fn drop_object(&mut self, id: u32, r: Rect) {
        let g = self.geo();
        let s = self.sheet();
        let c = g.cells();
        let corner = pt(if g.rtl { r.right() } else { r.x }, r.y);
        let inside = pt(
            corner.x.clamp(c.x + 0.5, c.right() - 0.5),
            corner.y.clamp(c.y + 0.5, c.bottom() - 0.5),
        );
        let at = cell(g.row_at(s, inside.y), g.col_at(s, inside.x));
        let k = g.rect(s, at.into());
        let dx = (if g.rtl {
            k.right() - corner.x
        } else {
            corner.x - k.x
        }) / g.z;
        let dy = (corner.y - k.y) / g.z;
        self.edit_object(0, |o| {
            (o.at, o.dx, o.dy, o.w, o.h) = (at, dx.max(0.), dy.max(0.), r.w / g.z, r.h / g.z);
        });
        let _ = id;
    }
    pub fn edit_object(&mut self, key: u64, f: impl FnOnce(&mut Object)) {
        let (i, Some(id)) = (self.i(), self.object) else {
            return;
        };
        self.doc.join(key, |b| {
            if let Some(o) = Arc::make_mut(&mut b.sheet_mut(i).objects)
                .iter_mut()
                .find(|o| o.id == id)
            {
                f(o);
            }
        });
    }
    pub fn edit_chart(&mut self, key: u64, f: impl FnOnce(&mut Chart)) {
        self.edit_object(key, |o| {
            if let ObjectKind::Chart(c) = &mut o.kind {
                f(Arc::make_mut(c));
            }
        });
    }
    pub fn object_key(&mut self, k: u16, m: Mods) -> bool {
        let step = if m.ctrl { 1. } else { 8. };
        let g = self.geo();
        let Some(r) = self.object().map(|o| self.object_rect(&g, o)) else {
            return false;
        };
        let (dx, dy) = match k {
            key::DELETE | key::BACK => {
                self.remove_object();
                return true;
            }
            key::ESC => {
                self.object = None;
                return true;
            }
            key::ENTER => {
                self.chart_panel = true;
                return true;
            }
            key::LEFT => (-step, 0.),
            key::RIGHT => (step, 0.),
            key::UP => (0., -step),
            key::DOWN => (0., step),
            _ => return false,
        };
        let c = g.cells();
        let id = self.object.unwrap_or(0);
        self.drop_object(
            id,
            rect(
                (r.x + dx).clamp(c.x.min(r.x), c.right().max(r.right()) - r.w),
                (r.y + dy).max(c.y.min(r.y)),
                r.w,
                r.h,
            ),
        );
        true
    }
    pub fn remove_object(&mut self) {
        let Some(id) = self.object.take() else { return };
        self.change(|b, i| Arc::make_mut(&mut b.sheet_mut(i).objects).retain(|o| o.id != id));
    }
    /// Copies a picture or a chart to the clipboard as an image, and keeps the object for pasting here.
    pub fn copy_object(&mut self, cut: bool) {
        let Some(o) = self.object().cloned() else {
            return;
        };
        let look = Look {
            background: Some(Color::WHITE),
            ..Look::light()
        };
        let png = match &o.kind {
            ObjectKind::Image { data, .. } => Image::decode(data, 4000).and_then(|i| {
                let (w, h) = i.size();
                warraq_ui::gfx::gfx()
                    .encode(w as u32, h as u32, i.pixels(), false)
                    .ok()
            }),
            ObjectKind::Chart(c) => {
                let mut c = (**c).clone();
                link::refresh(self.book(), self.i(), &mut c);
                warraq_ui::gfx::gfx()
                    .render_png(o.w, o.h, 2., |p| {
                        warraq_chart::render(p, rect(0., 0., o.w, o.h), &c, &look)
                    })
                    .ok()
            }
        };
        warraq_ui::clipboard::set(warraq_ui::clipboard::Data {
            png,
            ..Default::default()
        });
        if cut {
            self.remove_object();
        }
    }
    pub fn duplicate_object(&mut self) {
        let Some(mut o) = self.object().cloned() else {
            return;
        };
        let id = self.change(|b, i| {
            o.id = b.new_id();
            o.dx += 20.;
            o.dy += 20.;
            let id = o.id;
            Arc::make_mut(&mut b.sheet_mut(i).objects).push(o);
            id
        });
        self.object = Some(id);
    }
    /// Moves an object before or behind the others.
    pub fn order_object(&mut self, front: bool) {
        let Some(id) = self.object else { return };
        self.change(|b, i| {
            let v = Arc::make_mut(&mut b.sheet_mut(i).objects);
            if let Some(k) = v.iter().position(|o| o.id == id) {
                let o = v.remove(k);
                if front {
                    v.push(o)
                } else {
                    v.insert(0, o)
                }
            }
        });
    }
    pub fn add_object(&mut self, at: Cell, w: f32, h: f32, kind: ObjectKind) {
        let id = self.change(|b, i| {
            let id = b.new_id();
            Arc::make_mut(&mut b.sheet_mut(i).objects).push(Object {
                id,
                at,
                dx: 0.,
                dy: 0.,
                w,
                h,
                kind,
            });
            id
        });
        self.object = Some(id);
        self.refocus = true;
    }
    pub fn add_picture(&mut self, ext: &str, bytes: Vec<u8>, cx: &mut Cx) {
        let Some(img) = Image::decode(&bytes, 4000) else {
            return cx.error(cx.tr(
                "This picture could not be read. Try a PNG or JPEG file.",
                "تعذّرت قراءة هذه الصورة. جرّب ملف PNG أو JPEG.",
            ));
        };
        let (w, h) = img.size();
        let k = (480. / w).min(360. / h).min(1.);
        let at = self.at();
        self.add_object(
            at,
            w * k,
            h * k,
            ObjectKind::Image {
                data: bytes.into(),
                ext: ext.into(),
                alt: "".into(),
            },
        );
    }
    pub fn add_chart(&mut self, kind: Kind, cx: &mut Cx) {
        let g = self.region();
        let Some(c) = chart_from(self.book(), self.i(), g, kind, self.ar) else {
            return cx.toast(cx.tr(
                "Select cells with numbers first.",
                "حدّد أولاً خلايا فيها أرقام.",
            ));
        };
        // Beside the data when there is room, so that neither hides the other.
        let at = cell(g.r1, (g.c2 + 1).min(MAX_COLS - 1));
        self.add_object(at, 480., 300., ObjectKind::Chart(Arc::new(c)));
        self.edit_last_offset();
        self.chart_panel = true;
        self.reveal(at);
    }
    fn edit_last_offset(&mut self) {
        let id = self.object;
        let i = self.i();
        self.doc.amend(|b| {
            if let Some(o) = Arc::make_mut(&mut b.sheet_mut(i).objects)
                .iter_mut()
                .find(|o| Some(o.id) == id)
            {
                o.dx = 16.;
            }
        });
    }
    pub fn paint_objects(&mut self, ui: &mut Ui, g: &Geo) {
        let s = self.sheet().clone();
        let area = g.cells();
        let rev = self.doc.revision();
        for o in s.objects.iter() {
            let r = self.object_rect(g, o);
            if !r.overlaps(&area) {
                continue;
            }
            match &o.kind {
                ObjectKind::Image { data, alt, .. } => {
                    let img = self
                        .images
                        .entry(o.id)
                        .or_insert_with(|| Image::decode(data, 3000));
                    match img {
                        Some(i) => ui.p.image(i, r),
                        None => {
                            ui.p.fill(r, ui.t.paper2);
                            ui.p.stroke(r, ui.t.line, 1.);
                            let t = if alt.is_empty() {
                                ui.tr("Picture", "صورة").to_string()
                            } else {
                                alt.to_string()
                            };
                            ui.label(r, &t, 13., 400, ui.t.ink3, Align::Center);
                        }
                    }
                }
                ObjectKind::Chart(c) => {
                    let (w, h) = (r.w / g.z, r.h / g.z);
                    let fresh = self
                        .plans
                        .get(&o.id)
                        .is_some_and(|p| p.0 == rev && p.1 == w && p.2 == h && p.3 == ui.t.dark);
                    if !fresh {
                        let mut c = (**c).clone();
                        link::refresh(&self.doc.book, self.doc.book.active, &mut c);
                        let look = Look {
                            background: None,
                            ..Look::themed(&ui.t, ui.ar)
                        };
                        self.plans
                            .insert(o.id, (rev, w, h, ui.t.dark, Plan::new(&c, w, h, &look)));
                    }
                    ui.p.round(
                        r,
                        6. * g.z,
                        if ui.t.dark { ui.t.paper } else { Color::WHITE },
                    );
                    ui.p.round_stroke(r, 6. * g.z, ui.t.line_strong, 1.);
                    let plan = &self.plans[&o.id].4;
                    ui.p.with(then(scale(g.z, g.z), translate(r.x, r.y)), |p| {
                        plan.paint(p, pt(0., 0.))
                    });
                }
            }
            if self.object == Some(o.id) {
                ui.p.stroke(r, ui.t.accent, 1.5);
                for h in Self::handles(r) {
                    ui.p.ellipse(h.inset(-1., -1.), ui.t.accent);
                    ui.p.ellipse(h.inset(0.8, 0.8), Color::WHITE);
                }
            }
        }
    }
    /// Settings of the selected chart or picture.
    pub fn object_panel(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let t = ui.t;
        ui.p.fill(r, t.paper);
        ui.p.fill(
            if ui.ar {
                rect(r.right() - 1., r.y, 1., r.h)
            } else {
                rect(r.x, r.y, 1., r.h)
            },
            t.line,
        );
        let body = r.inset(14., 10.);
        let (head, body) = body.top(32.);
        let (x, title) = head.end(30., ui.ar);
        let chart = self.chart();
        let name = if chart.is_some() {
            ui.tr("Chart", "رسم بياني")
        } else {
            ui.tr("Picture", "صورة")
        }
        .to_string();
        ui.label(title, &name, 15., 600, t.ink, Align::Start);
        let tip = ui.tr("Close", "إغلاق").to_string();
        if ui
            .icon_button("close-panel", x, "close", &tip, false, true)
            .clicked
        {
            self.chart_panel = false;
        }
        let id = self.object.unwrap_or(0);
        let Some(c) = chart else {
            let Some(o) = self.object().cloned() else {
                return;
            };
            let ObjectKind::Image { alt, .. } = &o.kind else {
                return;
            };
            let label = ui.tr("Description", "الوصف").to_string();
            let (l, rest) = body.top(24.);
            ui.label(l, &label, 12.5, 500, t.ink2, Align::Start);
            if let Some(v) = self.panel_text(ui, ("alt", id), rest.top(30.).0, &label, alt) {
                self.edit_object(0, |o| {
                    if let ObjectKind::Image { alt, .. } = &mut o.kind {
                        *alt = v.into();
                    }
                });
            }
            return;
        };
        ui.scroll("chart-panel", body, 700., |ui, b| {
            let mut y = b.y;
            let w = b.w - 12.;
            let x = if ui.ar { b.x + 12. } else { b.x };
            let mut row = |h: f32| {
                let r = rect(x, y, w, h);
                y += h + 8.;
                r
            };
            let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.name(ui.ar)).collect();
            let title =
                |ui: &mut Ui, r: Rect, s: &str| ui.label(r, s, 12.5, 500, t.ink2, Align::Start);
            let label = ui.tr("Type", "النوع").to_string();
            title(ui, row(16.), &label);
            if let Some(k) = ui.select(
                ("kind", id),
                row(30.),
                &label,
                &kinds,
                Kind::ALL.iter().position(|k| *k == c.kind).unwrap_or(0),
            ) {
                self.edit_chart(0, |c| c.kind = Kind::ALL[k]);
            }
            if matches!(c.kind, Kind::Column | Kind::Bar | Kind::Area | Kind::Line) {
                let names = [
                    ui.tr("Grouped", "متجاورة"),
                    ui.tr("Stacked", "مكدّسة"),
                    ui.tr("100%", "100%"),
                ];
                let all = [Grouping::Clustered, Grouping::Stacked, Grouping::Percent];
                let mut k = all.iter().position(|g| *g == c.grouping).unwrap_or(0);
                if ui.segments(("group", id), row(30.), &names, &mut k) {
                    self.edit_chart(0, |c| c.grouping = all[k]);
                }
            }
            let label = ui.tr("Title", "العنوان").to_string();
            title(ui, row(16.), &label);
            if let Some(v) = self.panel_text(ui, ("title", id), row(30.), &label, &c.title) {
                self.edit_chart(0, |c| c.title = v);
            }
            let label = ui.tr("Data range", "نطاق البيانات").to_string();
            title(ui, row(16.), &label);
            let now = self.data_range(&c);
            if let Some(v) = self.panel_text(ui, ("range", id), row(30.), &label, &now) {
                let i = self.i();
                match link::areas(self.book(), i, &v)
                    .first()
                    .copied()
                    .and_then(|(s, g)| chart_from(self.book(), s, g, c.kind, ui.ar))
                {
                    Some(n) => self.edit_chart(0, |c| {
                        (c.series, c.categories, c.categories_ref) =
                            (n.series, n.categories, n.categories_ref);
                    }),
                    None => cx.toast(cx.tr(
                        "That range has no numbers to draw.",
                        "هذا النطاق لا يحوي أرقاماً للرسم.",
                    )),
                }
            }
            let label = ui.tr("Legend", "مفتاح الرسم").to_string();
            title(ui, row(16.), &label);
            let names = [
                ui.tr("None", "بلا"),
                ui.tr("Top", "أعلى"),
                ui.tr("Bottom", "أسفل"),
                ui.tr("Left", "يسار"),
                ui.tr("Right", "يمين"),
            ];
            let all = [
                Legend::None,
                Legend::Top,
                Legend::Bottom,
                Legend::Left,
                Legend::Right,
            ];
            if let Some(k) = ui.select(
                ("legend", id),
                row(30.),
                &label,
                &names,
                all.iter().position(|l| *l == c.legend).unwrap_or(0),
            ) {
                self.edit_chart(0, |c| c.legend = all[k]);
            }
            if !c.kind.round() {
                type Pick = fn(&mut Chart) -> &mut Axis;
                let axes: [(&str, &str, String, Pick); 2] = [
                    (
                        "ax",
                        ui.tr("Horizontal axis title", "عنوان المحور الأفقي"),
                        c.x.title.clone(),
                        |c| &mut c.x,
                    ),
                    (
                        "ay",
                        ui.tr("Vertical axis title", "عنوان المحور الرأسي"),
                        c.y.title.clone(),
                        |c| &mut c.y,
                    ),
                ];
                for (k, l, v, axis) in axes {
                    title(ui, row(16.), l);
                    if let Some(v) = self.panel_text(ui, (k, id), row(30.), l, &v) {
                        self.edit_chart(0, |c| axis(c).title = v);
                    }
                }
            }
            let mut flag =
                |d: &mut Daftar, ui: &mut Ui, l: &str, on: bool, f: fn(&mut Chart, bool)| {
                    let mut v = on;
                    if ui.checkbox(row(24.), l, &mut v) {
                        d.edit_chart(0, |c| f(c, v));
                    }
                };
            let l = ui.tr("Show values", "إظهار القيم").to_string();
            if c.kind.round() {
                let l = ui.tr("Show percentages", "إظهار النسب").to_string();
                flag(self, ui, &l, c.labels.percent, |c, v| c.labels.percent = v);
            }
            flag(self, ui, &l, c.labels.value, |c, v| c.labels.value = v);
            if !c.kind.round() {
                let l = ui.tr("Grid lines", "خطوط الشبكة").to_string();
                flag(self, ui, &l, c.y.grid, |c, v| c.y.grid = v);
            }
            if matches!(c.kind, Kind::Line | Kind::Area | Kind::Scatter) {
                let l = ui.tr("Smooth lines", "خطوط ملساء").to_string();
                flag(self, ui, &l, c.smooth, |c, v| c.smooth = v);
                let l = ui.tr("Point markers", "علامات النقاط").to_string();
                flag(self, ui, &l, c.markers, |c, v| c.markers = v);
            }
            let l = ui.tr("Right to left", "من اليمين إلى اليسار").to_string();
            flag(self, ui, &l, c.rtl, |c, v| c.rtl = v);
        });
    }
    /// A text field that reports its value once, when it is finished.
    fn panel_text(
        &mut self,
        ui: &mut Ui,
        key: (&'static str, u32),
        r: Rect,
        label: &str,
        now: &str,
    ) -> Option<String> {
        let id = ui.id(key);
        let mut e = ui
            .mem
            .state
            .remove(&id)
            .and_then(|b| b.downcast::<TextEdit>().ok())
            .map(|b| *b);
        let was = e.is_some();
        let live = ui.focused(id);
        if !live && was {
            let v = e.take().map(|e| e.text).filter(|v| v != now);
            let mut show = TextEdit::new(v.clone().unwrap_or(now.into()));
            ui.field(id, r, label, "", &mut show, true);
            return v;
        }
        let mut e = e.unwrap_or_else(|| TextEdit::all(now));
        ui.field(id, r, label, "", &mut e, true);
        if ui.focused(id) {
            if ui.pressed(key::ENTER, Mods::default()) {
                self.refocus = true;
                return Some(e.text).filter(|v| v != now);
            }
            ui.mem.state.insert(id, Box::new(e));
        }
        None
    }
    /// The smallest range that covers everything a chart shows, when it is on one sheet.
    fn data_range(&self, c: &Chart) -> String {
        let mut c = c.clone();
        let refs: Vec<String> = chart_refs(&mut c).filter_map(|r| r.clone()).collect();
        let mut all: Option<(usize, Range)> = None;
        for (s, g) in refs
            .iter()
            .flat_map(|r| link::areas(self.book(), self.i(), r))
        {
            all = match all {
                None => Some((s, g)),
                Some((t, h)) if t == s => Some((t, h.union(&g))),
                _ => return String::new(),
            };
        }
        all.map_or(String::new(), |(s, g)| {
            if s == self.i() {
                g.name()
            } else {
                format!("{}!{}", quote_sheet(&self.book().sheets[s].name), g.name())
            }
        })
    }
}
