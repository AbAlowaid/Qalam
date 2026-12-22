//! The Daftar editor: its state, selection and scrolling.
mod bars;
mod cell;
mod clip;
mod cmd;
mod dialogs;
mod files;
mod filter;
mod format;
mod grid;
mod objects;
mod print;
mod templates;
#[cfg(test)]
mod tests;
mod view;

pub use files::{open, OPENS};
pub use templates::{build as template, LIST as TEMPLATES};

use crate::engine::book::Book;
use crate::engine::cf::Rules;
use crate::engine::doc::Doc;
use crate::engine::edit::Clip;
use crate::engine::sheet::*;
use crate::engine::value::*;
use std::collections::HashMap;
use std::sync::Arc;
use view::{Geo, Texts};
use warraq_ui::editor::*;
use warraq_ui::theme::Point;
use warraq_ui::theme::*;
use warraq_ui::ui::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Sel {
    /// The last range is the one being changed. It holds the active cell.
    pub ranges: Vec<Range>,
    pub at: Cell,
    /// The fixed and the moving corner of the last range.
    pub anchor: Cell,
    pub head: Cell,
}
impl Default for Sel {
    fn default() -> Self {
        Sel {
            ranges: vec![range(0, 0, 0, 0)],
            at: cell(0, 0),
            anchor: cell(0, 0),
            head: cell(0, 0),
        }
    }
}
impl Sel {
    pub fn last(&self) -> Range {
        *self.ranges.last().unwrap_or(&Range::from(self.at))
    }
    pub fn has(&self, r: u32, c: u32) -> bool {
        self.ranges.iter().any(|g| g.has(r, c))
    }
}
#[derive(Clone, Debug)]
pub struct View {
    pub sel: Sel,
    pub x: f64,
    pub y: f64,
    pub zoom: f32,
}
/// Cells on the clipboard, with where they came from.
pub struct Copied {
    pub clip: Clip,
    pub sheet: u32,
    pub range: Range,
    pub cut: bool,
    /// The text that was put on the clipboard. Another program's copy replaces it.
    pub text: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Drag {
    #[default]
    None,
    Cells,
    Cols,
    Rows,
    /// Heading border: rows or columns, the line, and its size so far.
    Size {
        rows: bool,
        line: u32,
        size: f32,
    },
    Fill(Range),
    Move {
        grab: Cell,
        to: Range,
    },
    /// Choosing cells for a formula.
    Point,
    /// Selecting text in the open cell.
    Text,
    /// A finger moving the sheet, with the last position.
    Pan {
        from: Point,
        moved: bool,
    },
    Object {
        id: u32,
        handle: Option<u8>,
        start: Rect,
        now: Rect,
    },
}
pub struct Daftar {
    pub doc: Doc,
    pub views: HashMap<u32, View>,
    pub edit: Option<cell::Edit>,
    pub drag: Drag,
    pub copied: Option<Copied>,
    /// Formats waiting to be painted, and whether they stay after one use.
    pub brush: Option<(Clip, bool)>,
    pub dialog: Option<dialogs::Dialog>,
    pub find: Option<dialogs::Find>,
    /// The selected chart or picture.
    pub object: Option<u32>,
    pub chart_panel: bool,
    pub menu: Option<Menu>,
    pub popup: Option<filter::Popup>,
    pub rename: Option<(u32, warraq_ui::edit::TextEdit)>,
    pub tab_drag: Option<(u32, f32)>,
    pub name_box: Option<warraq_ui::edit::TextEdit>,
    pub bar: bool,
    pub bar_tall: bool,
    pub formulas: bool,
    pub texts: Texts,
    pub images: HashMap<u32, Option<warraq_ui::gfx::Image>>,
    pub plans: HashMap<u32, (u64, f32, f32, bool, warraq_chart::Plan)>,
    rules: Option<(u64, u32, Rules)>,
    pub stats: Option<(u64, u32, Sel, Stats)>,
    /// The format of the opened file.
    pub ext: &'static str,
    /// Something was lost when the file was opened and is shown once.
    pub refocus: bool,
    pub area: Rect,
    pub sheet_scroll: f32,
    /// The cell Tab led to, and the column where that row of typing began.
    pub tabbed: Option<(Cell, u32)>,
    /// Print every sheet instead of the open one.
    pub print_all: bool,
    pub ar: bool,
}
/// Popup menus the grid opens at the pointer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Menu {
    Cells,
    Rows,
    Cols,
    Sheet(u32),
    Sheets,
    Object,
    List,
    Stats,
    Names,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub count: u64,
    pub nums: u64,
    pub sum: f64,
    pub min: f64,
    pub max: f64,
}

impl Daftar {
    pub fn new(doc: Doc, ext: &'static str, ar: bool) -> Daftar {
        let mut d = Daftar {
            views: HashMap::new(),
            edit: None,
            drag: Drag::None,
            copied: None,
            brush: None,
            dialog: None,
            find: None,
            object: None,
            chart_panel: false,
            menu: None,
            popup: None,
            rename: None,
            tab_drag: None,
            name_box: None,
            bar: true,
            bar_tall: false,
            formulas: false,
            texts: Texts::default(),
            images: HashMap::new(),
            plans: HashMap::new(),
            rules: None,
            stats: None,
            ext,
            refocus: true,
            area: rect(0., 0., 1000., 600.),
            sheet_scroll: 0.,
            tabbed: None,
            print_all: false,
            ar,
            doc,
        };
        let b = &d.doc.book;
        if b.sheets.get(b.active).is_none_or(|s| s.hidden) {
            d.doc.book.active = d
                .doc
                .book
                .sheets
                .iter()
                .position(|s| !s.hidden)
                .unwrap_or(0);
        }
        d
    }
    pub fn book(&self) -> &Book {
        &self.doc.book
    }
    pub fn i(&self) -> usize {
        self.doc.book.active
    }
    pub fn sheet(&self) -> &Arc<Sheet> {
        &self.doc.book.sheets[self.doc.book.active]
    }
    pub fn view(&mut self) -> &mut View {
        let s = self.sheet();
        let (id, zoom) = (s.id, s.zoom);
        self.views.entry(id).or_insert_with(|| View {
            sel: Sel::default(),
            x: 0.,
            y: 0.,
            zoom,
        })
    }
    pub fn sel(&self) -> Sel {
        self.views
            .get(&self.sheet().id)
            .map(|v| v.sel.clone())
            .unwrap_or_default()
    }
    pub fn at(&self) -> Cell {
        self.views
            .get(&self.sheet().id)
            .map_or(cell(0, 0), |v| v.sel.at)
    }
    pub fn zoom(&self) -> f32 {
        let s = self.sheet();
        self.views.get(&s.id).map_or(s.zoom, |v| v.zoom)
    }
    pub fn geo(&self) -> Geo {
        let s = self.sheet();
        let v = self.views.get(&s.id);
        Geo::new(
            s,
            self.area,
            v.map_or((0., 0.), |v| (v.x, v.y)),
            self.zoom(),
        )
    }
    pub fn rules(&mut self) -> &Rules {
        let (rev, id, i) = (self.doc.revision(), self.sheet().id, self.i());
        if self.rules.as_ref().is_none_or(|r| r.0 != rev || r.1 != id) {
            self.rules = Some((rev, id, Rules::new(&self.doc.book, i)));
        }
        &self.rules.as_ref().expect("just built").2
    }
    pub fn go_sheet(&mut self, i: usize) {
        if i < self.doc.book.sheets.len() && i != self.i() {
            self.doc.book.active = i;
            self.object = None;
            self.popup = None;
            self.drag = Drag::None;
            self.doc.seal();
        }
        self.refocus = true;
    }
    /// Runs a change to the open sheet as one undo step.
    pub fn change<T>(&mut self, f: impl FnOnce(&mut Book, usize) -> T) -> T {
        let i = self.i();
        self.doc.edit(|b| f(b, i))
    }

    pub fn select(&mut self, at: Cell) {
        let g = self.sheet().block(at.r, at.c);
        self.object = None;
        self.view().sel = Sel {
            ranges: vec![g],
            at: g.start(),
            anchor: g.start(),
            head: g.start(),
        };
        self.doc.seal();
    }
    pub fn select_range(&mut self, g: Range) {
        let g = self.sheet().expand(g);
        self.object = None;
        // The active cell is the first one that can be seen.
        self.view().sel = Sel {
            ranges: vec![g],
            at: g.start(),
            anchor: g.start(),
            head: g.end(),
        };
        self.doc.seal();
    }
    /// Starts another range beside the ones already selected.
    pub fn add_range(&mut self, g: Range, at: Cell) {
        let g = self.sheet().expand(g);
        let s = &mut self.view().sel;
        s.ranges.push(g);
        (s.at, s.anchor, s.head) = (at, g.start(), g.end());
    }
    pub fn extend(&mut self, to: Cell) {
        let anchor = self.sel().anchor;
        let g = self.sheet().expand(Range::between(anchor, to));
        let s = &mut self.view().sel;
        s.head = to;
        if let Some(l) = s.ranges.last_mut() {
            *l = g;
        }
    }
    /// The cell reached by moving from `from`, passing hidden lines and the rest of a merged cell.
    pub fn step(&self, from: Cell, dr: i32, dc: i32) -> Cell {
        let s = self.sheet();
        let g = s.block(from.r, from.c);
        let r = match dr {
            0 => from.r,
            1.. => s.heights.next_visible(g.r2).unwrap_or(from.r),
            _ => s.heights.prev_visible(g.r1).unwrap_or(from.r),
        };
        let c = match dc {
            0 => from.c,
            1.. => s.widths.next_visible(g.c2).unwrap_or(from.c),
            _ => s.widths.prev_visible(g.c1).unwrap_or(from.c),
        };
        cell(r, c)
    }
    /// The end of the block of filled cells in one direction, as Ctrl and an arrow go.
    pub fn jump(&self, from: Cell, dr: i32, dc: i32) -> Cell {
        let s = self.sheet();
        let (er, ec) = s.extent();
        let full = |c: Cell| !s.value(c.r, c.c).is_empty() || s.formula(c.r, c.c).is_some();
        let edge = cell(
            if dr > 0 {
                MAX_ROWS - 1
            } else if dr < 0 {
                0
            } else {
                from.r
            },
            if dc > 0 {
                MAX_COLS - 1
            } else if dc < 0 {
                0
            } else {
                from.c
            },
        );
        let past = |c: Cell| (dr > 0 && c.r >= er) || (dc > 0 && c.c >= ec);
        let next = |c: Cell| self.step(c, dr, dc);
        let mut at = next(from);
        if at == from || past(at) {
            return if past(from) || past(at) { edge } else { from };
        }
        let running = full(from) && full(at);
        loop {
            let n = next(at);
            if running {
                if n == at || !full(n) {
                    return at;
                }
            } else {
                if full(at) {
                    return at;
                }
                if n == at || past(n) {
                    return edge;
                }
            }
            at = n;
        }
    }
    /// Moves the active cell, or the moving corner of the selection.
    pub fn go(&mut self, to: Cell, extend: bool) {
        if extend {
            self.extend(to);
        } else {
            self.select(to);
        }
        self.reveal(to);
    }
    /// Moves on after Enter or Tab. Enter after a row filled with Tab returns to its first column.
    pub fn advance_from(&mut self, enter: bool, back: bool) {
        let at = self.at();
        let began = self
            .tabbed
            .take()
            .filter(|t| t.0 == at && !back)
            .map(|t| t.1);
        let by = if back { -1 } else { 1 };
        match (enter, began) {
            (true, Some(c)) => self.go(self.step(cell(at.r, c), 1, 0), false),
            (true, None) => self.advance(by, 0),
            _ => {
                self.advance(0, by);
                self.tabbed = Some((self.at(), began.unwrap_or(at.c)));
            }
        }
    }
    /// Steps through the selected cells, or to the neighbour when only one is selected.
    pub fn advance(&mut self, dr: i32, dc: i32) {
        let sel = self.sel();
        let g = sel.last();
        if sel.ranges.len() == 1 && (g.is_cell() || g == self.sheet().block(sel.at.r, sel.at.c)) {
            let to = self.step(sel.at, dr, dc);
            return self.go(to, false);
        }
        let k = sel
            .ranges
            .iter()
            .position(|g| g.has(sel.at.r, sel.at.c))
            .unwrap_or(0);
        let g = sel.ranges[k];
        let n = sel.ranges.len();
        let fwd = dr + dc > 0;
        let to = self.step(sel.at, dr, dc);
        let other = &sel.ranges[if fwd { (k + 1) % n } else { (k + n - 1) % n }];
        let next = if g.has(to.r, to.c) && to != sel.at {
            to
        } else if dr != 0 {
            let c = if fwd {
                sel.at.c + 1
            } else {
                sel.at.c.wrapping_sub(1)
            };
            match (c >= g.c1 && c <= g.c2, fwd) {
                (true, true) => cell(g.r1, c),
                (true, false) => cell(g.r2, c),
                (_, true) => other.start(),
                _ => other.end(),
            }
        } else {
            let r = if fwd {
                sel.at.r + 1
            } else {
                sel.at.r.wrapping_sub(1)
            };
            match (r >= g.r1 && r <= g.r2, fwd) {
                (true, true) => cell(r, g.c1),
                (true, false) => cell(r, g.c2),
                (_, true) => other.start(),
                _ => other.end(),
            }
        };
        self.view().sel.at = next;
        self.reveal(next);
    }
    /// Scrolls just enough to show a cell.
    pub fn reveal(&mut self, at: Cell) {
        let s = self.sheet().clone();
        let g = self.geo();
        let block = s.block(at.r, at.c);
        let cells = g.cells();
        let (vw, vh) = ((cells.w / g.z) as f64 - g.fx, (cells.h / g.z) as f64 - g.fy);
        let fit = |pos: f64, z: &Sizes, a: u32, b: u32, frozen: u32, view: f64| {
            if a < frozen {
                return pos;
            }
            let base = z.offset(frozen);
            let (from, to) = (z.offset(a) - base, z.offset(b) + z.get(b) as f64 - base);
            if from < pos || to - from > view {
                from
            } else if to > pos + view {
                to - view
            } else {
                pos
            }
        };
        let (x, y) = (
            fit(g.x, &s.widths, block.c1, block.c2, s.freeze.c, vw),
            fit(g.y, &s.heights, block.r1, block.r2, s.freeze.r, vh),
        );
        let v = self.view();
        (v.x, v.y) = (x.max(0.), y.max(0.));
    }
    pub fn scroll_by(&mut self, dx: f64, dy: f64) {
        let s = self.sheet().clone();
        let v = self.view();
        v.x = (v.x + dx).clamp(
            0.,
            (s.widths.total() - s.widths.offset(s.freeze.c) - 60.).max(0.),
        );
        v.y = (v.y + dy).clamp(
            0.,
            (s.heights.total() - s.heights.offset(s.freeze.r) - 60.).max(0.),
        );
    }
    /// Changes the zoom and keeps the cell at `about` in place.
    pub fn set_zoom(&mut self, z: f32, about: Option<Point>) {
        let z = z.clamp(0.25, 4.);
        let g = self.geo();
        let c = g.cells();
        let p = about.filter(|p| c.contains(*p)).unwrap_or(if g.rtl {
            pt(c.right(), c.y)
        } else {
            pt(c.x, c.y)
        });
        let (ax, ay) = ((g.along(p.x) - g.hw) as f64, (p.y - c.y) as f64);
        let k = 1. / g.z as f64 - 1. / z as f64;
        self.view().zoom = z;
        let (fw, fh) = g.frozen();
        self.scroll_by(
            if ax > fw as f64 { ax * k } else { 0. },
            if ay > fh as f64 { ay * k } else { 0. },
        );
    }
    /// The selected ranges cut down to the used part of the sheet, for work that visits each cell.
    pub fn used(&self) -> Vec<Range> {
        let s = self.sheet();
        self.sel()
            .ranges
            .iter()
            .filter_map(|g| {
                if g.whole_cols() || g.whole_rows() {
                    s.clamp(*g)
                } else {
                    Some(*g)
                }
            })
            .collect()
    }
    /// The filled block around the active cell when a single cell is selected.
    pub fn region(&self) -> Range {
        let sel = self.sel();
        let g = sel.last();
        let s = self.sheet();
        if !g.is_cell() {
            return s.clamp(g).unwrap_or(g);
        }
        if let Some(t) = self.book().table_at(s.id, g.r1, g.c1) {
            return t.range;
        }
        let full = |r1: u32, c1: u32, r2: u32, c2: u32| {
            let mut any = false;
            s.each_value(range(r1, c1, r2, c2), |_, _, v| {
                any |= !v.is_empty();
                !any
            });
            any
        };
        let (er, ec) = s.extent();
        let mut g = g;
        loop {
            let before = g;
            if g.r1 > 0 && full(g.r1 - 1, g.c1.saturating_sub(1), g.r1 - 1, g.c2 + 1) {
                g.r1 -= 1;
            }
            // Downwards is the long way, so it goes faster while the block continues.
            let mut n = 1;
            while g.r2 + 1 < er && full(g.r2 + 1, g.c1.saturating_sub(1), g.r2 + 1, g.c2 + 1) {
                g.r2 += 1;
                n += 1;
                if n > 4096 {
                    break;
                }
            }
            if g.c1 > 0 && full(g.r1.saturating_sub(1), g.c1 - 1, g.r2 + 1, g.c1 - 1) {
                g.c1 -= 1;
            }
            if g.c2 + 1 < ec && full(g.r1.saturating_sub(1), g.c2 + 1, g.r2 + 1, g.c2 + 1) {
                g.c2 += 1;
            }
            if g == before {
                return g;
            }
        }
    }
    pub fn stats(&mut self) -> Stats {
        let (rev, id, sel) = (self.doc.revision(), self.sheet().id, self.sel());
        if let Some((r, i, s, v)) = &self.stats {
            if *r == rev && *i == id && s.ranges == sel.ranges {
                return *v;
            }
        }
        let s = self.sheet();
        let mut v = Stats {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            ..Default::default()
        };
        for (k, g) in sel.ranges.iter().enumerate() {
            s.each_value(*g, |r, c, x| {
                if !sel.ranges[..k].iter().any(|o| o.has(r, c))
                    && !s.heights.hidden(r)
                    && !x.is_empty()
                {
                    v.count += 1;
                    if let Value::Num(n) = x {
                        v.nums += 1;
                        v.sum += n;
                        v.min = v.min.min(*n);
                        v.max = v.max.max(*n);
                    }
                }
                true
            });
        }
        self.stats = Some((rev, id, sel, v));
        v
    }
    pub fn close_edit_for_command(&mut self, cx: &mut Cx) -> bool {
        self.edit.is_none() || self.commit(cx)
    }
}

impl Editor for Daftar {
    fn tool(&self) -> Tool {
        Tool::Daftar
    }
    fn ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        self.ar = ui.ar;
        self.texts.tick();
        ui.p.fill(area, ui.t.paper);
        let (tools, rest) = area.top(40.);
        self.toolbar(ui, tools, cx);
        let (foot, rest) = rest.bottom_strip(32.);
        let rest = if self.bar {
            let tall = if self.bar_tall { 96. } else { 38. };
            let (bar, rest) = rest.top(tall);
            self.formula_bar(ui, bar, cx);
            rest
        } else {
            rest
        };
        let rest = if self.chart_panel && self.object.is_some() && rest.w > 560. {
            let (panel, rest) = rest.end(270., ui.ar);
            self.object_panel(ui, panel, cx);
            rest
        } else {
            rest
        };
        self.area = rest;
        self.grid(ui, rest, cx);
        self.footer(ui, foot, cx);
        self.popups(ui, cx);
        self.dialogs(ui, cx);
    }
    fn menus(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        self.menu_list(ar)
    }
    fn command(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool {
        self.run(cmd, arg, cx)
    }
    fn revision(&self) -> u64 {
        self.doc.revision()
    }
    fn formats(&self) -> Vec<Format> {
        files::formats(self.ar)
    }
    fn save(&mut self, ext: &str) -> Result<SaveJob, String> {
        self.save_as(ext)
    }
    fn losses(&self, ar: bool) -> Vec<String> {
        files::losses(self, ar)
    }
    fn pages(&self) -> Option<Box<dyn Pages>> {
        print::pages(self)
    }
    fn picked(&mut self, tag: &str, path: std::path::PathBuf, bytes: Vec<u8>, cx: &mut Cx) {
        if tag == "picture" {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_lowercase();
            self.add_picture(&ext, bytes, cx);
        }
    }
    fn dropped(&mut self, ext: &str, bytes: &[u8], cx: &mut Cx) -> bool {
        matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp") && {
            self.add_picture(ext, bytes.to_vec(), cx);
            true
        }
    }
    fn suspend(&mut self) {
        self.texts.clear();
        self.images.clear();
        self.plans.clear();
        self.rules = None;
    }
    fn view_state(&self) -> String {
        let s = self.sheet();
        let v = self.views.get(&s.id);
        let (x, y) = v.map_or((0., 0.), |v| (v.x, v.y));
        format!(
            "{};{};{x};{y};{}",
            self.i(),
            self.sel().last().name(),
            self.zoom()
        )
    }
    fn restore_view(&mut self, s: &str) {
        let p: Vec<&str> = s.split(';').collect();
        let [i, sel, x, y, zoom] = p[..] else { return };
        if let Some(i) = i
            .parse::<usize>()
            .ok()
            .filter(|i| self.book().sheets.get(*i).is_some_and(|s| !s.hidden))
        {
            self.doc.book.active = i;
            if let Some(g) = parse_range(sel) {
                self.select_range(g);
            }
            let v = self.view();
            v.zoom = zoom
                .parse()
                .ok()
                .filter(|z| (0.25..=4.).contains(z))
                .unwrap_or(v.zoom);
            let num = |t: &str| {
                t.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.)
                    .unwrap_or(0.)
            };
            self.scroll_by(num(x), num(y));
        }
    }
    fn plain_text(&self) -> String {
        let b = self.book();
        let mut out = String::new();
        for s in b.sheets.iter() {
            let mut n = 0;
            s.each_value(range(0, 0, MAX_ROWS - 1, MAX_COLS - 1), |r, c, _| {
                out.push_str(&b.text(s, r, c));
                out.push('\n');
                n += 1;
                n < 200_000
            });
        }
        out
    }
}
