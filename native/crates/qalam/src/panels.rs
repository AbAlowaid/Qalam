//! The side panel: page thumbnails, outline, and find and replace.
use crate::{
    draw,
    editor::Qalam,
    model::*,
    read::Mark,
    textmap::{find, fold},
};
use std::{
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};
use warraq_ui::{edit::TextEdit, editor::Cx, text::Align, theme::*, ui::*};

const MOST_HITS: usize = 5000;

pub struct Side {
    pub open: bool,
    /// 0 pages, 1 outline, 2 find.
    pub tab: usize,
    /// Picked pages, in order.
    pub sel: Vec<usize>,
    pub anchor: usize,
    width: f32,
    /// Where dragged pages would go.
    drag: Option<usize>,
    /// The page the list last scrolled to.
    shown: usize,
}
impl Side {
    pub fn new(open: bool) -> Side {
        Side {
            open,
            tab: 0,
            sel: vec![0],
            anchor: 0,
            width: 196.,
            drag: None,
            shown: 0,
        }
    }
    pub fn clamp(&mut self, n: usize) {
        self.sel.retain(|i| *i < n);
        if self.sel.is_empty() {
            self.sel.push(self.anchor.min(n - 1))
        }
        self.anchor = self.anchor.min(n - 1);
        self.drag = None
    }
    pub fn pick(&mut self, i: usize) {
        self.sel = vec![i];
        self.anchor = i
    }
}
pub struct Hit {
    pub page: usize,
    pub rects: Vec<Rect>,
    /// Text around the match: before, match, after.
    pub around: [String; 3],
    pub range: Range<usize>,
    /// An added object, or the page's own text.
    pub obj: Option<u64>,
}
#[derive(Default)]
pub struct Find {
    pub query: TextEdit,
    pub with: TextEdit,
    pub replace: bool,
    pub hits: Vec<Hit>,
    pub now: Option<usize>,
    key: Option<(String, u64)>,
    folded: String,
    next: usize,
    pub focus: bool,
    /// Index to return to once a changed document has been searched again.
    again: Option<usize>,
}
/// A match with some words around it.
fn around(text: &str, r: &Range<usize>) -> [String; 3] {
    let line = |s: &str| s.replace(['\n', '\r'], " ");
    let from = text[..r.start]
        .char_indices()
        .rev()
        .nth(17)
        .map_or(0, |c| c.0);
    let to = text[r.end..]
        .char_indices()
        .nth(40)
        .map_or(text.len(), |c| r.end + c.0);
    let lead = if from > 0 { "…" } else { "" };
    [
        format!("{lead}{}", line(&text[from..r.start])),
        line(&text[r.clone()]),
        line(&text[r.end..to]),
    ]
}
impl Qalam {
    /// Draws the panel and returns the space left for the pages.
    pub fn side_panel(&mut self, ui: &mut Ui, body: Rect, cx: &mut Cx) -> Rect {
        if !self.side.open {
            return body;
        }
        let w = self.side.width.min(body.w * 0.45).max(150.);
        let (r, rest) = body.start(w, ui.ar);
        let (edge, canvas) = rest.start(1., ui.ar);
        if let Some(d) = ui.splitter("qalam-side", edge, true) {
            self.side.width = (w + if ui.ar { -d } else { d }).clamp(150., 420.)
        }
        ui.p.fill(r, ui.t.paper2);
        let (tabs, inner) = r.top(38.);
        let names = [
            ui.tr("Pages", "الصفحات").to_owned(),
            ui.tr("Outline", "الفهرس").to_owned(),
            ui.tr("Find", "بحث").to_owned(),
        ];
        let names: Vec<&str> = names.iter().map(|s| &s[..]).collect();
        ui.tabs("side-tabs", tabs, &names, &mut self.side.tab);
        match self.side.tab {
            0 => self.thumbs(ui, inner, cx),
            1 => self.outline(ui, inner),
            _ => self.find_ui(ui, inner, cx),
        }
        canvas
    }
    fn thumbs(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        use warraq_ui::editor::Editor;
        let (foot, list) = r.bottom_strip(40.);
        ui.p.fill(rect(foot.x, foot.y, foot.w, 1.), ui.t.line);
        let one = self.st.pages.len() < 2;
        let mut x = foot.inset(6., 4.);
        let more = ui.id("page-more");
        let mut cmd = String::new();
        for (c, icon, en, a, on) in [
            ("addblank", "plus", "Blank page", "صفحة فارغة", true),
            ("addpdf", "merge", "Pages from PDF", "صفحات من PDF", true),
            (
                "pageright",
                "rotateR",
                "Rotate page right",
                "تدوير الصفحة لليمين",
                true,
            ),
            ("pagedel", "trash", "Delete page", "حذف الصفحة", !one),
        ] {
            let (b, rest) = x.start(32., ui.ar);
            x = rest;
            let tip = ui.tr(en, a).to_owned();
            if ui.icon_button(c, b, icon, &tip, false, on).clicked {
                cmd = c.into()
            }
        }
        let b = x.end(32., ui.ar).0;
        let tip = ui.tr("More", "المزيد").to_owned();
        if ui
            .icon_button("more-pages", b, "more", &tip, ui.popup_open(more), true)
            .clicked
        {
            ui.open_popup(more, b)
        }
        let n = self.st.pages.len();
        let (pad, label) = (14., 24.);
        let wide = list.w - pad * 2. - 12.;
        // Tall pages are limited so that several fit in the list.
        let boxes: Vec<(f32, f32, f32)> = {
            let mut y = 10.;
            self.st
                .pages
                .iter()
                .map(|p| {
                    let (w, h) = p.size();
                    let k = (wide / w.max(1.)).min(wide * 1.5 / h.max(1.));
                    let v = (y, w * k, h * k);
                    y += h * k + label + 10.;
                    v
                })
                .collect()
        };
        let total = boxes.last().map_or(0., |b| b.0 + b.2 + label + 10.);
        if self.side.shown != self.view.page {
            self.side.shown = self.view.page;
            if let Some(b) = boxes.get(self.view.page) {
                ui.scroll_to("thumbs", b.0 - 10., b.0 + b.2 + label + 10., list.h)
            }
        }
        let many = self.side.sel.len() > 1;
        ui.scroll("thumbs", list, total, |ui, c| {
            let mut held = false;
            for i in 0..n {
                let (y, w, h) = boxes[i];
                let row = rect(c.x + 4., c.y + y - 6., c.w - 14., h + label + 8.);
                if !row.overlaps(&list) {
                    continue;
                }
                let picked = if many {
                    self.side.sel.contains(&i)
                } else {
                    self.view.page == i
                };
                let name = if ui.ar {
                    format!("صفحة {}", digits(i + 1, true))
                } else {
                    format!("Page {}", i + 1)
                };
                let id = ui.id(("thumb", self.st.pages[i].id));
                let o = ui.interact(id, row, Role::Button, &name, true);
                if picked {
                    ui.p.round(row, 8., ui.t.accent_soft)
                } else if o.hovered {
                    ui.p.round(row, 8., ui.t.paper3)
                }
                let q = rect(c.x + (c.w - 6. - w) / 2., c.y + y, w, h);
                self.draw_page(ui, i, q, w / self.st.pages[i].size().0.max(1.), true);
                ui.p.stroke(
                    q,
                    if picked {
                        ui.t.accent
                    } else {
                        ui.t.line_strong
                    },
                    if picked { 2. } else { 1. },
                );
                if o.focused {
                    ui.p.round_stroke(row, 8., ui.t.accent, 2.)
                }
                let num = digits(i + 1, ui.ar);
                let ink = if picked { ui.t.accent } else { ui.t.ink2 };
                ui.label(
                    rect(row.x, q.bottom() + 2., row.w, label - 4.),
                    &num,
                    12.,
                    if picked { 600 } else { 400 },
                    ink,
                    Align::Center,
                );
                if o.held {
                    held = true;
                    if dist(ui.pos(), ui.press_pos()) > 6. {
                        if !self.side.sel.contains(&i) {
                            self.side.pick(i)
                        }
                        let p = ui.pos().y - c.y;
                        let to = boxes.iter().take_while(|b| b.0 + b.2 / 2. < p).count();
                        self.side.drag = Some(to);
                        // Keep moving while the pointer rests near an end of the list.
                        let near = ui.pos().y;
                        let top = list.y - c.y;
                        if near < list.y + 24. && top > 0. {
                            ui.scroll_to("thumbs", (top - 10.).max(0.), total, total);
                            ui.wake(16)
                        } else if near > list.bottom() - 24. && top + list.h < total {
                            ui.scroll_to("thumbs", total, top + list.h + 10., list.h);
                            ui.wake(16)
                        }
                    }
                }
                if o.right {
                    if !self.side.sel.contains(&i) {
                        self.side.pick(i);
                        self.goto(i)
                    }
                    ui.open_menu_at_pointer(more);
                    ui.again()
                } else if o.clicked && self.side.drag.is_none() {
                    let m = ui.mods();
                    if m.shift {
                        let a = self.side.anchor;
                        self.side.sel = (a.min(i)..=a.max(i)).collect()
                    } else if m.ctrl {
                        if !many {
                            self.side.sel = vec![self.view.page]
                        }
                        if self.side.sel.contains(&i) {
                            if self.side.sel.len() > 1 {
                                self.side.sel.retain(|x| *x != i)
                            }
                        } else {
                            self.side.sel.push(i);
                            self.side.sel.sort()
                        }
                        self.side.anchor = i
                    } else {
                        self.side.pick(i)
                    }
                    self.goto(i);
                    self.side.shown = i;
                    ui.again()
                }
                if o.focused && ui.pressed(key::DELETE, Mods::default()) {
                    cmd = "pagedel".into()
                }
            }
            if let Some(to) = self.side.drag {
                let y = boxes.get(to).map_or(total - 8., |b| b.0 - 9.);
                ui.p.round(
                    rect(c.x + 8., c.y + y - 1.5, c.w - 22., 3.),
                    1.5,
                    ui.t.accent,
                );
                if ui.ev == Event::Cancel || ui.pressed(key::ESC, Mods::default()) {
                    self.side.drag = None
                } else if !held {
                    self.side.drag = None;
                    let pages = self.side.sel.clone();
                    self.move_pages(&pages, to);
                    let at = self.side.sel[0];
                    self.goto(at);
                    ui.again()
                }
            }
        });
        let t = |en: &str, a: &str| ui.tr(en, a).to_owned();
        let items = [
            item("pagedup", t("Duplicate", "تكرار")).icon("dup"),
            item("pageup", t("Move page up", "نقل الصفحة للأعلى"))
                .icon("chevU")
                .on(!one),
            item("pagedown", t("Move page down", "نقل الصفحة للأسفل"))
                .icon("chevD")
                .on(!one),
            separator(),
            item("pageright", t("Rotate page right", "تدوير الصفحة لليمين")).icon("rotateR"),
            item("pageleft", t("Rotate page left", "تدوير الصفحة لليسار")).icon("rotateLeft"),
            item("crop", t("Crop page…", "قص الصفحة…")).icon("crop"),
            separator(),
            item(
                "extract",
                t("Extract to a new document", "استخراج إلى مستند جديد"),
            )
            .icon("split"),
            item("addblank", t("Blank page", "صفحة فارغة")).icon("plus"),
            item("addpdf", t("Pages from PDF", "صفحات من PDF")).icon("merge"),
            separator(),
            item("pagedel", t("Delete page", "حذف الصفحة"))
                .icon("trash")
                .on(!one),
        ];
        if let Some(i) = ui.menu(more, &items, 210.) {
            cmd = i.cmd
        }
        if !cmd.is_empty() {
            self.command(&cmd, "", cx);
            ui.again()
        }
    }
    fn outline(&mut self, ui: &mut Ui, r: Rect) {
        let Some(main) = self.main.clone().filter(|m| !m.outline.is_empty()) else {
            let s = ui
                .tr(
                    "This document has no outline.",
                    "لا يحتوي هذا المستند على فهرس.",
                )
                .to_owned();
            ui.paragraph(r.inset(16., 16.), &s, 13., ui.t.ink2);
            return;
        };
        let row = 30.;
        ui.scroll(
            "outline",
            r,
            main.outline.len() as f32 * row + 12.,
            |ui, c| {
                for (i, m) in main.outline.iter().enumerate() {
                    let q = rect(c.x + 6., c.y + 6. + i as f32 * row, c.w - 18., row);
                    if !q.overlaps(&r) {
                        continue;
                    }
                    let Mark { title, depth, page } = m;
                    let to = page.and_then(|p| self.page_of_source(main.uid, p));
                    let id = ui.id(("mark", i));
                    let o = ui.interact(id, q, Role::Button, title, to.is_some());
                    if o.hovered {
                        ui.p.round(q, 6., ui.t.paper3)
                    }
                    if o.focused {
                        ui.p.round_stroke(q, 6., ui.t.accent, 2.)
                    }
                    let a = q.start(8. + (*depth).min(6) as f32 * 12., ui.ar).1;
                    let (n, a) = a.end(34., ui.ar);
                    let ink = if to.is_some() { ui.t.ink } else { ui.t.ink3 };
                    ui.label(
                        a,
                        title,
                        13.,
                        if *depth == 0 { 600 } else { 400 },
                        ink,
                        Align::Start,
                    );
                    if let Some(t) = to {
                        let s = digits(t + 1, ui.ar);
                        ui.label(n.end(6., ui.ar).1, &s, 12., 400, ui.t.ink3, Align::End);
                        if o.clicked {
                            self.goto(t)
                        }
                    }
                    ui.tooltip(&o, q, title)
                }
            },
        )
    }
    pub fn open_find(&mut self, replace: bool) {
        if let Some(s) = self
            .selected_text()
            .filter(|s| s.len() < 200 && !s.contains('\n'))
        {
            self.find.query = TextEdit::new(s)
        }
        self.find.query.select_all();
        self.find.replace |= replace;
        self.find.focus = true;
        self.side.open = true;
        self.side.tab = 2
    }
    fn find_ui(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let r = r.inset(10., 8.);
        let ar = ui.ar;
        let (find_name, with_name) = (
            ui.tr("Find", "بحث").to_owned(),
            ui.tr("Replace with", "استبدال بـ").to_owned(),
        );
        if std::mem::take(&mut self.find.focus) {
            let id = ui.id("find");
            ui.focus(id)
        }
        let typing = ui.box_focused("find");
        let next = typing && ui.pressed(key::ENTER, Mods::default());
        let shift = Mods {
            shift: true,
            ..Default::default()
        };
        let prev = typing && ui.pressed(key::ENTER, shift);
        let (a, r) = r.top(34.);
        ui.text_box("find", a, &find_name, &find_name, &mut self.find.query);
        let (bar, mut r) = r.top(36.);
        let n = self.find.hits.len();
        let busy = self.find.next < self.st.pages.len() && !self.find.query.text.trim().is_empty();
        let count = match (self.find.now, n) {
            _ if self.find.query.text.trim().is_empty() => String::new(),
            (_, 0) if busy => ui.tr("Searching…", "جارٍ البحث…").to_owned(),
            (_, 0) => ui.tr("No matches", "لا نتائج").to_owned(),
            (at, _) => {
                let more = if n >= MOST_HITS { "+" } else { "" };
                let at = at.map_or(0, |i| i + 1);
                if ar {
                    digits(format!("{at} من {n}{more}"), true)
                } else {
                    format!("{at} of {n}{more}")
                }
            }
        };
        let (b, rest) = bar.end(30., ar);
        let down = ui.tr("Next match", "النتيجة التالية").to_owned();
        let up = ui.tr("Previous match", "النتيجة السابقة").to_owned();
        let next = next
            | ui.icon_button("find-next", b.inset(0., 3.), "chevD", &down, false, n > 0)
                .clicked;
        let (b, rest) = rest.end(30., ar);
        let prev = prev
            | ui.icon_button("find-prev", b.inset(0., 3.), "chevU", &up, false, n > 0)
                .clicked;
        ui.label(rest, &count, 12.5, 400, ui.t.ink2, Align::Start);
        if n > 0 && (next || prev) {
            let at = self.find.now.unwrap_or(n - 1);
            self.show_hit(if next { (at + 1) % n } else { (at + n - 1) % n });
            ui.again()
        }
        let (c, rest) = r.top(28.);
        let mut on = self.find.replace;
        let s = ui.tr("Replace", "استبدال").to_owned();
        ui.checkbox(c, &s, &mut on);
        self.find.replace = on;
        r = rest;
        if on {
            let (a, rest) = r.top(40.);
            ui.text_box(
                "with",
                a.top(34.).0,
                &with_name,
                &with_name,
                &mut self.find.with,
            );
            let (a, rest) = rest.top(40.);
            let one = a.start((a.w - 8.) / 2., ar).0.top(32.).0;
            let all = a.end((a.w - 8.) / 2., ar).0.top(32.).0;
            let every = ui.tr("Replace all", "استبدال الكل").to_owned();
            if ui.button(one, &s, "", false, self.find.now.is_some()) {
                if let Some(i) = self.find.now {
                    self.replace(vec![i], cx);
                    self.find.again = Some(i);
                    ui.again()
                }
            }
            if ui.button(all, &every, "", false, n > 0 && !busy) {
                self.replace((0..n).collect(), cx);
                ui.again()
            }
            r = rest
        }
        let row = 46.;
        let view = r;
        let now = self.find.now;
        let mut go = None;
        ui.scroll("find-list", view, n as f32 * row + 4., |ui, c| {
            let first = ((view.y - c.y) / row).max(0.) as usize;
            for (i, h) in self
                .find
                .hits
                .iter()
                .enumerate()
                .skip(first)
                .take((view.h / row) as usize + 2)
            {
                let q = rect(c.x, c.y + i as f32 * row, c.w - 12., row - 2.);
                let id = ui.id(("hit", i));
                let o = ui.interact(id, q, Role::Button, &h.around.concat(), true);
                if now == Some(i) {
                    ui.p.round(q, 6., ui.t.accent_soft)
                } else if o.hovered {
                    ui.p.round(q, 6., ui.t.paper3)
                }
                if o.focused {
                    ui.p.round_stroke(q, 6., ui.t.accent, 2.)
                }
                let (a, b) = q.inset(8., 3.).top(18.);
                let page = if ar {
                    format!("صفحة {}", digits(h.page + 1, true))
                } else {
                    format!("Page {}", h.page + 1)
                };
                ui.label(a, &page, 11.5, 400, ui.t.ink3, Align::Start);
                ui.label(b, &h.around.concat(), 13., 400, ui.t.ink, Align::Start);
                if o.clicked {
                    go = Some(i)
                }
            }
        });
        if let Some(i) = go {
            self.show_hit(i);
            ui.again()
        }
    }
    fn show_hit(&mut self, i: usize) {
        let Some(h) = self.find.hits.get(i) else {
            return;
        };
        let (page, r) = (h.page, h.rects.first().copied().unwrap_or_default());
        self.find.now = Some(i);
        self.reveal(page, r)
    }
    /// Searches a few pages per frame so typing stays smooth in long documents.
    pub fn search_step(&mut self, ui: &mut Ui) {
        if !self.side.open || self.side.tab != 2 || self.find.query.text.trim().is_empty() {
            self.find.hits.clear();
            (self.find.now, self.find.key) = (None, None);
            return;
        }
        let key = (self.find.query.text.clone(), self.st.rev);
        if self.find.key.as_ref() != Some(&key) {
            if self.find.key.as_ref().is_some_and(|k| k.0 == key.0) && self.find.again.is_none() {
                self.find.again = self.find.now
            }
            self.find.folded = fold(key.0.trim()).0;
            self.find.key = Some(key);
            self.find.hits.clear();
            self.find.now = None;
            self.find.next = 0;
            ui.again()
        }
        let start = Instant::now();
        let before = self.find.hits.len();
        while self.find.next < self.st.pages.len() && self.find.hits.len() < MOST_HITS {
            self.search_page(self.find.next);
            self.find.next += 1;
            if start.elapsed() > Duration::from_millis(8) {
                break;
            }
        }
        if self.find.hits.len() >= MOST_HITS {
            self.find.next = self.st.pages.len()
        }
        let done = self.find.next >= self.st.pages.len();
        if self.find.now.is_none() && !self.find.hits.is_empty() {
            let n = self.find.hits.len();
            match self.find.again {
                // After a change, stay at the same place without scrolling away.
                Some(i) if n > i || done => {
                    self.find.again = None;
                    self.find.now = Some(i.min(n - 1));
                    ui.again()
                }
                Some(_) => {}
                None => {
                    let i = self.find.hits.iter().position(|h| h.page >= self.view.page);
                    if let Some(i) = i.or(done.then_some(0)) {
                        self.show_hit(i);
                        ui.again()
                    }
                }
            }
        }
        if !done || before != self.find.hits.len() {
            ui.wake(1)
        }
    }
    fn search_page(&mut self, page: usize) {
        let p = self.st.pages[page].clone();
        if let Some(t) = self.page_text(page) {
            for r in find(&t.text, &self.find.folded) {
                let rects = t.rects(r.clone());
                if rects.first().is_some_and(|q| !self.gone(&p, q.center())) {
                    self.find.hits.push(Hit {
                        page,
                        rects,
                        around: around(&t.text, &r),
                        range: r,
                        obj: None,
                    })
                }
            }
        }
        for o in p
            .objs
            .iter()
            .filter(|o| o.kind.typed() && !o.text.is_empty())
        {
            let found = find(&o.text, &self.find.folded);
            if found.is_empty() {
                continue;
            }
            let (l, at) = draw::text_of(o, &o.text);
            let m = o.matrix();
            for r in found {
                self.find.hits.push(Hit {
                    page,
                    rects: l
                        .range_rects(r.clone())
                        .iter()
                        .map(|q| map_rect(&m, q.offset(at.x, at.y)))
                        .collect(),
                    around: around(&o.text, &r),
                    range: r,
                    obj: Some(o.id),
                })
            }
        }
    }
    /// Replaces matches. Page text is lifted line by line, so the rest of a paragraph stays put.
    fn replace(&mut self, which: Vec<usize>, cx: &mut Cx) {
        let with = self.find.with.text.clone();
        let mut lines: Vec<(usize, Range<usize>, Vec<Range<usize>>)> = vec![];
        let mut objs: Vec<(u64, Vec<Range<usize>>)> = vec![];
        for h in which.iter().filter_map(|i| self.find.hits.get(*i)) {
            if let Some(id) = h.obj {
                match objs.last_mut() {
                    Some(l) if l.0 == id => l.1.push(h.range.clone()),
                    _ => objs.push((id, vec![h.range.clone()])),
                }
                continue;
            }
            let Some(t) = self.page_text(h.page) else {
                continue;
            };
            let on = |l: &crate::textmap::Line| {
                l.bytes.start < h.range.end && h.range.start < l.bytes.end
            };
            let Some(a) = t.lines.iter().position(on) else {
                continue;
            };
            let b = t.lines.iter().rposition(on).unwrap_or(a) + 1;
            match lines.last_mut() {
                Some(l) if l.0 == h.page && a < l.1.end && l.1.start < b => {
                    l.1 = l.1.start.min(a)..l.1.end.max(b);
                    l.2.push(h.range.clone())
                }
                _ => lines.push((h.page, a..b, vec![h.range.clone()])),
            }
        }
        let (mut done, mut skipped, mut covered) = (0, 0, false);
        let mut fresh = vec![];
        for (page, at, ranges) in lines {
            let Some(t) = self.page_text(page) else {
                continue;
            };
            let part = &t.lines[at.clone()];
            let made = if part.iter().any(|l| l.lost) {
                None
            } else {
                self.lift(page, at.clone())
            };
            let Some(mut o) = made else {
                skipped += ranges.len();
                continue;
            };
            let (from, to) = (part[0].bytes.start, part[part.len() - 1].bytes.end);
            let mut s = String::new();
            let mut pos = from;
            for r in &ranges {
                s.push_str(t.slice(pos..r.start.max(pos)));
                s.push_str(&with);
                pos = r.end.max(pos)
            }
            s.push_str(t.slice(pos.min(to)..to));
            done += ranges.len();
            let old = o.rect();
            let end = o.rtl() || o.style.align == Align::Right;
            o.text = s.trim_end_matches('\n').to_owned();
            draw::fit(&mut o);
            if o.style.align == Align::Center {
                o.x = old.center().x - o.w / 2.
            } else if end {
                o.x = old.right() - o.w
            }
            covered |= o.replaces.as_ref().is_some_and(|r| r.covered);
            fresh.push((page, o))
        }
        done += objs.iter().map(|o| o.1.len()).sum::<usize>();
        if done > 0 {
            self.change(0, |s| {
                for (page, o) in fresh {
                    if let Some(p) = s.page_mut(page) {
                        p.objs.push(Arc::new(o))
                    }
                }
                for (id, ranges) in &objs {
                    s.edit(*id, |o| {
                        for r in ranges.iter().rev() {
                            o.text.replace_range(r.clone(), &with)
                        }
                        draw::fit(o)
                    })
                }
            })
        }
        let mut s = if cx.ar {
            format!("عدد المواضع المستبدلة {}.", digits(done, true))
        } else {
            format!(
                "Replaced {done} {}.",
                if done == 1 { "match" } else { "matches" }
            )
        };
        if skipped > 0 {
            s += &if cx.ar {
                format!(" نص غير مقروء تُرك كما هو: {}.", digits(skipped, true))
            } else {
                format!(" Unreadable text left as it is: {skipped}.")
            }
        }
        if covered {
            s.push(' ');
            s += cx.tr(
                "Some original text could not be removed, so it was covered.",
                "تعذّرت إزالة بعض النص الأصلي، لذلك غُطِّي.",
            )
        }
        cx.toast(s)
    }
}
