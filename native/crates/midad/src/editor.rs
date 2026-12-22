//! Editor state and every change to the document. Drawing and input are in `view`, commands in `commands`.
use crate::{
    build::*, clip, dialogs::Dialog, find::Find, layout::*, model::*, ops, paint, spell::Spell,
};
use std::{ops::Range, sync::Arc, time::Instant};
use warraq_ui::{
    edit::*,
    editor::Cx,
    text::{first_strong, Align, Style},
    theme::*,
};
#[derive(Clone)]
pub struct Snap {
    pub doc: Doc,
    story: Story,
    sel: (At, At),
    rev: u64,
}
/// A pointer gesture. Nothing is committed until release, except text selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Drag {
    #[default]
    None,
    /// Selection grows by characters, words or paragraphs around the first press.
    Text {
        unit: u8,
        from: (At, At),
    },
    /// A finger moves the page. A tap places the caret.
    Pan {
        scroll: Point,
        moved: bool,
    },
    Size {
        at: At,
        corner: usize,
        start: Rect,
        now: Rect,
    },
    MovePic {
        at: At,
        grab: Point,
        start: Rect,
        now: Rect,
        on: bool,
    },
    Column {
        table: Path,
        edge: usize,
        from: f32,
        now: f32,
    },
    Row {
        table: Path,
        row: usize,
        from: f32,
        now: f32,
        h: f32,
    },
    Ruler {
        part: Part,
        now: f32,
        off: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    MarginStart,
    MarginEnd,
    First,
    Start,
    End,
    Tab(usize),
}
pub struct Midad {
    pub doc: Doc,
    pub story: Story,
    pub anchor: At,
    pub head: At,
    /// Style for the next typed text after a change without a selection.
    pub pending: Option<Style>,
    pub goal: Option<f32>,
    pub rev: u64,
    pub last_rev: u64,
    pub hist: History<Snap>,
    pub notes: crate::files::Notes,
    pub ext: String,
    // View.
    pub eng: Engine,
    pub pages: Pages,
    /// What the screen shows: the document plus text being composed.
    pub shown: Doc,
    pub dirty: bool,
    pub compose: String,
    pub budget: u32,
    pub zoom: f32,
    pub fit: bool,
    pub scroll: Point,
    pub view: Rect,
    pub web: bool,
    pub ruler: bool,
    pub reveal: bool,
    /// Page of the caret, for headers that repeat.
    pub near: usize,
    pub img: paint::Images,
    pub blink: Instant,
    pub drag: Drag,
    pub crop: bool,
    pub painter: Option<(Style, PFmt)>,
    pub find: Option<Find>,
    pub dialog: Option<Dialog>,
    pub panel: Panel,
    pub panel_w: f32,
    pub spell: Spell,
    pub words: (u64, usize),
    pub focus: bool,
    pub ar: bool,
    pub picking: bool,
    pub visible_words: Vec<Arc<Para>>,
    pub outline: (u64, Vec<(Path, u8, String)>),
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Panel {
    #[default]
    None,
    Outline,
    Comments,
}
/// What the toolbar and menus show for the selection.
#[derive(Clone)]
pub struct Look {
    pub style: Style,
    pub res: PRes,
    pub id: Arc<str>,
    pub cell: bool,
    pub cells: bool,
    pub merged: bool,
    pub valign: u8,
    pub list: Option<Arc<str>>,
    pub picture: Option<(At, u32)>,
    pub link: Option<Arc<str>>,
}
impl Midad {
    pub fn new(doc: Doc, ext: &str, notes: crate::files::Notes) -> Midad {
        let head = At {
            path: first_para(&doc.body),
            byte: 0,
        };
        Midad {
            shown: doc.clone(),
            ar: doc.ar,
            doc,
            story: Story::Body,
            anchor: head.clone(),
            head,
            pending: None,
            goal: None,
            rev: 0,
            last_rev: 0,
            hist: History::default(),
            notes,
            ext: ext.into(),
            eng: Engine::default(),
            pages: Pages::default(),
            dirty: true,
            compose: String::new(),
            budget: 12,
            zoom: 1.,
            fit: false,
            scroll: pt(0., 0.),
            view: rect(0., 0., 800., 600.),
            web: false,
            ruler: true,
            reveal: false,
            near: 0,
            img: Default::default(),
            blink: Instant::now(),
            drag: Drag::None,
            crop: false,
            painter: None,
            find: None,
            dialog: None,
            panel: Panel::None,
            panel_w: 230.,
            spell: Spell::default(),
            words: (u64::MAX, 0),
            focus: true,
            picking: false,
            visible_words: vec![],
            outline: (u64::MAX, vec![]),
        }
    }
    // ---- reading ----
    pub fn blocks(&self) -> &[Block] {
        self.doc.story(self.story)
    }
    pub fn para_at(&self, p: &[u32]) -> Option<&Arc<Para>> {
        para(self.blocks(), p)
    }
    pub fn sel(&self) -> (At, At) {
        if self.anchor <= self.head {
            (self.anchor.clone(), self.head.clone())
        } else {
            (self.head.clone(), self.anchor.clone())
        }
    }
    pub fn has_sel(&self) -> bool {
        self.anchor != self.head
    }
    pub fn span(&self) -> ops::Span {
        ops::span(self.blocks(), &self.anchor, &self.head)
    }
    /// Paragraph paths and ranges of the selection, or the whole caret paragraph with an empty range.
    pub fn paras(&self) -> Vec<(Path, Range<usize>)> {
        if self.has_sel() {
            ops::span_paras(self.blocks(), &self.span())
        } else {
            vec![(self.head.path.clone(), self.head.byte..self.head.byte)]
        }
    }
    /// Innermost table around the caret with the row and cell.
    pub fn table_at(&self) -> Option<(Path, usize, usize)> {
        let p = &self.head.path;
        let k = p.len().checked_sub(3)?;
        (k > 0).then(|| (p[..k].to_vec(), p[k] as usize, p[k + 1] as usize))
    }
    /// Table, rows and grid columns the table commands act on.
    pub fn cells(&self) -> Option<(Path, (usize, usize), (usize, usize))> {
        if let ops::Span::Cells { table, rows, cols } = self.span() {
            return Some((table, rows, cols));
        }
        let (t, r, c) = self.table_at()?;
        let tb = table(self.blocks(), &t)?;
        let g = ops::col_of(tb.rows.get(r)?, c);
        Some((t, (r, r), (g, g + tb.rows[r].cells.get(c)?.span - 1)))
    }
    /// The picture that is selected on its own.
    pub fn picture(&self) -> Option<(At, u32)> {
        let (a, b) = self.sel();
        if a.path != b.path || b.byte != a.byte + 3 {
            return None;
        }
        let p = self.para_at(&a.path)?;
        if !p.text.get(a.byte..)?.starts_with(OBJ) {
            return None;
        }
        let id = p.style_at(b.byte).object;
        self.doc.picture(id)?;
        Some((a, id))
    }
    pub fn caret_style(&self) -> Style {
        if let Some(s) = &self.pending {
            return s.clone();
        }
        let (a, b) = self.sel();
        let Some(p) = self.para_at(&a.path) else {
            return self.doc.styles.fallback.latin.clone();
        };
        // A selection shows the style of its first character.
        let at = if a != b && a.byte < p.len() {
            next_char(&p.text, a.byte)
        } else {
            a.byte
        };
        let s = p.style_at(at);
        if s.object != 0 && !matches!(self.doc.obj(s.object).map(|o| &**o), Some(Obj::Ext { .. })) {
            // Beside an object, continue the text before it.
            let mut i = at;
            while i > 0 {
                i = prev_char(&p.text, i);
                if !p.text[i..].starts_with(OBJ) {
                    let s = p.style_at(next_char(&p.text, i));
                    return s.clone();
                }
            }
            let mut s = self
                .doc
                .styles
                .base(p.fmt.style_id(), self.doc.rtl_of(p))
                .clone();
            s.object = 0;
            return s;
        }
        s.clone()
    }
    pub fn look(&self) -> Look {
        let style = self.caret_style();
        let (a, _) = self.sel();
        let empty = Arc::new(empty(&self.doc, PFmt::default()));
        let p = self.para_at(&a.path).unwrap_or(&empty);
        let res = self.doc.resolve(p);
        let id = Arc::from(p.fmt.style_id());
        let list = res.list.and_then(|l| {
            self.doc
                .num(l.num)?
                .levels
                .get(l.lvl as usize)
                .map(|l| l.fmt.clone())
        });
        let tab = self.table_at();
        let cell = tab
            .as_ref()
            .and_then(|(t, r, c)| table(self.blocks(), t)?.rows.get(*r)?.cells.get(*c));
        Look {
            cell: tab.is_some(),
            cells: matches!(self.span(), ops::Span::Cells { .. }),
            merged: cell.is_some_and(|c| c.span > 1 || c.merge == VMerge::Start),
            valign: cell.map_or(0, |c| c.valign),
            picture: self.picture(),
            link: style.link.clone(),
            style,
            res,
            id,
            list,
        }
    }
    // ---- history ----
    pub fn snap(&self) -> Snap {
        Snap {
            doc: self.doc.clone(),
            story: self.story,
            sel: (self.anchor.clone(), self.head.clone()),
            rev: self.rev,
        }
    }
    pub fn touch(&mut self) {
        self.last_rev += 1;
        self.rev = self.last_rev;
        self.dirty = true;
        self.reveal = true;
        self.goal = None;
        self.blink = Instant::now()
    }
    /// Runs a change as one undo step. Equal non-zero keys in a row join.
    pub fn edit(&mut self, key: u64, f: impl FnOnce(&mut Self)) {
        self.compose.clear();
        let before = self.snap();
        f(self);
        self.hist.push(before, key);
        self.touch();
        self.fix()
    }
    fn restore(&mut self, s: Snap) {
        self.doc = s.doc;
        self.story = s.story;
        (self.anchor, self.head) = s.sel;
        self.rev = s.rev;
        self.pending = None;
        self.compose.clear();
        self.dirty = true;
        self.reveal = true;
        self.drag = Drag::None;
        self.fix()
    }
    pub fn undo(&mut self) {
        let now = self.snap();
        if let Ok(s) = self.hist.undo(now) {
            self.restore(s)
        }
    }
    pub fn redo(&mut self) {
        let now = self.snap();
        if let Ok(s) = self.hist.redo(now) {
            self.restore(s)
        }
    }
    /// Keeps the caret on text that exists.
    pub fn fix(&mut self) {
        if self.blocks().is_empty() {
            self.story = Story::Body
        }
        for k in 0..2 {
            let a = if k == 0 { &self.anchor } else { &self.head };
            let good = match self.para_at(&a.path) {
                Some(p) => {
                    let mut b = a.byte.min(p.len());
                    while !p.text.is_char_boundary(b) {
                        b -= 1
                    }
                    a.with(b)
                }
                None => {
                    let b = self.blocks();
                    let path = step_para(b, &a.path, false)
                        .filter(|p| para(b, p).is_some())
                        .unwrap_or_else(|| first_para(b));
                    let byte = para(b, &path).map_or(0, |p| p.len());
                    At { path, byte }
                }
            };
            if k == 0 {
                self.anchor = good
            } else {
                self.head = good
            }
        }
    }
    // ---- caret ----
    pub fn go(&mut self, at: At, extend: bool) {
        self.hist.seal();
        self.head = at;
        if !extend {
            self.anchor = self.head.clone()
        }
        self.pending = None;
        self.reveal = true;
        self.crop = false;
        self.blink = Instant::now()
    }
    pub fn step(&self, at: &At, fwd: bool, word: bool) -> At {
        let Some(p) = self.para_at(&at.path) else {
            return at.clone();
        };
        let to = match (fwd, word) {
            (true, false) if at.byte < p.len() => ops::next_stop(&self.doc, p, at.byte),
            (true, true) if at.byte < p.len() => next_word(&p.text, at.byte),
            (false, false) if at.byte > 0 => ops::prev_stop(&self.doc, p, at.byte),
            (false, true) if at.byte > 0 => prev_word(&p.text, at.byte),
            _ => {
                return match step_para(self.blocks(), &at.path, fwd) {
                    Some(path) => {
                        let byte = if fwd {
                            0
                        } else {
                            self.para_at(&path).map_or(0, |p| p.len())
                        };
                        At { path, byte }
                    }
                    None => at.clone(),
                }
            }
        };
        at.with(to)
    }
    /// Left and right are visual, so they follow the paragraph's direction.
    pub fn arrow(&mut self, right: bool, word: bool, extend: bool) {
        let rtl = self
            .para_at(&self.head.path)
            .is_some_and(|p| self.doc.rtl_of(p));
        let fwd = right != rtl;
        let to = if self.has_sel() && !extend && !word {
            let (a, b) = self.sel();
            if fwd {
                b
            } else {
                a
            }
        } else {
            self.step(&self.head, fwd, word)
        };
        self.goal = None;
        self.go(to, extend)
    }
    pub fn doc_edge(&mut self, end: bool, extend: bool) {
        let b = self.blocks();
        let path = if end { last_para(b) } else { first_para(b) };
        let byte = if end {
            para(b, &path).map_or(0, |p| p.len())
        } else {
            0
        };
        self.go(At { path, byte }, extend)
    }
    pub fn para_edge(&mut self, fwd: bool, extend: bool) {
        let mut at = self.head.clone();
        let len = self.para_at(&at.path).map_or(0, |p| p.len());
        if fwd {
            at = match step_para(self.blocks(), &at.path, true) {
                Some(path) => At { path, byte: 0 },
                None => at.with(len),
            }
        } else if at.byte > 0 {
            at.byte = 0
        } else if let Some(path) = step_para(self.blocks(), &at.path, false) {
            at = At { path, byte: 0 }
        }
        self.go(at, extend)
    }
    pub fn select_all(&mut self) {
        // Inside a cell, the first press selects the cell.
        let b = self.blocks();
        if let Some((mut t, r, c)) = self.table_at() {
            if let Some(cell) = table(b, &t).and_then(|t| t.rows.get(r)?.cells.get(c)) {
                let len = |p: &Path| para(&cell.blocks, p).map_or(0, |p| p.len());
                let (x, y) = (first_para(&cell.blocks), last_para(&cell.blocks));
                let end = len(&y);
                t.extend([r as u32, c as u32]);
                let a = At {
                    path: [&t[..], &x].concat(),
                    byte: 0,
                };
                let z = At {
                    path: [&t[..], &y].concat(),
                    byte: end,
                };
                if self.sel() != (a.clone(), z.clone()) && a != z {
                    self.go(a, false);
                    self.go(z, true);
                    self.reveal = false;
                    return;
                }
            }
        }
        self.doc_edge(false, false);
        self.doc_edge(true, true);
        self.reveal = false
    }
    pub fn word_range(&self, at: &At) -> (At, At) {
        let Some(p) = self.para_at(&at.path) else {
            return (at.clone(), at.clone());
        };
        let r = word_at(&p.text, at.byte);
        (at.with(r.start), at.with(r.end))
    }
    pub fn para_range(&self, at: &At) -> (At, At) {
        (
            at.with(0),
            at.with(self.para_at(&at.path).map_or(0, |p| p.len())),
        )
    }
    // ---- typing ----
    /// Moves a style to the base of the script being typed, keeping direct formatting.
    fn rescript(&self, id: &str, s: &mut Style, cs: bool) {
        let (from, to) = (self.doc.styles.base(id, !cs), self.doc.styles.base(id, cs));
        if s.family == from.family {
            s.family = to.family.clone()
        }
        if s.size == from.size {
            s.size = to.size
        }
        if s.weight == from.weight {
            s.weight = to.weight
        }
    }
    pub fn insert_text(&mut self, text: &str, key: u64) {
        let text = text.to_owned();
        self.edit(key, |e| {
            e.remove();
            let mut s = e.caret_style();
            e.pending = None;
            let Some(p) = e.para_at(&e.head.path) else {
                return;
            };
            if matches!(
                e.doc.obj(s.object).map(|o| &**o),
                Some(Obj::Ext { hidden: true, .. })
            ) {
                s.object = 0
            }
            // Typing at the end of a link continues as plain text.
            if s.link.is_some()
                && (e.head.byte == p.len()
                    || e.head.byte == 0
                    || p.style_at(next_char(&p.text, e.head.byte)).link != s.link)
            {
                let base = e.doc.styles.base(p.fmt.style_id(), false);
                s.link = None;
                s.color = base.color;
                s.underline = base.underline
            }
            let id = p.fmt.style_id().to_owned();
            let rtl = e.doc.rtl_of(p);
            let was = p.text[..e.head.byte]
                .chars()
                .rev()
                .find(|c| c.is_alphabetic())
                .map_or(rtl, is_cs);
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    e.head = ops::split(e.doc.story_mut(e.story), &e.head)
                }
                let mut at = 0;
                for (n, cs) in split_scripts(line, was) {
                    let mut s = s.clone();
                    if cs != was {
                        e.rescript(&id, &mut s, cs)
                    }
                    let part = &line[at..at + n];
                    e.head = ops::insert_text(e.doc.story_mut(e.story), &e.head, part, &s);
                    at += n
                }
            }
            e.anchor = e.head.clone()
        })
    }
    /// Deletes the selection without its own undo step.
    pub fn remove(&mut self) {
        if self.has_sel() {
            let s = self.span();
            if self.pending.is_none() && matches!(&s, ops::Span::Text { a, b, .. } if a.0 == b.0) {
                let st = ops::clean(&self.caret_style());
                let keep = self.caret_style().object;
                let ext = matches!(self.doc.obj(keep).map(|o| &**o), Some(Obj::Ext { .. }));
                self.pending = Some(Style {
                    object: if ext { keep } else { 0 },
                    ..st
                })
            }
            self.head = ops::delete(self.doc.story_mut(self.story), &s);
            self.anchor = self.head.clone();
            self.fix()
        }
    }
    pub fn enter(&mut self) {
        let list = self
            .para_at(&self.head.path)
            .filter(|p| p.is_empty() && !self.has_sel())
            .and_then(|p| self.doc.resolve(p).list);
        if let Some(l) = list {
            // An empty item steps out of the list.
            return self.edit(0, |e| {
                if l.lvl > 0 {
                    e.each_fmt(|f| {
                        f.list = Some(ListRef {
                            lvl: l.lvl - 1,
                            ..l
                        })
                    })
                } else {
                    e.each_fmt(|f| f.list = None);
                    e.no_style_list()
                }
            });
        }
        self.edit(0, |e| {
            let st = e.pending.clone();
            e.remove();
            let Some(p) = e.para_at(&e.head.path) else {
                return;
            };
            let end = e.head.byte == p.len() && !p.is_empty();
            let old = p.fmt.style_id().to_owned();
            let next = e
                .doc
                .styles
                .def(&old)
                .and_then(|d| d.next.clone())
                .filter(|n| end && **n != *old && e.doc.styles.has(n));
            e.head = ops::split(e.doc.story_mut(e.story), &e.head);
            e.anchor = e.head.clone();
            let head = e.head.path.clone();
            if let Some(n) = next {
                let base = e.doc.styles.base(&n, e.doc.rtl).clone();
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &head) {
                    p.fmt = PFmt {
                        style: (&*n != "Normal").then_some(n),
                        rtl: p.fmt.rtl,
                        section: p.fmt.section.take(),
                        ..Default::default()
                    };
                    let k = p.runs.len();
                    p.runs[k - 1].1 = base
                }
            } else if let Some(p) = para_mut(e.doc.story_mut(e.story), &head) {
                p.fmt.break_before = p.fmt.break_before.filter(|b| !b);
                if p.is_empty() {
                    if let Some(s) = st {
                        p.runs[0].1 = ops::clean(&s)
                    }
                    p.runs[0].1.link = None
                }
            }
        })
    }
    pub fn backspace(&mut self, word: bool) {
        if self.has_sel() {
            return self.edit(0, |e| e.remove());
        }
        let Some(p) = self.para_at(&self.head.path).cloned() else {
            return;
        };
        let i = self.head.byte;
        if i == 0 {
            let r = self.doc.resolve(&p);
            if r.list.is_some() {
                return self.edit(0, |e| {
                    e.each_fmt(|f| f.list = None);
                    e.no_style_list()
                });
            }
            if r.first != 0. && r.start == 0. || r.start > 0. {
                return self.edit(0, |e| {
                    e.each_fmt(|f| {
                        f.start = Some((r.start - 48.).max(0.));
                        f.first = None
                    })
                });
            }
            let Some(prev) = step_para(self.blocks(), &self.head.path, false) else {
                return;
            };
            let len = self.para_at(&prev).map_or(0, |p| p.len());
            let to = At {
                path: prev,
                byte: len,
            };
            if to.parent() != self.head.parent() {
                // Text next to a table is not pulled into its cells.
                if p.is_empty() && self.blocks().len() > 1 {
                    let head = self.head.path.clone();
                    let last = container(self.blocks(), self.head.parent())
                        .is_some_and(|c| self.head.block() + 1 >= c.len());
                    if !last {
                        return self.edit(0, |e| {
                            let (i, parent) = head.split_last().unwrap();
                            if let Some(c) = container_mut(e.doc.story_mut(e.story), parent) {
                                c.remove(*i as usize);
                            }
                            e.head = to.clone();
                            e.anchor = to
                        });
                    }
                }
                return self.go(to, false);
            }
            return self.edit(2, |e| {
                e.anchor = to;
                e.pending = None;
                let s = e.span();
                e.head = ops::delete(e.doc.story_mut(e.story), &s);
                e.anchor = e.head.clone()
            });
        }
        // Marks such as bookmarks stay; the letter before them goes.
        let mut hi = i;
        let lo = loop {
            let lo = if word {
                prev_word(&p.text, hi)
            } else {
                prev_char(&p.text, hi)
            };
            let one = prev_char(&p.text, hi);
            if one > 0 && p.text[one..].starts_with(OBJ) && self.doc.is_mark(p.style_at(hi).object)
            {
                hi = one;
                continue;
            }
            break lo;
        };
        self.cut_range(self.head.with(lo)..self.head.with(hi), 2)
    }
    pub fn delete_forward(&mut self, word: bool) {
        if self.has_sel() {
            return self.edit(0, |e| e.remove());
        }
        let Some(p) = self.para_at(&self.head.path).cloned() else {
            return;
        };
        let mut lo = self.head.byte;
        while lo < p.len()
            && p.text[lo..].starts_with(OBJ)
            && self.doc.is_mark(p.style_at(lo + 3).object)
        {
            lo += 3
        }
        if lo >= p.len() {
            let to = self.step(&self.head, true, false);
            if to.parent() == self.head.parent() && to != self.head {
                self.edit(3, |e| {
                    e.anchor = to;
                    let s = e.span();
                    e.head = ops::delete(e.doc.story_mut(e.story), &s);
                    e.anchor = e.head.clone()
                })
            }
            return;
        }
        let hi = if word {
            next_word(&p.text, lo)
        } else {
            // Delete takes a letter with its marks.
            next_char(&p.text, lo)
        };
        self.cut_range(self.head.with(lo)..self.head.with(hi), 3)
    }
    fn cut_range(&mut self, r: Range<At>, key: u64) {
        self.edit(key, |e| {
            let keep = e.caret_style();
            if let Some(p) = para_mut(e.doc.story_mut(e.story), &r.start.path) {
                p.delete(r.start.byte..r.end.byte.min(p.len()));
                if p.is_empty() {
                    p.runs[0].1 = ops::clean(&keep)
                }
            }
            e.head = r.start;
            e.anchor = e.head.clone();
            e.pending = None
        })
    }
    // ---- formatting ----
    /// Changes character styles. The second argument tells whether the text is complex script.
    pub fn style(&mut self, f: impl Fn(&mut Style, bool)) {
        if !self.has_sel() {
            let mut s = self.caret_style();
            let p = self.para_at(&self.head.path);
            let cs = p.is_some_and(|p| self.doc.rtl_of(p));
            f(&mut s, cs);
            if p.is_some_and(|p| p.is_empty()) {
                return self.edit(0, |e| {
                    let h = e.head.path.clone();
                    if let Some(p) = para_mut(e.doc.story_mut(e.story), &h) {
                        p.runs[0].1 = s
                    }
                    e.pending = None
                });
            }
            self.pending = Some(s);
            return;
        }
        let v = self.paras();
        self.edit(0, |e| {
            for (path, r) in v {
                let Some(p) = para_mut(e.doc.story_mut(e.story), &path) else {
                    continue;
                };
                if p.is_empty() {
                    f(&mut p.runs[0].1, false);
                    continue;
                }
                let mut at = r.start;
                for (n, cs) in split_scripts(&p.text[r.clone()], false) {
                    p.apply(at..at + n, |s| f(s, cs));
                    at += n
                }
            }
        })
    }
    /// Whether every selected character satisfies `f`.
    pub fn all_style(&self, f: impl Fn(&Style) -> bool) -> bool {
        if !self.has_sel() {
            return f(&self.caret_style());
        }
        self.paras().iter().all(|(p, r)| {
            self.para_at(p)
                .is_none_or(|p| p.runs_in(r.clone()).all(|x| f(x.1)))
        })
    }
    fn each_fmt(&mut self, mut f: impl FnMut(&mut PFmt)) {
        for (path, _) in self.paras() {
            if let Some(p) = para_mut(self.doc.story_mut(self.story), &path) {
                f(&mut p.fmt)
            }
        }
    }
    /// Removes a list that comes from the paragraph style.
    fn no_style_list(&mut self) {
        let styles = self.doc.styles.clone();
        self.each_fmt(|f| {
            if styles.get(f.style_id()).p.list.is_some() {
                f.list = Some(ListRef { num: 0, lvl: 0 })
            }
        })
    }
    pub fn fmt(&mut self, f: impl FnMut(&mut PFmt)) {
        self.edit(0, |e| e.each_fmt(f))
    }
    pub fn set_style(&mut self, id: &str) {
        let v = self.paras();
        let id = id.to_owned();
        self.edit(0, |e| {
            if !e.doc.styles.has(&id) {
                Arc::make_mut(&mut e.doc.styles).ensure(&id)
            }
            let styles = e.doc.styles.clone();
            for (path, _) in v {
                let rtl = e.doc.rtl;
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &path) {
                    let old = p.fmt.style_id().to_owned();
                    restyle(p, &styles, &old, &id, rtl);
                    p.fmt.style = (id != "Normal" || styles.def("Normal").is_none())
                        .then(|| id.as_str().into())
                        .filter(|_| id != "Normal");
                    // Direct spacing would hide what the new style sets.
                    p.fmt.before = None;
                    p.fmt.after = None;
                    p.fmt.outline = None
                }
            }
            e.pending = None
        })
    }
    pub fn clear_format(&mut self) {
        let v = self.paras();
        let sel = self.has_sel();
        self.edit(0, |e| {
            let styles = e.doc.styles.clone();
            let rtl = e.doc.rtl;
            for (path, r) in v {
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &path) {
                    let r = if sel { r } else { 0..p.len() };
                    if r == (0..p.len()) {
                        p.fmt = PFmt {
                            rtl: p.fmt.rtl,
                            list: p.fmt.list,
                            style: p.fmt.style.clone(),
                            section: p.fmt.section.clone(),
                            src: p.fmt.src.clone(),
                            wrap: p.fmt.wrap.clone(),
                            ..Default::default()
                        }
                    }
                    let id = p.fmt.style_id().to_owned();
                    let mut at = r.start;
                    for (n, cs) in split_scripts(&p.text[r], rtl) {
                        p.apply(at..at + n, |s| {
                            *s = Style {
                                link: s.link.clone(),
                                object: s.object,
                                ..styles.base(&id, cs).clone()
                            }
                        });
                        at += n
                    }
                    if p.is_empty() {
                        p.runs[0].1 = styles.base(&id, rtl).clone()
                    }
                }
            }
            e.pending = None
        })
    }
    pub fn toggle_list(&mut self, kind: &str) {
        let is = |e: &Self, p: &Para| {
            e.doc.resolve(p).list.is_some_and(|l| {
                e.doc
                    .num(l.num)
                    .and_then(|n| n.levels.first())
                    .is_some_and(|l| match kind {
                        "bullet" => &*l.fmt == "bullet",
                        "number" => &*l.fmt != "bullet",
                        k => &*l.fmt == k,
                    })
            })
        };
        let v = self.paras();
        let off = v
            .iter()
            .all(|(p, _)| self.para_at(p).is_some_and(|p| is(self, p)));
        // Continue the list just above.
        let above = v.first().and_then(|(p, _)| {
            let prev = step_para(self.blocks(), p, false)?;
            let q = self.para_at(&prev)?;
            is(self, q).then(|| self.doc.resolve(q).list.map(|l| l.num))?
        });
        self.edit(0, |e| {
            if off {
                e.each_fmt(|f| f.list = None);
                return e.no_style_list();
            }
            let num = above.unwrap_or_else(|| add_list(&mut e.doc, kind));
            let styles = e.doc.styles.clone();
            e.each_fmt(|f| {
                let lvl = f
                    .over(&styles.get(f.style_id()).p)
                    .list
                    .map_or(0, |l| l.lvl);
                f.list = Some(ListRef { num, lvl });
                f.start = None;
                f.first = None
            })
        })
    }
    pub fn indent(&mut self, d: i32) {
        let v = self.paras();
        self.edit(0, |e| {
            for (path, _) in v {
                let Some(r) = e.para_at(&path).map(|p| e.doc.resolve(p)) else {
                    continue;
                };
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &path) {
                    match r.list {
                        Some(l) => {
                            p.fmt.list = Some(ListRef {
                                lvl: (l.lvl as i32 + d).clamp(0, 8) as u8,
                                ..l
                            })
                        }
                        None => p.fmt.start = Some((r.start + d as f32 * 48.).clamp(0., 700.)),
                    }
                }
            }
        })
    }
    pub fn set_link(&mut self, url: Option<&str>, text: Option<&str>) {
        let url: Option<Arc<str>> = url.map(Into::into);
        if !self.has_sel() {
            if let Some((a, b)) = self.link_range() {
                self.anchor = a;
                self.head = b
            }
        }
        if let (Some(u), Some(t)) = (&url, text) {
            let mut s = ops::clean(&self.caret_style());
            s.link = Some(u.clone());
            s.color = Some(rgb(LINK));
            s.underline = true;
            return self.edit(0, |e| {
                e.remove();
                let a = e.head.clone();
                e.head = ops::insert_text(e.doc.story_mut(e.story), &a, t, &s);
                e.anchor = e.head.clone();
                e.pending = None
            });
        }
        self.style(|s, _| {
            if url.is_some() || s.link.is_some() {
                s.color = url.as_ref().map(|_| rgb(LINK));
                s.underline = url.is_some();
                s.link = url.clone()
            }
        })
    }
    /// The whole link around the caret.
    pub fn link_range(&self) -> Option<(At, At)> {
        let p = self.para_at(&self.head.path)?;
        let i = self.head.byte;
        let link = p
            .style_at(i)
            .link
            .clone()
            .or_else(|| p.style_at(next_char(&p.text, i)).link.clone())?;
        let mut out: Option<Range<usize>> = None;
        for (r, s) in p.runs_in(0..p.len()) {
            if s.link.as_ref() == Some(&link) {
                match &mut out {
                    Some(o) if o.end == r.start => o.end = r.end,
                    Some(o) if o.end >= i => break,
                    _ => out = Some(r),
                }
            }
        }
        out.map(|r| (self.head.with(r.start), self.head.with(r.end)))
    }
    /// Rewrites the selected text, or the whole story without a selection, keeping its styles.
    pub fn map_text(&mut self, whole: bool, mut f: impl FnMut(&str, bool) -> String) -> bool {
        let v = if self.has_sel() {
            self.paras()
        } else if whole {
            let mut v = vec![];
            each_para(self.blocks(), &mut vec![], &mut |p, x| {
                v.push((p.clone(), 0..x.len()))
            });
            v
        } else {
            let (a, b) = self.word_range(&self.head);
            vec![(a.path.clone(), a.byte..b.byte)]
        };
        let mut new = vec![];
        for (path, r) in v {
            let Some(p) = self.para_at(&path) else {
                continue;
            };
            let mut q = p.slice(0..r.start);
            q.fmt = p.fmt.clone();
            let mut start = true;
            for (x, s) in p.runs_in(r.clone()) {
                let t = &p.text[x];
                if t.starts_with(OBJ) {
                    q.push(t, s.clone())
                } else {
                    q.push(&f(t, start), s.clone())
                }
                start = false
            }
            let end = q.len();
            q.append(p.slice(r.end..p.len()));
            if q.text != p.text {
                new.push((path, q, end))
            }
        }
        if new.is_empty() {
            return false;
        }
        let head_first = self.head < self.anchor;
        self.edit(0, |e| {
            for (path, q, end) in new {
                // The end of the selection moves with text that changed length.
                let far = if head_first {
                    &mut e.anchor
                } else {
                    &mut e.head
                };
                if far.path == path && whole == e.has_sel() {
                    let far = if head_first {
                        &mut e.anchor
                    } else {
                        &mut e.head
                    };
                    far.byte = end
                }
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &path) {
                    *p = q
                }
            }
        });
        true
    }
    pub fn paint_format(&mut self) {
        let Some((s, f)) = self.painter.take() else {
            return;
        };
        if !self.has_sel() {
            let (a, b) = self.word_range(&self.head.clone());
            self.anchor = a;
            self.head = b
        }
        let whole = self.paras().len() > 1;
        self.style(|x, _| {
            *x = Style {
                link: x.link.clone(),
                object: x.object,
                ..s.clone()
            }
        });
        if whole {
            // Paragraph formatting comes along when whole paragraphs were painted.
            self.each_fmt(|x| {
                *x = PFmt {
                    section: x.section.clone(),
                    src: x.src.clone(),
                    wrap: x.wrap.clone(),
                    ..f.clone()
                }
            });
            self.dirty = true
        }
    }
    // ---- objects ----
    pub fn insert_object(&mut self, o: Obj) {
        self.edit(0, |e| {
            e.remove();
            let mut s = ops::clean(&e.caret_style());
            s.link = None;
            s.object = e.doc.intern(o);
            let a = e.head.clone();
            if let Some(p) = para_mut(e.doc.story_mut(e.story), &a.path) {
                p.insert(a.byte, "\u{fffc}", &s);
                e.head.byte += 3
            }
            e.anchor = e.head.clone();
            e.pending = None
        })
    }
    pub fn insert_picture(&mut self, bytes: Vec<u8>, cx: &mut Cx) {
        let max = self
            .table_at()
            .map_or(self.doc.section.col_width(), |_| 200.);
        let max_h = self.doc.section.h - self.doc.section.margin[0] - self.doc.section.margin[2];
        let bad = cx.tr(
            "This picture could not be read. Use a PNG, JPEG, GIF, BMP or WebP file.",
            "تعذّرت قراءة هذه الصورة. استخدم ملف PNG أو JPEG أو GIF أو BMP أو WebP.",
        );
        let Some(bytes) = plain_picture(bytes) else {
            return cx.error(bad);
        };
        let Some(mut p) = picture(bytes, max, None, "") else {
            return cx.error(bad);
        };
        if p.h > max_h {
            p.w *= max_h / p.h;
            p.h = max_h
        }
        if let (true, Some((_, id))) = (self.picking, self.picture()) {
            // Replacing keeps the width and the placement.
            if let Some(old) = self.doc.picture(id).cloned() {
                self.set_picture(|x| {
                    *x = Picture {
                        w: old.w,
                        h: old.w * p.h / p.w,
                        data: p.data.clone(),
                        ext: p.ext,
                        crop: [0.; 4],
                        ..old.clone()
                    }
                })
            }
        } else {
            self.insert_object(Obj::Picture(p));
            // Select it, so its handles show at once.
            self.anchor = self.head.with(self.head.byte - 3)
        }
        self.picking = false
    }
    pub fn set_picture(&mut self, f: impl FnOnce(&mut Picture)) {
        let Some((at, id)) = self.picture() else {
            return;
        };
        let Some(mut p) = self.doc.picture(id).cloned() else {
            return;
        };
        f(&mut p);
        if Some(&p) == self.doc.picture(id) {
            return;
        }
        p.xml = None;
        self.edit(0, |e| {
            let n = e.doc.intern(Obj::Picture(p));
            if let Some(q) = para_mut(e.doc.story_mut(e.story), &at.path) {
                q.apply(at.byte..at.byte + 3, |s| s.object = n)
            }
        })
    }
    pub fn insert_footnote(&mut self) {
        if self.story != Story::Body {
            return;
        }
        let id = self
            .doc
            .notes
            .iter()
            .map(|n| n.id)
            .max()
            .unwrap_or(0)
            .max(0)
            + 1;
        self.edit(0, |e| {
            e.anchor = e.head.clone();
            let o = e.doc.intern(Obj::Footnote(id));
            let mut s = ops::clean(&e.caret_style());
            s.link = None;
            s.script = 1;
            s.object = o;
            let a = e.head.clone();
            if let Some(p) = para_mut(e.doc.story_mut(e.story), &a.path) {
                p.insert(a.byte, "\u{fffc}", &s)
            }
            let mut n = empty(
                &e.doc,
                PFmt {
                    after: Some(0.),
                    line: Some(Spacing::Times(1.)),
                    ..Default::default()
                },
            );
            let mut small = n.runs[0].1.clone();
            small.size = 10. * PT;
            n.runs[0].1 = small.clone();
            let mut mark = small.clone();
            mark.object = o;
            mark.script = 1;
            n.push("\u{fffc}", mark);
            n.push(" ", small);
            let byte = n.len();
            Arc::make_mut(&mut e.doc.notes).push(Arc::new(Note {
                id,
                blocks: vec![Block::Para(Arc::new(n))],
            }));
            e.doc.notes_edited = true;
            e.story = Story::Note(id);
            e.head = at(0, byte);
            e.anchor = e.head.clone();
            e.pending = None
        })
    }
    pub fn insert_table(&mut self, rows: usize, cols: usize) {
        let w = match self.table_at() {
            Some(_) => 220.,
            None => match self.story {
                Story::Body => self.section_here().1.col_width(),
                _ => self.doc.section.text_width(),
            },
        };
        self.edit(0, |e| {
            e.remove();
            let rtl = e
                .para_at(&e.head.path)
                .map_or(e.doc.rtl, |p| p.fmt.rtl.unwrap_or(e.doc.rtl));
            let base = e.doc.styles.base("Normal", e.doc.rtl).clone();
            let t = Block::Table(Arc::new(ops::new_table(rows, cols, w, &base, rtl)));
            let h = e.head.clone();
            let b = e.doc.story_mut(e.story);
            let mut i = h.block();
            let len = para(b, &h.path).map_or(0, |p| p.len());
            if h.byte > 0 && h.byte < len {
                ops::split(b, &h);
                i += 1
            } else if h.byte > 0 {
                i += 1
            }
            let parent = h.parent().to_vec();
            if let Some(c) = container_mut(b, &parent) {
                c.insert(i.min(c.len()), t);
                // Two tables in a row would merge in Word, and a caret needs a place after the last one.
                if !matches!(c.get(i + 1), Some(Block::Para(_))) {
                    c.insert(i + 1, new_para(base, PFmt::default()))
                }
            }
            let mut path = parent;
            path.extend([i as u32, 0, 0, 0]);
            e.head = At { path, byte: 0 };
            e.anchor = e.head.clone();
            e.pending = None
        })
    }
    /// Changes the table around the caret and moves the caret to a cell of it.
    pub fn table_edit(
        &mut self,
        f: impl FnOnce(&mut Table, (usize, usize), (usize, usize)) -> Option<(usize, usize)>,
    ) {
        let Some((path, rows, cols)) = self.cells() else {
            return;
        };
        self.edit(0, |e| {
            let b = e.doc.story_mut(e.story);
            let Some(t) = table_mut(b, &path) else { return };
            let to = f(t, rows, cols);
            match to {
                Some((r, c)) => {
                    let r = r.min(t.rows.len().saturating_sub(1));
                    let c = c.min(t.rows[r].cells.len().saturating_sub(1));
                    let keep = matches!(&e.head.path[..], p if p.starts_with(&path) && p.get(path.len()..path.len() + 2) == Some(&[r as u32, c as u32][..]));
                    if !keep {
                        let inner = first_para(&t.rows[r].cells[c].blocks);
                        let mut p = path.clone();
                        p.extend([r as u32, c as u32]);
                        p.extend(inner);
                        e.head = At { path: p, byte: 0 }
                    }
                    e.anchor = e.head.clone()
                }
                None => {
                    // The table is gone.
                    let (i, parent) = path.split_last().unwrap();
                    if let Some(c) = container_mut(b, parent) {
                        c.remove(*i as usize);
                        let mut p = parent.to_vec();
                        p.push((*i).min(c.len().saturating_sub(1) as u32));
                        if let Some(Block::Table(t)) = c.get(p[p.len() - 1] as usize) {
                            p.extend(first_para(&[Block::Table(t.clone())]).split_off(1))
                        }
                        e.head = At { path: p, byte: 0 }
                    }
                    e.anchor = e.head.clone()
                }
            }
            e.pending = None
        })
    }
    /// Changes the selected cells and keeps the selection.
    pub fn each_cell(&mut self, f: impl Fn(&mut Cell, (usize, usize))) {
        let Some((path, rows, cols)) = self.cells() else {
            return;
        };
        self.edit(0, |e| {
            if let Some(t) = table_mut(e.doc.story_mut(e.story), &path) {
                let s = ops::Span::Cells {
                    table: vec![],
                    rows,
                    cols,
                };
                for (r, c) in ops::cells_in(t, &s) {
                    let x = &mut t.rows[r].cells[c];
                    edited(&mut x.src);
                    f(x, (r, c))
                }
            }
        })
    }
    pub fn tab_key(&mut self, back: bool) {
        if let Some((t, r, c)) = self.table_at() {
            let Some(tb) = table(self.blocks(), &t) else {
                return;
            };
            let to = ops::step_cell(tb, r, c, !back);
            match to {
                Some((r, c)) => {
                    let inner = &tb.rows[r].cells[c].blocks;
                    let (x, y) = (first_para(inner), last_para(inner));
                    let end = para(inner, &y).map_or(0, |p| p.len());
                    let mut p = t;
                    p.extend([r as u32, c as u32]);
                    let a = At {
                        path: [&p[..], &x].concat(),
                        byte: 0,
                    };
                    let b = At {
                        path: [&p[..], &y].concat(),
                        byte: end,
                    };
                    self.go(a, false);
                    self.go(b, true)
                }
                None if !back => self.table_edit(|t, _, _| {
                    let n = t.rows.len();
                    ops::insert_row(t, n, n - 1);
                    Some((n, 0))
                }),
                None => {}
            }
            return;
        }
        let list = self
            .para_at(&self.sel().0.path)
            .is_some_and(|p| self.doc.resolve(p).list.is_some());
        let start = self.sel().0.byte == 0;
        if back || (self.has_sel() && self.anchor.path != self.head.path) || (list && start) {
            self.indent(if back { -1 } else { 1 })
        } else {
            self.insert_text("\t", 1)
        }
    }
    // ---- sections, headers and footers ----
    /// Section of the caret, or of the page being viewed when outside the body.
    pub fn section_here(&self) -> (usize, Arc<Section>) {
        let v = self.doc.sections();
        let i = match self.story {
            Story::Body => {
                let b = self.head.path.first().map_or(0, |b| *b as usize);
                v.iter().position(|s| b < s.0).unwrap_or(v.len() - 1)
            }
            _ => self
                .pages
                .list
                .get(self.near)
                .map_or(v.len() - 1, |p| p.section.min(v.len() - 1)),
        };
        (i, v[i].1.clone())
    }
    /// Changes section `i`, or all of them, inside an open edit.
    pub fn section_mut(&mut self, i: Option<usize>, f: impl Fn(&mut Section)) {
        let ends: Vec<usize> = self.doc.sections().iter().map(|s| s.0).collect();
        for (k, end) in ends.iter().enumerate() {
            if i.is_some_and(|i| i != k) {
                continue;
            }
            if k + 1 == ends.len() {
                f(Arc::make_mut(&mut self.doc.section))
            } else if let Some(Block::Para(p)) = Arc::make_mut(&mut self.doc.body).get_mut(end - 1)
            {
                if let Some(s) = &mut Arc::make_mut(p).fmt.section {
                    f(Arc::make_mut(s))
                }
            }
        }
    }
    pub fn enter_hf(&mut self, head: bool, page: usize) {
        if self.web {
            self.web = false;
            self.eng.clear();
            self.dirty = true
        }
        let Some(p) = self.pages.list.get(page) else {
            return;
        };
        let slot = if p.first {
            1
        } else if self.doc.even_odd && (page + 1).is_multiple_of(2) {
            2
        } else {
            0
        };
        let (sec, id) = (p.section, if head { p.header } else { p.footer });
        let open = |e: &mut Self, id: u32| {
            e.story = Story::Hf(id);
            e.near = page;
            let path = last_para(e.blocks());
            let byte = e.para_at(&path).map_or(0, |p| p.len());
            e.go(At { path, byte }, false)
        };
        match id {
            Some(id) => open(self, id),
            None => self.edit(0, |e| {
                let id = e.doc.hf.len() as u32;
                let mut p = empty(
                    &e.doc,
                    PFmt {
                        after: Some(0.),
                        line: Some(Spacing::Times(1.15)),
                        ..Default::default()
                    },
                );
                p.runs[0].1.size = 10. * PT;
                Arc::make_mut(&mut e.doc.hf).push(Arc::new(HfPart {
                    blocks: vec![Block::Para(Arc::new(p))],
                    path: None,
                    edited: true,
                }));
                e.section_mut(Some(sec.min(e.doc.sections().len() - 1)), |s| {
                    let v = if head { &mut s.header } else { &mut s.footer };
                    v[slot] = Some(id)
                });
                open(e, id)
            }),
        }
        self.near = page
    }
    pub fn leave_story(&mut self) {
        if self.story == Story::Body {
            return;
        }
        let back = match self.story {
            // Return to the reference of the note.
            Story::Note(id) => {
                let mut to = None;
                each_para(&self.doc.body, &mut vec![], &mut |path, p| {
                    if to.is_none() && p.text.contains(OBJ) {
                        let mut at = 0;
                        for r in &p.runs {
                            at += r.0;
                            if matches!(self.doc.obj(r.1.object).map(|o| &**o), Some(Obj::Footnote(n)) if *n == id)
                            {
                                to = Some(At {
                                    path: path.clone(),
                                    byte: at,
                                })
                            }
                        }
                    }
                });
                to
            }
            _ => self.pages.list.get(self.near).and_then(|p| {
                p.frags.iter().find_map(|f| match &f.kind {
                    FragKind::Lines { path, m, lines, .. } if f.story == Story::Body => Some(At {
                        path: path.clone(),
                        byte: m.lines[lines.start].range.start,
                    }),
                    _ => None,
                })
            }),
        };
        self.story = Story::Body;
        let to = back.unwrap_or_else(|| At {
            path: first_para(&self.doc.body),
            byte: 0,
        });
        self.go(to, false);
        self.fix()
    }
    // ---- revisions ----
    pub fn has_changes(&self) -> bool {
        let ids: Vec<u32> = (1..)
            .zip(self.doc.objs.iter())
            .filter(|o| {
                matches!(
                    &**o.1,
                    Obj::Ext {
                        change: Some(_),
                        ..
                    }
                )
            })
            .map(|o| o.0)
            .collect();
        // Objects outlive the text that used them, so the text decides.
        let mut found = false;
        if !ids.is_empty() {
            let hf = self.doc.hf.iter().map(|h| &h.blocks[..]);
            let notes = self.doc.notes.iter().map(|n| &n.blocks[..]);
            for b in std::iter::once(&self.doc.body[..]).chain(hf).chain(notes) {
                each_para(b, &mut vec![], &mut |_, p| {
                    found |= p.runs.iter().any(|r| ids.contains(&r.1.object))
                })
            }
        }
        found
    }
    pub fn resolve_changes(&mut self, accept: bool) {
        self.edit(0, |e| {
            let mut doc = e.doc.clone();
            let objs = doc.objs.clone();
            let mut new: Vec<(u32, u32)> = vec![];
            for (i, o) in objs.iter().enumerate() {
                if let Obj::Ext {
                    rpr,
                    caps,
                    hidden,
                    change: Some(_),
                } = &**o
                {
                    let plain = Obj::Ext {
                        rpr: rpr.clone(),
                        caps: *caps,
                        hidden: *hidden,
                        change: None,
                    };
                    let id = if rpr.is_empty() && !caps && !hidden {
                        0
                    } else {
                        doc.intern(plain)
                    };
                    new.push((i as u32 + 1, id))
                }
            }
            let mut f = |p: &Para| {
                if !p.runs.iter().any(|r| new.iter().any(|n| n.0 == r.1.object)) {
                    return None;
                }
                let mut q = Para::new("", ops::clean(&p.runs[0].1), p.fmt.clone());
                for (r, s) in p.runs_in(0..p.len()) {
                    let mut s = s.clone();
                    if let Some(n) = new.iter().find(|n| n.0 == s.object) {
                        let gone = match &*objs[n.0 as usize - 1] {
                            Obj::Ext {
                                change: Some((Change::Insert, _)),
                                ..
                            } => !accept,
                            _ => accept,
                        };
                        if gone {
                            continue;
                        }
                        s.object = n.1
                    }
                    q.push(&p.text[r], s)
                }
                Some(q)
            };
            map_paras(&mut Arc::make_mut(&mut doc.body)[..], &mut f);
            for h in Arc::make_mut(&mut doc.hf) {
                let h = Arc::make_mut(h);
                let old = h.blocks.clone();
                map_paras(&mut h.blocks, &mut f);
                h.edited |= old != h.blocks
            }
            for n in Arc::make_mut(&mut doc.notes) {
                let old = n.blocks.clone();
                map_paras(&mut Arc::make_mut(n).blocks, &mut f);
                doc.notes_edited |= old != n.blocks
            }
            e.doc = doc;
            e.pending = None
        })
    }
    pub fn copy(&self) -> bool {
        self.has_sel() && {
            clip::copy(&self.doc, ops::slice(self.blocks(), &self.span()));
            true
        }
    }
    pub fn paste(&mut self, plain: bool, cx: &mut Cx) {
        let what = if plain {
            None
        } else {
            clip::blocks(&mut self.doc, self.ar)
        };
        match what {
            Some(clip::Pasted::Blocks(doc, v)) => {
                if v.is_empty() {
                    return;
                }
                self.edit(0, |e| {
                    e.doc = *doc;
                    e.remove();
                    let a = e.head.clone();
                    e.head = ops::paste(e.doc.story_mut(e.story), &a, v);
                    let like = e.doc.styles.fallback.latin.clone();
                    if let Some(c) = container_mut(e.doc.story_mut(e.story), a.parent()) {
                        ops::tidy(c, Some(new_para(like, PFmt::default())))
                    }
                    e.anchor = e.head.clone();
                    e.pending = None
                })
            }
            Some(clip::Pasted::Picture(b)) => self.insert_picture(b, cx),
            None => {
                if let Some(t) = warraq_ui::clipboard::text().filter(|t| !t.is_empty()) {
                    let t = t.replace("\r\n", "\n").replace('\r', "\n");
                    self.insert_text(t.strip_suffix('\n').unwrap_or(&t), 0)
                }
            }
        }
    }
    pub fn count(&mut self) -> usize {
        if self.words.0 != self.rev {
            let mut n = 0;
            each_para(&self.doc.body, &mut vec![], &mut |_, p| {
                n += word_count(&p.text.replace(OBJ, " "))
            });
            self.words = (self.rev, n)
        }
        self.words.1
    }
    pub fn headings(&mut self) -> &[(Path, u8, String)] {
        if self.outline.0 != self.rev {
            let mut v = vec![];
            each_para(&self.doc.body, &mut vec![], &mut |path, p| {
                let style = self.doc.styles.get(p.fmt.style_id());
                if let Some(l) = p.fmt.outline.or(style.p.outline) {
                    let t: String = p
                        .text
                        .chars()
                        .filter(|c| *c != OBJ)
                        .map(|c| {
                            if c.is_control() || c == LINE_BREAK {
                                ' '
                            } else {
                                c
                            }
                        })
                        .take(200)
                        .collect();
                    if !t.trim().is_empty() && l < 9 {
                        v.push((path.clone(), l, t.trim().to_owned()))
                    }
                }
            });
            self.outline = (self.rev, v)
        }
        &self.outline.1
    }
    /// Builds or refreshes the table of contents.
    pub fn insert_toc(&mut self) {
        // Page numbers need the whole layout.
        let web = self.eng.web.take();
        self.eng.clear();
        let pages = self.eng.run(&self.doc, None, 0.);
        self.eng.web = web;
        self.dirty = true;
        let heads: Vec<_> = self
            .headings()
            .iter()
            .filter(|h| h.1 < 3 && h.0.len() == 1)
            .cloned()
            .collect();
        self.edit(0, |e| {
            let old = e.toc_range();
            let begin = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-3\" \\h \\z \\u </w:instrText></w:r>";
            let mark = |kind: MarkKind, xml: &str| Obj::Mark {
                kind,
                xml: xml.into(),
            };
            let mut ids = vec![];
            for (i, h) in heads.iter().enumerate() {
                // A heading keeps the bookmark it already has.
                let Some(p) = para(&e.doc.body, &h.0) else { continue };
                let have = p.runs.iter().find_map(|r| match e.doc.obj(r.1.object).map(|o| &**o) {
                    Some(Obj::Mark { kind: MarkKind::Bookmark(n), .. }) if n.starts_with("_Toc") => Some(n.clone()),
                    _ => None,
                });
                let name = have.clone().unwrap_or_else(|| format!("_Toc{}{i:03}", 70000 + e.last_rev % 10000));
                if have.is_none() {
                    let id = 90000 + (e.last_rev % 1000) * 1000 + i as u64;
                    let a = e.doc.intern(mark(MarkKind::Bookmark(name.clone()), &format!("<w:bookmarkStart w:id=\"{id}\" w:name=\"{name}\"/>")));
                    let z = e.doc.intern(mark(MarkKind::Other, &format!("<w:bookmarkEnd w:id=\"{id}\"/>")));
                    if let Some(p) = para_mut(Arc::make_mut(&mut e.doc.body), &h.0) {
                        let mut s = ops::clean(p.style_at(1));
                        s.object = a;
                        p.insert(0, "\u{fffc}", &s);
                        s.object = z;
                        let n = p.len();
                        p.insert(n, "\u{fffc}", &s)
                    }
                }
                ids.push(name)
            }
            let right = e.section_here().1.col_width();
            let mut v: Vec<Block> = vec![];
            for (h, name) in heads.iter().zip(&ids) {
                let id = format!("TOC{}", h.1 + 1);
                Arc::make_mut(&mut e.doc.styles).ensure(&id);
                let start = e.doc.styles.get(&id).p.start.unwrap_or(0.);
                let mut p = empty(
                    &e.doc,
                    PFmt {
                        tabs: Some(Arc::new([Tab {
                            at: right.max(start + 50.),
                            kind: TabKind::End,
                            leader: '.',
                        }])),
                        ..styled(&id)
                    },
                );
                let page = pages.index.get(h.0[0] as usize).and_then(|i| pages.list.get(*i as usize)).map_or(String::new(), |p| p.label.clone());
                let link: Arc<str> = format!("#{name}").into();
                put(&e.doc, &mut p, &format!("{}\t{page}", h.2.replace('\t', " ")), |s| s.link = Some(link.clone()));
                v.push(Block::Para(Arc::new(p)))
            }
            if v.is_empty() {
                let t = if e.ar { "لا توجد عناوين بعد. طبّق نمط عنوان على فقرة ثم حدّث الجدول." } else { "No headings yet. Apply a heading style, then update this table." };
                v.push(text_para(&e.doc, PFmt::default(), t))
            }
            let (a, s, z) = (
                e.doc.intern(mark(MarkKind::FieldBegin("TOC \\o \"1-3\" \\h \\z \\u".into()), begin)),
                e.doc.intern(mark(MarkKind::FieldSep, "<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>")),
                e.doc.intern(mark(MarkKind::FieldEnd, "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>")),
            );
            let n = v.len();
            if let Block::Para(p) = &mut v[0] {
                let p = Arc::make_mut(p);
                let mut st = ops::clean(&p.runs[0].1);
                st.link = None;
                st.object = s;
                p.insert(0, "\u{fffc}", &st);
                st.object = a;
                p.insert(0, "\u{fffc}", &st)
            }
            if let Block::Para(p) = &mut v[n - 1] {
                let p = Arc::make_mut(p);
                let mut st = ops::clean(p.style_at(p.len()));
                st.link = None;
                st.object = z;
                let k = p.len();
                p.insert(k, "\u{fffc}", &st)
            }
            let b = Arc::make_mut(&mut e.doc.body);
            let at0 = match old {
                Some(r) => {
                    let i = r.start;
                    b.splice(r, v);
                    i
                }
                None => {
                    let i = (e.head.path[0] as usize).min(b.len());
                    let i = if e.head.byte > 0 { i + 1 } else { i };
                    b.splice(i..i, v);
                    i
                }
            };
            e.story = Story::Body;
            e.head = at((at0 + n).min(e.doc.body.len() - 1), 0);
            e.anchor = e.head.clone();
            e.pending = None
        });
        self.eng.clear()
    }
    /// Body blocks of an existing table of contents.
    pub fn toc_range(&self) -> Option<Range<usize>> {
        let mut start = None;
        let mut deep = 0;
        for (i, b) in self.doc.body.iter().enumerate() {
            let Block::Para(p) = b else { continue };
            if !p.text.contains(OBJ) {
                continue;
            }
            for r in &p.runs {
                match self.doc.obj(r.1.object).map(|o| &**o) {
                    Some(Obj::Mark {
                        kind: MarkKind::FieldBegin(s),
                        ..
                    }) => {
                        if start.is_none() && s.trim_start().starts_with("TOC") {
                            start = Some(i)
                        }
                        if start.is_some() {
                            // Several marks in one run count once each.
                            deep += 1
                        }
                    }
                    Some(Obj::Mark {
                        kind: MarkKind::FieldEnd,
                        ..
                    }) if start.is_some() => {
                        deep -= 1;
                        if deep == 0 {
                            return start.map(|s| s..i + 1);
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }
    pub fn goto_bookmark(&mut self, name: &str) -> bool {
        let mut to = None;
        each_para(&self.doc.body, &mut vec![], &mut |path, p| {
            if to.is_none() && p.text.contains(OBJ) {
                let mut at = 0;
                for r in &p.runs {
                    if matches!(self.doc.obj(r.1.object).map(|o| &**o), Some(Obj::Mark { kind: MarkKind::Bookmark(n), .. }) if n == name)
                    {
                        to = Some(At {
                            path: path.clone(),
                            byte: at,
                        })
                    }
                    at += r.0
                }
            }
        });
        let Some(to) = to else { return false };
        self.story = Story::Body;
        self.go(to, false);
        true
    }
    pub fn auto_dir(&self, p: &Para) -> bool {
        first_strong(&p.text).unwrap_or(self.doc.rtl)
    }
    pub fn set_align(&mut self, a: &str) {
        // Left and right are what the user sees; the document stores start and end.
        let v = self.paras();
        self.edit(0, |e| {
            for (path, _) in v {
                let Some(rtl) = e.para_at(&path).map(|p| e.doc.rtl_of(p)) else {
                    continue;
                };
                let a = match (a, rtl) {
                    ("center", _) => Align::Center,
                    ("justify", _) => Align::Justify,
                    ("left", false) | ("right", true) => Align::Start,
                    _ => Align::End,
                };
                if let Some(p) = para_mut(e.doc.story_mut(e.story), &path) {
                    p.fmt.align = Some(a)
                }
            }
        })
    }
}
/// Swaps properties that came from the old style for those of the new one.
fn restyle(p: &mut Para, styles: &Styles, old: &str, new: &str, rtl: bool) {
    let mut at = 0;
    let n = p.len();
    let v = split_scripts(&p.text, rtl);
    let one = |s: &mut Style, cs: bool| {
        let (a, b) = (styles.base(old, cs), styles.base(new, cs));
        macro_rules! swap {
            ($($f:ident),*) => {{ $(if s.$f == a.$f { s.$f = b.$f.clone() })* }};
        }
        swap!(family, size, weight, italic, underline, strike, color, highlight, script, spacing)
    };
    for (len, cs) in v {
        p.apply(at..(at + len).min(n), |s| one(s, cs));
        at += len
    }
    if p.is_empty() {
        one(&mut p.runs[0].1, rtl)
    }
}
/// Word reads a fixed set of picture formats; others become PNG.
fn plain_picture(b: Vec<u8>) -> Option<Vec<u8>> {
    match sniff(&b) {
        Some("png" | "jpeg" | "gif" | "bmp") if dims(&b).is_some_and(|d| d.0 > 0 && d.1 > 0) => {
            Some(b)
        }
        _ => {
            let i = warraq_ui::gfx::Image::decode(&b, 4000)?;
            let (w, h) = i.size();
            warraq_ui::gfx::gfx()
                .encode(w as u32, h as u32, i.pixels(), false)
                .ok()
        }
    }
}
