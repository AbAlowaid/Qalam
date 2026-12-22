//! Everything around the page: toolbar, ruler, side panel, status bar, and the editor contract.
use crate::{editor::*, files, layout::*, model::*, paint, spell, view::*};
use std::{any::Any, path::PathBuf};
use warraq_ui::{
    editor::{Cx, Editor, Format, SaveJob},
    text::Align,
    theme::*,
    ui::*,
};
impl Midad {
    fn frame(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        self.ar = ui.ar;
        let ar = ui.ar;
        let (tools, rest) = area.top(40.);
        let (status, mut rest) = rest.bottom_strip(30.);
        // Commands may have run since the last frame.
        let items = self.tool_items(ar, area.w);
        if let Some((c, a)) = ui.toolbar("midad-tools", tools, &items) {
            self.run(&c, &a, cx);
            ui.again()
        }
        if self.find.is_some() {
            let (b, r) = rest.top(Self::FIND_H);
            rest = r;
            self.find_bar(ui, b, cx)
        }
        if matches!(self.story, Story::Hf(_)) {
            let (b, r) = rest.top(38.);
            rest = r;
            self.hf_bar(ui, b, cx)
        }
        if self.panel != Panel::None && rest.w > 420. {
            let (p, r) = rest.start(self.panel_w, ar);
            rest = r;
            self.side(ui, p, cx);
            let edge = rect(if ar { p.x } else { p.right() }, p.y, 0., p.h);
            if let Some(x) = ui.splitter("midad-side", edge, true) {
                let w = if ar { area.right() - x } else { x - area.x };
                self.panel_w = w.clamp(160., 420.)
            }
        }
        if self.ruler && !self.web && rest.h > 200. {
            let (r, b) = rest.top(RULER_H);
            rest = b;
            self.view = rect(
                rest.x + if ar { 12. } else { 0. },
                rest.y,
                rest.w - 12.,
                rest.h,
            );
            self.ruler_ui(ui, r)
        }
        self.canvas(ui, rest, cx);
        self.status(ui, status, cx);
        self.dialogs(ui);
        let words = std::mem::take(&mut self.visible_words);
        self.spell.request(words, cx)
    }
    fn hf_bar(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let ar = ui.ar;
        ui.p.fill(r, ui.t.accent_soft);
        ui.p.fill(rect(r.x, r.bottom() - 1., r.w, 1.), ui.t.line);
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let mut row = r.inset(12., 4.);
        let shut = l("Close", "إغلاق");
        let (b, rest) = row.end(ui.button_width(shut, "close"), ar);
        row = rest;
        if ui.button(b, shut, "close", true, true) {
            self.run("hfClose", "", cx);
        }
        for (c, en, a, icon) in [
            ("pageNumber", "Page number", "رقم الصفحة", "pageNum"),
            ("pageCount", "Number of pages", "عدد الصفحات", "pages"),
        ] {
            let s = l(en, a);
            let w = ui.button_width(s, icon);
            if row.w < w + 60. {
                break;
            }
            let (b, rest) = row.start(w, ar);
            row = rest.start(6., ar).1;
            if ui.button(b, s, icon, false, true) {
                self.run(c, "", cx);
            }
        }
        let first = self.section_here().1.first;
        let s = l("Different first page", "صفحة أولى مختلفة");
        let w = ui.measure(s, 13., 400) + 40.;
        if row.w > w {
            let mut on = first;
            if ui.checkbox(row.start(w, ar).0, s, &mut on) && on != first {
                let i = self.section_here().0;
                let (near, head) = (
                    self.near,
                    self.pages
                        .list
                        .get(self.near)
                        .is_some_and(|p| p.header.map(Story::Hf) == Some(self.story)),
                );
                self.edit(0, |e| {
                    e.section_mut(Some(i), |s| s.first = on);
                    e.story = Story::Body;
                    e.head = At {
                        path: first_para(&e.doc.body),
                        byte: 0,
                    };
                    e.anchor = e.head.clone()
                });
                self.relayout(None);
                self.enter_hf(head, near)
            }
        }
    }
    fn status(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let ar = ui.ar;
        ui.p.fill(r, ui.t.paper);
        ui.p.fill(rect(r.x, r.y, r.w, 1.), ui.t.line);
        let row = r.inset(14., 0.);
        let (z, rest) = row.end(210., ar);
        let mut zoom = self.zoom;
        if ui.zoom_control(z, &mut zoom, ZOOM) {
            let c = self.view.center();
            self.zoom_to(zoom, c)
        }
        let n = self.pages.list.len().max(1);
        let vis = ((self.scroll.y + self.view.h * 0.4) / self.zoom).max(0.);
        let i = self.pages.page_at(vis) + 1;
        // Counting pauses while the user types in a long document.
        let words = if self.words.0 == self.rev
            || self.blink.elapsed().as_millis() > 400
            || self.words.0 == u64::MAX
        {
            self.count()
        } else {
            ui.wake(420);
            self.words.1
        };
        let mut rest = rest;
        if !self.web {
            let s = if ar {
                format!(
                    "صفحة {} من {}{}",
                    digits(i, true),
                    digits(n, true),
                    if self.dirty { "…" } else { "" }
                )
            } else {
                format!("Page {i} of {n}{}", if self.dirty { "…" } else { "" })
            };
            let w = ui.measure(&s, 12.5, 400) + 22.;
            let (a, b) = rest.start(w, ar);
            rest = b;
            ui.label(a, &s, 12.5, 400, ui.t.ink2, Align::Start)
        }
        let s = if ar {
            match words {
                1 => "كلمة واحدة".to_owned(),
                2 => "كلمتان".to_owned(),
                3..=10 => format!("{} كلمات", digits(words, true)),
                _ => format!("{} كلمة", digits(words, true)),
            }
        } else {
            format!("{words} word{}", if words == 1 { "" } else { "s" })
        };
        let w = ui.measure(&s, 12.5, 400) + 14.;
        if rest.w > w {
            let (a, b) = rest.start(w, ar);
            rest = b;
            let id = ui.id("midad-words");
            let o = ui.interact(id, a.inset(0., 4.), Role::Button, &s, true);
            let c = if o.hovered { ui.t.accent } else { ui.t.ink2 };
            ui.label(a, &s, 12.5, 400, c, Align::Start);
            if o.clicked {
                self.run("stats", "", cx);
            }
        }
        let s = if self.web {
            ui.tr("Web layout", "تخطيط الويب")
        } else {
            ui.tr("Print layout", "تخطيط الطباعة")
        }
        .to_owned();
        let w = ui.measure(&s, 12.5, 400) + 24.;
        if rest.w > w {
            let a = rest.end(w, ar).0;
            let id = ui.id("midad-mode");
            let o = ui.interact(id, a.inset(0., 4.), Role::Button, &s, true);
            let c = if o.hovered { ui.t.accent } else { ui.t.ink2 };
            ui.label(a, &s, 12.5, 400, c, Align::Center);
            if o.clicked {
                let c = if self.web { "layoutPrint" } else { "layoutWeb" };
                self.run(c, "", cx);
            }
        }
    }
    fn side(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let ar = ui.ar;
        ui.p.fill(r, ui.t.paper);
        let x = if ar { r.x } else { r.right() - 1. };
        ui.p.fill(rect(x, r.y, 1., r.h), ui.t.line);
        let (head, body) = r.top(38.);
        let outline = self.panel == Panel::Outline;
        let title = if outline {
            ui.tr("Outline", "المخطط")
        } else {
            ui.tr("Comments", "التعليقات")
        }
        .to_owned();
        ui.label(
            head.inset(14., 0.),
            &title,
            13.,
            600,
            ui.t.ink,
            Align::Start,
        );
        let b = head.end(38., ar).0;
        let tip = ui.tr("Close", "إغلاق").to_owned();
        if ui
            .icon_button("side-close", b.inset(5., 5.), "close", &tip, false, true)
            .clicked
        {
            self.panel = Panel::None
        }
        if outline {
            let v = self.headings().to_vec();
            if v.is_empty() {
                let s = ui
                    .tr(
                        "Paragraphs with a heading style appear here.",
                        "تظهر هنا الفقرات ذات نمط العنوان.",
                    )
                    .to_owned();
                ui.paragraph(body.inset(14., 4.), &s, 12.5, ui.t.ink2);
                return;
            }
            let here = v
                .iter()
                .rposition(|h| self.story == Story::Body && h.0 <= self.head.path);
            let mut go = None;
            ui.scroll("outline", body, v.len() as f32 * 30. + 8., |ui, q| {
                for (i, (path, l, t)) in v.iter().enumerate() {
                    let row = rect(q.x + 6., q.y + i as f32 * 30., q.w - 14., 28.);
                    if !row.overlaps(&body) {
                        continue;
                    }
                    let id = ui.id(("h", i));
                    let o = ui.interact(id, row, Role::Button, t, true);
                    let on = here == Some(i);
                    if on || o.hovered {
                        ui.p.round(row, 5., if on { ui.t.accent_soft } else { ui.t.raised })
                    }
                    let text = row.start(8. + *l as f32 * 14., ar).1.end(6., ar).1;
                    let c = if on { ui.t.accent } else { ui.t.ink };
                    ui.label(
                        text,
                        t,
                        12.5,
                        if *l == 0 { 600 } else { 400 },
                        c,
                        Align::Start,
                    );
                    if o.clicked {
                        go = Some(path.clone())
                    }
                }
            });
            if let Some(path) = go {
                self.story = Story::Body;
                self.go(At { path, byte: 0 }, false);
                self.top_reveal(cx)
            }
        } else {
            let v = self.doc.comments.clone();
            let mut go = None;
            let h = 96.;
            ui.scroll("comments", body, v.len() as f32 * h + 8., |ui, q| {
                for (i, c) in v.iter().enumerate() {
                    let row = rect(q.x + 8., q.y + i as f32 * h, q.w - 18., h - 8.);
                    if !row.overlaps(&body) {
                        continue;
                    }
                    let id = ui.id(("c", i));
                    let o = ui.interact(id, row, Role::Button, &c.text, true);
                    ui.p.round(
                        row,
                        6.,
                        if o.hovered {
                            ui.t.accent_soft
                        } else {
                            ui.t.raised
                        },
                    );
                    let q = row.inset(10., 6.);
                    ui.label(
                        rect(q.x, q.y, q.w, 18.),
                        &c.author,
                        12.,
                        600,
                        ui.t.ink,
                        Align::Start,
                    );
                    ui.clip(q, |ui| {
                        ui.paragraph(
                            rect(q.x, q.y + 20., q.w, q.h - 20.),
                            &c.text,
                            12.5,
                            ui.t.ink2,
                        )
                    });
                    if o.clicked {
                        go = Some(c.id)
                    }
                }
            });
            if let Some(id) = go {
                self.goto_comment(id)
            }
        }
    }
    /// Shows the caret near the top of the window rather than at its edge.
    fn top_reveal(&mut self, _cx: &mut Cx) {
        self.relayout(None);
        if let Some((i, r)) = self.caret_box() {
            let s = self.screen(i, r);
            self.scroll.y += s.y - self.view.y - 40.;
            self.near = i;
            self.reveal = false
        }
        self.focus = true
    }
    fn goto_comment(&mut self, id: i64) {
        let mut to = None;
        each_para(&self.doc.body, &mut vec![], &mut |path, p| {
            let mut at = 0;
            for r in &p.runs {
                at += r.0;
                if to.is_none() {
                    if let Some(Obj::Mark {
                        kind: MarkKind::CommentStart(n) | MarkKind::CommentRef(n),
                        ..
                    }) = self.doc.obj(r.1.object).map(|o| &**o)
                    {
                        if *n == id {
                            to = Some(At {
                                path: path.clone(),
                                byte: at,
                            })
                        }
                    }
                }
            }
        });
        if let Some(to) = to {
            self.story = Story::Body;
            self.go(to, false)
        }
    }
    // ---- ruler ----
    fn ruler_ui(&mut self, ui: &mut Ui, r: Rect) {
        ui.p.fill(r, ui.t.paper);
        ui.p.fill(rect(r.x, r.bottom() - 1., r.w, 1.), ui.t.line);
        let near = self.near.min(self.pages.list.len().saturating_sub(1));
        let Some(page) = self.pages.list.get(near) else {
            return;
        };
        let (w, sec) = (page.w, page.sec.clone());
        let z = self.zoom;
        let x0 = self.origin(near).x;
        let look = self.look();
        let res = look.res;
        // Text area of the paragraph: a column, or the cell around the caret.
        let (mut a, mut b) = (sec.margin[3], w - sec.margin[1]);
        let mut fixed = false;
        if let Some((i, c)) = self.para_box() {
            if i == near {
                (a, b) = c;
                fixed = (a - sec.margin[3]).abs() > 1. || (b - (w - sec.margin[1])).abs() > 1.
            }
        }
        let sx = |v: f32| x0 + v * z;
        let band = rect(sx(0.), r.y + 4., w * z, r.h - 9.);
        ui.p.fill(band, ui.t.paper3);
        let drag = match &self.drag {
            Drag::Ruler { part, now, off } => Some((*part, *now, *off)),
            _ => None,
        };
        let (mut ma, mut mb) = (sec.margin[3], w - sec.margin[1]);
        let doc_rtl = self.doc.rtl;
        if let Some((p, v, _)) = drag {
            match (p, doc_rtl) {
                (Part::MarginStart, false) | (Part::MarginEnd, true) => ma = v,
                (Part::MarginStart, true) | (Part::MarginEnd, false) => mb = v,
                _ => {}
            }
        }
        ui.p.fill(rect(sx(ma), band.y, (mb - ma) * z, band.h), ui.t.raised);
        // Centimetres from the start of the text area.
        let rtl = res.rtl;
        let zero = if rtl { b } else { a };
        let dir = if rtl { -1. } else { 1. };
        let ar = ui.ar;
        ui.clip(band.intersect(&r), |ui| {
            for k in -40..80i32 {
                let v = zero + dir * k as f32 * CM / 2.;
                if v < 0. || v > w {
                    continue;
                }
                let x = sx(v);
                if k % 2 == 0 && k != 0 {
                    let s = digits((k / 2).abs(), ar);
                    ui.label(
                        rect(x - 12., band.y, 24., band.h),
                        &s,
                        9.5,
                        400,
                        ui.t.ink3,
                        Align::Center,
                    )
                } else {
                    ui.p.fill(rect(x, band.center().y - 2., 1., 4.), ui.t.line_strong)
                }
            }
        });
        // Where each handle sits, in page units.
        let place = |v: f32| if rtl { b - v } else { a + v };
        let mut handles = vec![
            (Part::First, place(res.start + res.first)),
            (Part::Start, place(res.start)),
            (Part::End, if rtl { a + res.end } else { b - res.end }),
        ];
        for (i, t) in res.tabs.iter().flat_map(|t| t.iter()).enumerate() {
            handles.push((Part::Tab(i), place(t.at)))
        }
        if let Some((p, v, _)) = drag {
            for h in &mut handles {
                if h.0 == p {
                    h.1 = v
                }
            }
        }
        for (p, v) in &handles {
            let x = sx(*v);
            let c = if drag.is_some_and(|d| d.0 == *p) {
                ui.t.accent
            } else {
                ui.t.ink2
            };
            let (t, m) = (band.y - 1., band.bottom() + 1.);
            match p {
                Part::First => {
                    ui.p.path(&format!("M{} {t}h8v4l-4 4l-4 -4z", x - 4.), Some(c), None)
                }
                Part::Start | Part::End => {
                    ui.p.path(&format!("M{} {m}h8v-4l-4 -4l-4 4z", x - 4.), Some(c), None)
                }
                Part::Tab(i) => {
                    let gone = drag.is_some_and(|d| d.0 == Part::Tab(*i) && d.2);
                    if !gone {
                        ui.p.fill(rect(x - 1., band.y + 3., 2., band.h - 4.), c);
                        ui.p.fill(rect(x - 4., band.bottom() - 2., 8., 2.), c)
                    }
                }
                _ => {}
            }
        }
        let id = ui.id("midad-ruler");
        let label = ui.tr("Ruler", "المسطرة").to_owned();
        let o = ui.interact(id, r, Role::Button, &label, true);
        let p = ui.pos();
        let hit = |p: Point| {
            let low = p.y > band.center().y;
            let tabs = handles
                .iter()
                .rev()
                .find(|h| matches!(h.0, Part::Tab(_)) && (sx(h.1) - p.x).abs() < 5.)
                .map(|h| h.0);
            handles
                .iter()
                .filter(|h| match h.0 {
                    Part::First => !low,
                    Part::Tab(_) => false,
                    _ => low,
                })
                .find(|h| (sx(h.1) - p.x).abs() < 6.)
                .map(|h| h.0)
                .or(tabs)
                .or_else(|| {
                    let (l, r) = (
                        (sx(sec.margin[3]) - p.x).abs(),
                        (sx(w - sec.margin[1]) - p.x).abs(),
                    );
                    if fixed || l.min(r) > 5. {
                        None
                    } else if (l < r) != doc_rtl {
                        Some(Part::MarginStart)
                    } else {
                        Some(Part::MarginEnd)
                    }
                })
        };
        let at = ((p.x - x0) / z).clamp(0., w);
        if o.hovered || o.held {
            if let Some(h) = drag.map(|d| d.0).or_else(|| hit(p)) {
                ui.cursor(Cursor::SizeWE);
                if !o.held {
                    let l = |en: &'static str, a: &'static str| if ar { a } else { en };
                    let tip = match h {
                        Part::First => l("First line indent", "بداية السطر الأول"),
                        Part::Start => l("Start indent", "المسافة البادئة"),
                        Part::End => l("End indent", "المسافة الختامية"),
                        Part::MarginStart | Part::MarginEnd => l("Page margin", "هامش الصفحة"),
                        Part::Tab(_) => l(
                            "Tab stop. Drag off the ruler to remove.",
                            "علامة جدولة. اسحبها خارج المسطرة لإزالتها.",
                        ),
                    };
                    ui.tooltip(&o, r, tip)
                }
            }
        }
        // Half-millimetre steps are easier to line up.
        let snap = |v: f32| (v / (CM / 4.)).round() * (CM / 4.);
        if o.held {
            let started = drag.map(|d| d.0).or_else(|| hit(ui.press_pos()));
            if let Some(part) = started {
                let off = matches!(part, Part::Tab(_)) && (p.y - r.center().y).abs() > 34.;
                let v = match part {
                    Part::MarginStart | Part::MarginEnd => snap(at),
                    _ => zero + dir * snap((at - zero) * dir),
                };
                self.drag = Drag::Ruler { part, now: v, off }
            }
        } else if let Some((part, v, off)) = drag {
            self.drag = Drag::None;
            if !matches!(ui.ev, Event::Cancel) && (v - at).abs() < CM {
                self.ruler_drop(part, (v - zero) * dir, v, off, (a, b), w)
            }
            ui.again()
        } else if o.clicked && hit(ui.press_pos()).is_none() {
            let v = snap((at - zero) * dir);
            if v > 0. {
                let mut t = res.tabs.as_deref().unwrap_or(&[]).to_vec();
                t.push(Tab {
                    at: v,
                    kind: TabKind::Start,
                    leader: ' ',
                });
                t.sort_by(|a, b| a.at.total_cmp(&b.at));
                self.fmt(|f| f.tabs = Some(t.clone().into()))
            }
        }
    }
    fn ruler_drop(&mut self, part: Part, v: f32, x: f32, off: bool, (a, b): (f32, f32), w: f32) {
        let res = self.look().res;
        let room = b - a;
        match part {
            Part::First => self.fmt(|f| f.first = Some(v - res.start)),
            Part::Start => self.fmt(|f| {
                // The first line keeps its distance.
                f.start = Some(v.min(room - res.end - 20.));
                f.first = Some(res.first)
            }),
            Part::End => {
                let e = room - v;
                self.fmt(|f| f.end = Some(e.min(room - res.start - 20.)))
            }
            Part::Tab(i) => {
                let mut t = res.tabs.as_deref().unwrap_or(&[]).to_vec();
                if i >= t.len() {
                    return;
                }
                if off {
                    t.remove(i);
                } else {
                    t[i].at = v.max(1.)
                }
                t.sort_by(|a, b| a.at.total_cmp(&b.at));
                self.fmt(|f| f.tabs = Some(t.clone().into()))
            }
            Part::MarginStart | Part::MarginEnd => {
                let left = (part == Part::MarginStart) != self.doc.rtl;
                let i = self.section_here().0;
                self.edit(0, |e| {
                    e.section_mut(Some(i), |s| {
                        if left {
                            s.margin[3] = x.clamp(0., w - s.margin[1] - 60.)
                        } else {
                            s.margin[1] = (w - x).clamp(0., w - s.margin[3] - 60.)
                        }
                    })
                })
            }
        }
        self.reveal = false
    }
    /// Page and horizontal extent of the caret's paragraph.
    fn para_box(&self) -> Option<(usize, (f32, f32))> {
        if self.story != Story::Body {
            return None;
        }
        let first = *self.pages.index.get(*self.head.path.first()? as usize)? as usize;
        for i in first..(first + 3).min(self.pages.list.len()) {
            for f in &self.pages.list[i].frags {
                if let FragKind::Lines { m, path, x, .. } = &f.kind {
                    if *path == self.head.path && f.story == self.story {
                        return Some((i, (*x, *x + m.width)));
                    }
                }
            }
        }
        None
    }
}
impl Editor for Midad {
    fn tool(&self) -> Tool {
        Tool::Midad
    }
    fn ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        self.frame(ui, area, cx)
    }
    fn menus(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        self.menu_bar(ar)
    }
    fn command(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool {
        self.run(cmd, arg, cx)
    }
    fn revision(&self) -> u64 {
        self.rev
    }
    fn formats(&self) -> Vec<Format> {
        let f = |ext, en: &str, ar: &str, full| Format {
            ext,
            label: if self.ar { ar } else { en }.into(),
            full,
        };
        vec![
            f("docx", "Word document", "مستند Word", true),
            f("rtf", "Rich text", "نص منسّق", false),
            f("html", "Web page", "صفحة ويب", false),
            f("md", "Markdown", "ماركداون", false),
            f("txt", "Plain text", "نص عادي", false),
        ]
    }
    fn save(&mut self, ext: &str) -> Result<SaveJob, String> {
        let ext = ext.to_lowercase();
        if !crate::OPENS.contains(&ext.as_str()) {
            return Err(if self.ar {
                "لا يستطيع مداد الحفظ بهذه الصيغة.".into()
            } else {
                "Midad cannot save in this format.".into()
            });
        }
        let d = self.doc.clone();
        Ok(Box::new(move || files::write(&d, &ext)))
    }
    fn losses(&self, ar: bool) -> Vec<String> {
        crate::losses::list(self, ar)
    }
    fn pages(&self) -> Option<Box<dyn warraq_ui::editor::Pages>> {
        Some(Box::new(paint::Print::new(&self.doc)))
    }
    fn picked(&mut self, tag: &str, _path: PathBuf, bytes: Vec<u8>, cx: &mut Cx) {
        if tag == "midad-picture" {
            self.insert_picture(bytes, cx);
            self.focus = true
        }
    }
    fn dropped(&mut self, ext: &str, bytes: &[u8], cx: &mut Cx) -> bool {
        if !["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"].contains(&ext) {
            return false;
        }
        self.picking = false;
        self.insert_picture(bytes.to_vec(), cx);
        true
    }
    fn finished(&mut self, tag: &str, result: Box<dyn Any + Send>, _cx: &mut Cx) {
        match tag {
            "midad-image" => {
                if let Ok(d) = result.downcast::<paint::Decoded>() {
                    self.img.decoded(*d)
                }
            }
            spell::TAG | spell::SUGGEST => self.spell.finished(result),
            _ => {}
        }
    }
    fn suspend(&mut self) {
        self.drag = Drag::None;
        self.compose.clear();
        self.img.clear();
        self.eng.trim(&Default::default());
        self.focus = true
    }
    fn view_state(&self) -> String {
        let p: Vec<String> = self.head.path.iter().map(|v| v.to_string()).collect();
        let body = self.story == Story::Body;
        format!(
            "{:.3};{:.0};{};{}:{}",
            self.zoom,
            self.scroll.y,
            self.web as u8,
            if body { p.join(".") } else { "0".into() },
            if body { self.head.byte } else { 0 }
        )
    }
    fn restore_view(&mut self, s: &str) {
        let v: Vec<&str> = s.split(';').collect();
        let [z, y, web, at] = v[..] else { return };
        if let Some(z) = z.parse().ok().filter(|z| (ZOOM.0..=ZOOM.1).contains(z)) {
            self.zoom = z
        }
        self.scroll.y = y
            .parse::<f32>()
            .ok()
            .filter(|y| y.is_finite())
            .unwrap_or(0.)
            .max(0.);
        self.web = web == "1";
        if let Some((p, b)) = at.split_once(':') {
            let path: Path = p.split('.').filter_map(|v| v.parse().ok()).collect();
            if !path.is_empty() {
                self.head = At {
                    path,
                    byte: b.parse().unwrap_or(0),
                };
                self.anchor = self.head.clone();
                self.fix()
            }
        }
        self.dirty = true;
        self.reveal = false
    }
    fn plain_text(&self) -> String {
        self.doc.plain()
    }
}
