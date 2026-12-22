//! Editor state, history, commands, menus and the frame around the stage.
use crate::board as clipboard;
use crate::body::BodyLayout;
use crate::dialogs::Dialog;
use crate::film::Film;
use crate::inspector::Side;
use crate::model::*;
use crate::render::{self, Cache, Ctx, Decoded};
use crate::show::Show;
use crate::stage::{Gesture, Typing};
use crate::{layouts, pages, templates, write};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use warraq_chart as chart;
use warraq_ui::edit::{History, Pos, TextEdit};
use warraq_ui::editor::*;
use warraq_ui::gfx::gfx;
use warraq_ui::text::{Align, Style};
use warraq_ui::theme::{pt, rect, Color, Point, Rect, Tool};
use warraq_ui::ui::*;

/// Everything undo restores.
#[derive(Clone)]
pub struct Snap {
    pub deck: Deck,
    pub cur: usize,
    pub sel: Vec<u32>,
    pub rev: u64,
}
#[derive(Clone)]
pub struct Clip {
    token: u64,
    objs: Vec<Arc<Obj>>,
    slides: Vec<Arc<Slide>>,
    /// Layout names of copied slides, for pasting into another deck.
    names: Vec<String>,
    flow: Option<Text>,
    source: usize,
    pastes: u32,
}
thread_local!(static CLIP: RefCell<Option<Clip>> = const { RefCell::new(None) });
const CLIP_NAME: &str = "Warraq.Minbar";
pub struct Minbar {
    pub deck: Deck,
    pub hist: History<Snap>,
    pub rev: u64,
    next_rev: u64,
    pub cur: usize,
    /// Selected objects on the current slide, in z-order of selection.
    pub sel: Vec<u32>,
    pub film: Film,
    pub typing: Option<Typing>,
    pub gesture: Option<Gesture>,
    /// Picture being cropped on the stage.
    pub crop: Option<u32>,
    pub cache: Cache,
    pub zoom: f32,
    pub fit: bool,
    pub pan: Point,
    pub notes: TextEdit,
    /// Slide id and text the notes box shows.
    notes_of: (u64, String),
    /// User choice for each pane. None adapts to the window width.
    panes: [Option<bool>; 3],
    shown: [bool; 3],
    pub film_w: f32,
    notes_h: f32,
    pub tab: usize,
    pub auto_tab: Vec<u32>,
    pub dialog: Option<Dialog>,
    pub find: Option<Find>,
    pub show: Option<Show>,
    pub sorter: bool,
    /// Popup requested by a command, opened at the pointer in the next frame.
    pub popup: Option<&'static str>,
    pub fonts: Rc<Vec<String>>,
    pub focus_stage: bool,
    /// Current state of a joined text or slider edit.
    pub wheel: f32,
    words: (u64, usize),
    pub recent: Vec<Color>,
    pub picking: Option<u32>,
    /// Style copied by the format painter.
    pub painter: Option<(Style, ParaFmt)>,
    pub side: Side,
    /// Unfinished input-method text: the state and selection without it.
    pub composing: Option<(Snap, Pos, Pos)>,
    /// Page layout for the next print. Later prints and PDF export use full slides again.
    pub paper: std::cell::Cell<pages::Paper>,
    ar: bool,
}
#[derive(Default)]
pub struct Find {
    pub query: TextEdit,
    pub with: TextEdit,
    pub replace: bool,
    pub at: usize,
    pub hits: Vec<Hit>,
    pub key: (u64, String),
    pub focus: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub slide: usize,
    pub obj: u32,
    pub cell: Option<(usize, usize)>,
    pub para: usize,
    pub range: std::ops::Range<usize>,
}
/// Finds an object by id, inside groups too.
pub fn obj_ref(objs: &[Arc<Obj>], id: u32) -> Option<&Arc<Obj>> {
    objs.iter().find_map(|o| {
        if o.id == id {
            return Some(o);
        }
        match &o.kind {
            Kind::Group(v) => obj_ref(v, id),
            _ => None,
        }
    })
}
pub fn obj_mut(objs: &mut [Arc<Obj>], id: u32) -> Option<&mut Obj> {
    obj_ref(objs, id)?;
    for o in objs {
        if o.id == id {
            return Some(Arc::make_mut(o));
        }
        let inside = matches!(&o.kind, Kind::Group(v) if obj_ref(v, id).is_some());
        if inside {
            if let Kind::Group(v) = &mut Arc::make_mut(o).kind {
                return obj_mut(v, id);
            }
        }
    }
    None
}
fn same<T: PartialEq>(a: &[Arc<T>], b: &[Arc<T>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
}
impl Deck {
    /// Equality that skips shared slides.
    pub fn same(&self, o: &Deck) -> bool {
        (self.w, self.h, self.rtl) == (o.w, o.h, o.rtl)
            && self.footer == o.footer
            && same(&self.masters, &o.masters)
            && same(&self.layouts, &o.layouts)
            && same(&self.slides, &o.slides)
            && self.slides.iter().zip(&o.slides).all(|(a, b)| a.id == b.id)
    }
}
impl Minbar {
    pub fn new(mut deck: Deck) -> Minbar {
        if deck.slides.is_empty() {
            let s = layouts::new_slide(&deck, 0);
            deck.slides.push(Arc::new(s))
        }
        Minbar {
            deck,
            hist: History::default(),
            rev: 1,
            next_rev: 2,
            cur: 0,
            sel: vec![],
            film: Film::default(),
            typing: None,
            gesture: None,
            crop: None,
            cache: Cache::default(),
            zoom: 1.,
            fit: true,
            pan: pt(0., 0.),
            notes: TextEdit::multi(""),
            notes_of: (u64::MAX, String::new()),
            panes: [None; 3],
            shown: [true; 3],
            film_w: 176.,
            notes_h: 92.,
            tab: 1,
            auto_tab: vec![],
            dialog: None,
            find: None,
            show: None,
            sorter: false,
            popup: None,
            fonts: Rc::new(vec![]),
            focus_stage: false,
            wheel: 0.,
            words: (0, 0),
            recent: vec![],
            picking: None,
            painter: None,
            side: Side::default(),
            composing: None,
            paper: Default::default(),
            ar: false,
        }
    }
    pub fn slide(&self) -> &Arc<Slide> {
        &self.deck.slides[self.cur.min(self.deck.slides.len() - 1)]
    }
    pub fn snap(&self) -> Snap {
        Snap {
            deck: self.deck.clone(),
            cur: self.cur,
            sel: self.sel.clone(),
            rev: self.rev,
        }
    }
    pub fn restore(&mut self, s: Snap) {
        self.deck = s.deck;
        self.cur = s.cur.min(self.deck.slides.len() - 1);
        self.sel = s.sel;
        self.rev = s.rev;
        let slide = self.deck.slides[self.cur].clone();
        self.sel.retain(|id| slide.find(*id).is_some());
        self.film.reset(self.cur);
        self.crop = None;
        self.check_typing()
    }
    /// Drops the caret when its text no longer exists.
    fn check_typing(&mut self) {
        let Some(t) = self.typing.as_ref() else {
            return;
        };
        let (id, cell) = (t.id, t.cell);
        match self.body_of(id, cell).map(|b| b.flow.clone()) {
            Some(f) => {
                if let Some(t) = &mut self.typing {
                    t.a = f.clamp(t.a);
                    t.b = f.clamp(t.b)
                }
            }
            None => self.typing = None,
        }
    }
    /// Records one undo step if the deck changed since `before`.
    pub fn commit(&mut self, before: Snap, key: u64) -> bool {
        if self.deck.same(&before.deck) {
            // Equal content keeps the old pointers, so nothing looks modified.
            self.deck = before.deck;
            return false;
        }
        self.hist.push(before, key);
        self.rev = self.next_rev;
        self.next_rev += 1;
        true
    }
    pub fn change<R>(&mut self, key: u64, f: impl FnOnce(&mut Minbar) -> R) -> R {
        let before = self.snap();
        let r = f(self);
        self.commit(before, key);
        r
    }
    pub fn slide_mut(&mut self) -> &mut Slide {
        let i = self.cur.min(self.deck.slides.len() - 1);
        Arc::make_mut(&mut self.deck.slides[i])
    }
    /// Changes objects of the current slide in one undo step.
    pub fn edit(&mut self, key: u64, ids: &[u32], mut f: impl FnMut(&mut Obj)) {
        self.change(key, |m| {
            let (master, rtl) = (m.deck.master(m.slide()).pal.clone(), m.deck.rtl);
            let s = m.slide_mut();
            for id in ids {
                if let Some(o) = obj_mut(&mut s.objs, *id) {
                    f(o);
                    render::settle(o, &master, rtl)
                }
            }
            s.reconnect()
        })
    }
    pub fn edit_sel(&mut self, key: u64, f: impl FnMut(&mut Obj)) {
        let ids = self.sel.clone();
        self.edit(key, &ids, f)
    }
    pub fn selected(&self) -> Vec<Arc<Obj>> {
        let s = self.slide();
        self.sel
            .iter()
            .filter_map(|i| s.find(*i).cloned())
            .collect()
    }
    pub fn only(&self) -> Option<Arc<Obj>> {
        match self.sel[..] {
            [id] => self.slide().find(id).cloned(),
            _ => None,
        }
    }
    pub fn body_of(&self, id: u32, cell: Option<(usize, usize)>) -> Option<&Body> {
        let o = obj_ref(&self.slide().objs, id)?;
        match (&o.kind, cell) {
            (Kind::Shape(s), None) => Some(&s.body),
            (Kind::Table(t), Some((i, j))) => {
                let c = t.rows.get(i)?.cells.get(j)?;
                (!c.merged).then_some(&c.body)
            }
            _ => None,
        }
    }
    pub fn go(&mut self, i: usize) {
        let i = i.min(self.deck.slides.len() - 1);
        if i != self.cur {
            self.flush_field();
            self.leave_text();
            self.cur = i;
            self.sel.clear();
            self.crop = None;
            self.pan = pt(0., 0.)
        }
        self.film.reset(i);
        self.film.reveal = true
    }
    /// Adds an object above the others and selects it.
    pub fn add(&mut self, mut o: Obj) -> u32 {
        if self.slide().objs.len() >= MAX_OBJS {
            return 0;
        }
        self.leave_text();
        self.change(0, |m| {
            let (pal, rtl) = (m.deck.pal(m.slide()).clone(), m.deck.rtl);
            render::settle(&mut o, &pal, rtl);
            let s = m.slide_mut();
            let id = s.next_id();
            renumber(&mut o, &mut { id });
            s.objs.push(Arc::new(o));
            m.sel = vec![id];
            m.focus_stage = true;
            id
        })
    }
    fn centre(&self, w: f32, h: f32) -> Rect {
        // A second insert lands beside the first instead of hiding it.
        let mut r = rect(
            ((self.deck.w - w) / 2.).round(),
            ((self.deck.h - h) / 2.).round(),
            w,
            h,
        );
        while self
            .slide()
            .objs
            .iter()
            .any(|o| (o.r.x - r.x).abs() < 1. && (o.r.y - r.y).abs() < 1.)
        {
            r = r.offset(16., 16.)
        }
        r
    }
    pub fn delete_objs(&mut self) {
        let ids = std::mem::take(&mut self.sel);
        self.crop = None;
        self.change(0, |m| {
            let s = m.slide_mut();
            s.objs.retain(|o| !ids.contains(&o.id) || o.lock);
            s.reconnect()
        })
    }

    // ---- text look ----
    pub fn style_edit(&mut self, key: u64, f: impl Fn(&mut Style)) {
        if let Some(t) = self.typing.clone() {
            if t.a == t.b {
                let base = self
                    .body_of(t.id, t.cell)
                    .map(|b| b.flow.paras[t.b.para].style_at(t.b.byte).clone());
                let mut s = t.style.clone().or(base).unwrap_or_else(|| style(20.));
                f(&mut s);
                if let Some(t) = &mut self.typing {
                    t.style = Some(s)
                }
                let empty = self
                    .body_of(t.id, t.cell)
                    .is_some_and(|b| b.flow.paras[t.b.para].is_empty());
                if !empty {
                    return;
                }
            }
            return self.edit_text(key, |b, _| b.flow.apply(t.a, t.b, &f));
        }
        self.edit_sel(key, |o| {
            o.each_body_mut(&mut |b| {
                for p in &mut b.flow.paras {
                    let n = p.len();
                    p.apply(0..n, &f)
                }
            })
        })
    }
    pub fn para_edit(&mut self, key: u64, f: impl Fn(&mut ParaFmt)) {
        if let Some(t) = self.typing.clone() {
            let (a, b) = (t.a.min(t.b), t.a.max(t.b));
            return self.edit_text(key, |x, _| {
                for p in &mut x.flow.paras[a.para..=b.para] {
                    f(&mut p.fmt)
                }
            });
        }
        self.edit_sel(key, |o| {
            o.each_body_mut(&mut |b| b.flow.paras.iter_mut().for_each(|p| f(&mut p.fmt)))
        })
    }
    /// Look of the text at the caret, or of the first selected object with text.
    pub fn look(&self) -> Option<(Style, ParaFmt)> {
        if let Some(t) = &self.typing {
            let b = self.body_of(t.id, t.cell)?;
            let at = t.a.min(t.b);
            let p = &b.flow.paras[at.para.min(b.flow.paras.len() - 1)];
            let byte = if t.a == t.b { at.byte } else { at.byte + 1 };
            let s = t
                .style
                .clone()
                .unwrap_or_else(|| p.style_at(byte.min(p.len())).clone());
            return Some((s, p.fmt));
        }
        let mut out = None;
        for o in self.selected() {
            o.each_body(&mut |_, _, b| {
                if out.is_none() {
                    out = Some((b.flow.paras[0].runs[0].1.clone(), b.flow.paras[0].fmt))
                }
            });
        }
        out
    }
    pub fn link_at(&self) -> Option<Arc<str>> {
        self.look()
            .and_then(|l| l.0.link)
            .or_else(|| self.only().and_then(|o| o.link.clone()))
    }
    pub fn set_link(&mut self, url: Option<Arc<str>>) {
        if self.typing.as_ref().is_some_and(|t| t.a == t.b) {
            // Without a selection the link covers the word at the caret.
            let t = self.typing.clone().expect("typing");
            if let Some(b) = self.body_of(t.id, t.cell) {
                let w = warraq_ui::edit::word_at(&b.flow.paras[t.b.para].text, t.b.byte);
                if let Some(t) = &mut self.typing {
                    (t.a.byte, t.b.byte) = (w.start, w.end)
                }
            }
        }
        if self.typing.is_some() {
            self.style_edit(0, |s| s.link = url.clone())
        } else if self.look().is_some() && !self.sel.is_empty() {
            self.style_edit(0, |s| s.link = url.clone())
        } else {
            self.edit_sel(0, |o| o.link = url.clone())
        }
    }

    // ---- slides ----
    pub fn insert_slide(&mut self, layout: Option<usize>) {
        if self.deck.slides.len() >= MAX_SLIDES {
            return;
        }
        self.leave_text();
        // The first added slide after a title slide is a content slide.
        let l = layout.unwrap_or_else(|| {
            let c = self.slide().layout;
            let title = self.deck.layouts[c.min(self.deck.layouts.len() - 1)]
                .objs
                .iter()
                .any(|o| o.is_role(PhRole::Subtitle));
            if title && self.deck.layouts.len() > 1 {
                (c + 1).min(self.deck.layouts.len() - 1)
            } else {
                c
            }
        });
        self.change(0, |m| {
            let s = layouts::new_slide(&m.deck, l);
            let at = m.cur + 1;
            m.deck.slides.insert(at, Arc::new(s));
            m.cur = at;
            m.sel.clear()
        });
        self.film.reset(self.cur);
        self.film.reveal = true
    }
    pub fn duplicate_slides(&mut self) {
        self.leave_text();
        let idx = self.film.picked(self.cur);
        self.change(0, |m| {
            let at = idx.last().copied().unwrap_or(m.cur) + 1;
            for (k, i) in idx.iter().enumerate() {
                let mut s = (*m.deck.slides[*i]).clone();
                s.id = m.deck.new_slide_id();
                m.deck.slides.insert(at + k, Arc::new(s))
            }
            m.cur = at;
            m.sel.clear()
        });
        let n = idx.len();
        self.film.pick_range(self.cur, self.cur + n - 1)
    }
    pub fn delete_slides(&mut self) {
        self.leave_text();
        let idx = self.film.picked(self.cur);
        self.change(0, |m| {
            let mut i = 0;
            m.deck.slides.retain(|_| {
                i += 1;
                !idx.contains(&(i - 1))
            });
            if m.deck.slides.is_empty() {
                let s = layouts::new_slide(&m.deck, 0);
                m.deck.slides.push(Arc::new(s))
            }
            m.cur = idx[0].min(m.deck.slides.len() - 1);
            m.sel.clear()
        });
        self.film.reset(self.cur);
        self.film.reveal = true
    }
    /// Moves slides so the first lands before the slide now at `to`.
    pub fn move_slides(&mut self, idx: &[usize], to: usize) {
        self.leave_text();
        let at = to - idx.iter().filter(|i| **i < to).count();
        self.change(0, |m| {
            let picked: Vec<_> = idx.iter().map(|i| m.deck.slides[*i].clone()).collect();
            let mut i = 0;
            m.deck.slides.retain(|_| {
                i += 1;
                !idx.contains(&(i - 1))
            });
            for (k, s) in picked.into_iter().enumerate() {
                m.deck.slides.insert(at + k, s)
            }
            m.cur = at;
            m.sel.clear()
        });
        self.film.pick_range(at, at + idx.len() - 1);
        self.film.reveal = true
    }
    pub fn edit_slides(&mut self, all: bool, key: u64, f: impl Fn(&mut Slide)) {
        let idx = if all {
            (0..self.deck.slides.len()).collect()
        } else {
            self.film.picked(self.cur)
        };
        self.change(key, |m| {
            for i in idx {
                f(Arc::make_mut(&mut m.deck.slides[i]))
            }
        })
    }
    fn set_layout(&mut self, l: usize) {
        self.leave_text();
        let idx = self.film.picked(self.cur);
        self.change(0, |m| {
            for i in idx {
                let mut s = (*m.deck.slides[i]).clone();
                layouts::apply(&mut s, &m.deck, l);
                m.deck.slides[i] = Arc::new(s)
            }
            m.sel.clear()
        })
    }
    pub fn set_theme(&mut self, id: &str) {
        let Some(p) = PRESETS.iter().find(|p| p.id == id) else {
            return;
        };
        self.change(0, |m| {
            for x in &mut m.deck.masters {
                let x = Arc::make_mut(x);
                x.pal = p.palette();
                x.deco = p.deco;
                x.bg = Fill::Solid(slot(BG))
            }
        })
    }
    pub fn edit_masters(&mut self, key: u64, f: impl Fn(&mut Master)) {
        self.change(key, |m| {
            for x in &mut m.deck.masters {
                f(Arc::make_mut(x))
            }
        })
    }

    // ---- clipboard ----
    fn copy(&mut self, cx: &mut Cx) -> bool {
        let token = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let mut clip = Clip {
            token,
            objs: vec![],
            slides: vec![],
            names: vec![],
            flow: None,
            source: self.source_key(),
            pastes: 0,
        };
        let mut data = clipboard::Data::default();
        if let Some(t) = &self.typing {
            let Some(b) = self.body_of(t.id, t.cell) else {
                return false;
            };
            if t.a == t.b {
                return false;
            }
            let f = b.flow.slice(t.a, t.b);
            data.text = Some(f.text().replace(BREAK, "\n"));
            clip.flow = Some(f)
        } else if !self.sel.is_empty() && !self.film.focused {
            let s = self.slide().clone();
            clip.objs = s
                .objs
                .iter()
                .filter(|o| self.sel.contains(&o.id))
                .cloned()
                .collect();
            let mut text = vec![];
            for o in &clip.objs {
                o.each_body(&mut |_, _, b| {
                    if !b.flow.is_empty() {
                        text.push(b.flow.text().replace(BREAK, "\n"))
                    }
                })
            }
            data.text = (!text.is_empty()).then(|| text.join("\n"));
            data.png = self.objects_png(&clip.objs)
        } else {
            let idx = self.film.picked(self.cur);
            clip.slides = idx.iter().map(|i| self.deck.slides[*i].clone()).collect();
            clip.names = clip
                .slides
                .iter()
                .map(|s| self.deck.layout(s).name.clone())
                .collect();
            data.text = Some(
                clip.slides
                    .iter()
                    .map(|s| s.title())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            cx.toast(cx.tr("Slide copied", "نُسخت الشريحة").to_owned())
        }
        data.custom = Some((CLIP_NAME, token.to_le_bytes().to_vec()));
        clipboard::set(data);
        CLIP.with(|c| *c.borrow_mut() = Some(clip));
        true
    }
    fn source_key(&self) -> usize {
        self.deck
            .source
            .as_ref()
            .map_or(0, |s| Arc::as_ptr(s) as usize)
    }
    fn objects_png(&mut self, objs: &[Arc<Obj>]) -> Option<Vec<u8>> {
        let r = objs.iter().map(|o| o.bounds()).reduce(|a, b| a.union(&b))?;
        let r = r.inset(-4., -4.);
        if r.w > 4000. || r.h > 4000. {
            return None;
        }
        let k = (2000. / r.w.max(r.h)).min(2.);
        let s = self.slide().clone();
        let cx = Ctx::new(&self.deck, &s, self.cur, false, false);
        let c = &mut self.cache;
        let (w, h, px) = gfx()
            .render(r.w, r.h, k, |p| {
                p.with(warraq_ui::gfx::translate(-r.x, -r.y), |p| {
                    for o in objs {
                        render::object(p, &cx, o, c)
                    }
                })
            })
            .ok()?;
        gfx().encode(w, h, &px, false).ok()
    }
    fn paste(&mut self, plain: bool, cx: &mut Cx) {
        let ours = clipboard::custom(CLIP_NAME).and_then(|t| {
            CLIP.with(|c| {
                c.borrow_mut()
                    .as_mut()
                    .filter(|c| t.starts_with(&c.token.to_le_bytes()))
                    .map(|c| {
                        c.pastes += 1;
                        c.clone()
                    })
            })
        });
        if let Some(c) = ours.filter(|_| !plain) {
            return self.paste_clip(c, cx);
        }
        if let Some(s) = clipboard::text().filter(|s| !s.trim().is_empty() || self.typing.is_some())
        {
            let s = s.replace("\r\n", "\n");
            if self.typing.is_some() {
                return self.type_text(&s, 0);
            }
            if self.look().is_some() && self.sel.len() == 1 && plain {
                self.start_typing(self.sel[0], None, None);
                return self.type_text(&s, 0);
            }
            let s: String = s.chars().take(40_000).collect();
            let w = 480f32.min(self.deck.w - 80.);
            let r = self.centre(w, 40.);
            self.add(text_box(r, s.trim_end(), 20.));
            return;
        }
        if let Some(png) = clipboard::png() {
            return self.insert_picture(png, "png", None, cx);
        }
        for f in clipboard::files().into_iter().take(20) {
            let ext = f
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if IMAGES.contains(&&*ext) {
                if let Ok(b) = std::fs::read(&f) {
                    self.insert_picture(b, &ext, None, cx)
                }
            }
        }
    }
    pub fn paste_clip(&mut self, c: Clip, cx: &mut Cx) {
        let foreign = c.source != self.source_key();
        if let Some(f) = c.flow {
            if self.typing.is_some() {
                self.paste_flow(f)
            } else {
                let r = self.centre(420., 40.);
                let mut o = text_box(r, "", 20.);
                if let Some(b) = o.body_mut() {
                    b.flow = f
                }
                self.add(o);
            }
            return;
        }
        self.leave_text();
        if !c.objs.is_empty() {
            let d = c.pastes as f32 * 16.;
            let mut dropped = 0;
            self.change(0, |m| {
                let s = m.slide_mut();
                let mut next = s.next_id();
                let mut map = vec![];
                let mut new = vec![];
                for o in &c.objs {
                    let mut o = (**o).clone();
                    if foreign {
                        if matches!(o.kind, Kind::Other { .. }) {
                            dropped += 1;
                            continue;
                        }
                        strip_raw(&mut o)
                    }
                    o.ph = None;
                    if let Some(b) = o.body_mut() {
                        b.levels = None
                    }
                    map.push((o.id, next));
                    renumber(&mut o, &mut next);
                    o.shift(d, d);
                    new.push(o)
                }
                relink(&mut new, &map);
                m.sel = new.iter().map(|o| o.id).collect();
                let s = m.slide_mut();
                s.objs.extend(new.into_iter().map(Arc::new));
                s.reconnect()
            });
            if dropped > 0 {
                cx.toast(
                    cx.tr(
                        "Some objects can only be pasted in their own file.",
                        "بعض العناصر لا تُلصق إلا في ملفها الأصلي.",
                    )
                    .to_owned(),
                )
            }
            self.focus_stage = true;
            return;
        }
        let at = self.film.picked(self.cur).last().map_or(0, |i| i + 1);
        let n = c.slides.len();
        self.change(0, |m| {
            for (k, s) in c.slides.iter().enumerate() {
                let mut s = (**s).clone();
                s.id = m.deck.new_slide_id();
                if foreign {
                    let l = m.deck.layouts.iter().position(|l| l.name == c.names[k]);
                    s.layout = l.unwrap_or(m.deck.layouts.len() - 1);
                    (s.src, s.orig) = (None, None);
                    s.objs.retain(|o| !matches!(o.kind, Kind::Other { .. }));
                    for o in &mut s.objs {
                        strip_raw(Arc::make_mut(o))
                    }
                }
                m.deck.slides.insert(at + k, Arc::new(s))
            }
            m.cur = at;
            m.sel.clear()
        });
        self.film.pick_range(at, at + n - 1);
        self.film.reveal = true
    }
    pub fn insert_picture(&mut self, bytes: Vec<u8>, ext: &str, at: Option<Point>, cx: &mut Cx) {
        let bad = |cx: &mut Cx| {
            let s = cx.tr(
                "This picture could not be read. Use a PNG, JPEG, GIF, BMP, TIFF or WebP file.",
                "تعذّرت قراءة هذه الصورة. استخدم ملف PNG أو JPEG أو GIF أو BMP أو TIFF أو WebP.",
            );
            cx.error(s.to_owned())
        };
        if bytes.len() > 60_000_000 {
            let s = cx.tr("This picture is too large.", "هذه الصورة كبيرة جداً.");
            return cx.error(s.to_owned());
        }
        let Some((bytes, ext)) = office_picture(bytes, ext) else {
            return bad(cx);
        };
        let m = Arc::new(Media {
            bytes,
            ext,
            part: None,
        });
        let Some(Some(i)) = self.cache.image(&m).or_else(|| {
            // The size is needed now, so this one is decoded here.
            let i = warraq_ui::gfx::Image::decode(&m.bytes, 3000);
            self.cache.wanted.retain(|w| !Arc::ptr_eq(w, &m));
            self.cache.decoded(Decoded {
                key: Arc::as_ptr(&m) as usize,
                image: i.as_ref().map(|i| {
                    let (w, h) = i.size();
                    (w as u32, h as u32, i.pixels().to_vec())
                }),
            });
            Some(i)
        }) else {
            return bad(cx);
        };
        let (w, h) = i.size();
        if let Some(id) = self.picking.take() {
            return self.edit(0, &[id], |o| {
                let (fw, fh) = (o.r.w, o.r.h);
                if let Kind::Picture(p) = &mut o.kind {
                    p.media = Some(m.clone());
                    p.crop = cover_crop(w, h, fw, fh)
                }
            });
        }
        let empty = |o: &&Arc<Obj>| o.is_role(PhRole::Picture) && o.is_empty_ph();
        let sel = self.selected();
        let ph = sel
            .iter()
            .find(empty)
            .or_else(|| {
                self.slide()
                    .objs
                    .iter()
                    .find(empty)
                    .filter(|_| self.sel.is_empty() && at.is_none())
            })
            .map(|o| o.id);
        if let Some(id) = ph {
            self.leave_text();
            return self.edit(0, &[id], |o| {
                let mut n = picture(o.r, m.clone());
                if let Kind::Picture(p) = &mut n.kind {
                    p.crop = cover_crop(w, h, o.r.w, o.r.h)
                }
                (n.id, n.ph) = (o.id, o.ph.clone());
                *o = n
            });
        }
        let k = (self.deck.w * 0.6 / w).min(self.deck.h * 0.7 / h).min(0.75);
        let (w, h) = (w * k, h * k);
        let mut r = self.centre(w, h);
        if let Some(p) = at {
            r = rect(p.x - w / 2., p.y - h / 2., w, h)
        }
        self.add(picture(r, m));
    }

    // ---- arranging ----
    fn order(&mut self, how: &str) {
        let ids = self.sel.clone();
        self.change(0, |m| {
            let v = &mut m.slide_mut().objs;
            let on = |o: &Arc<Obj>| ids.contains(&o.id);
            match how {
                "front" | "back" => {
                    let (a, b): (Vec<_>, Vec<_>) = v.drain(..).partition(|o| on(o));
                    *v = if how == "front" {
                        b.into_iter().chain(a).collect()
                    } else {
                        a.into_iter().chain(b).collect()
                    }
                }
                "forward" => {
                    for i in (0..v.len().saturating_sub(1)).rev() {
                        if on(&v[i]) && !on(&v[i + 1]) {
                            v.swap(i, i + 1)
                        }
                    }
                }
                _ => {
                    for i in 1..v.len() {
                        if on(&v[i]) && !on(&v[i - 1]) {
                            v.swap(i, i - 1)
                        }
                    }
                }
            }
        })
    }
    /// Aligns to the slide with one object, to their common bounds with several.
    fn align(&mut self, how: &str) {
        let v: Vec<_> = self.selected().into_iter().filter(|o| !o.lock).collect();
        let Some(all) = v.iter().map(|o| o.bounds()).reduce(|a, b| a.union(&b)) else {
            return;
        };
        let area = if v.len() == 1 {
            rect(0., 0., self.deck.w, self.deck.h)
        } else {
            all
        };
        let ids: Vec<u32> = v.iter().map(|o| o.id).collect();
        self.edit(0, &ids, |o| {
            let b = o.bounds();
            let (mut dx, mut dy) = (0., 0.);
            match how {
                "left" => dx = area.x - b.x,
                "centre" => dx = area.center().x - b.center().x,
                "right" => dx = area.right() - b.right(),
                "top" => dy = area.y - b.y,
                "middle" => dy = area.center().y - b.center().y,
                _ => dy = area.bottom() - b.bottom(),
            }
            unglue(o);
            o.shift(dx, dy)
        })
    }
    fn distribute(&mut self, across: bool) {
        let mut v: Vec<_> = self.selected().into_iter().filter(|o| !o.lock).collect();
        if v.len() < 3 {
            return;
        }
        let at = |r: &Rect| if across { (r.x, r.w) } else { (r.y, r.h) };
        v.sort_by(|a, b| at(&a.bounds()).0.total_cmp(&at(&b.bounds()).0));
        let first = at(&v[0].bounds()).0;
        let last = at(&v[v.len() - 1].bounds());
        let sum: f32 = v.iter().map(|o| at(&o.bounds()).1).sum();
        let gap = (last.0 + last.1 - first - sum) / (v.len() - 1) as f32;
        let mut pos = first;
        let mut goal = vec![];
        for o in &v {
            let (p, l) = at(&o.bounds());
            goal.push((o.id, pos - p));
            pos += l + gap
        }
        let ids: Vec<u32> = v.iter().map(|o| o.id).collect();
        self.edit(0, &ids, |o| {
            let d = goal.iter().find(|g| g.0 == o.id).map_or(0., |g| g.1);
            unglue(o);
            if across {
                o.shift(d, 0.)
            } else {
                o.shift(0., d)
            }
        })
    }
    fn group(&mut self) {
        let ids = self.sel.clone();
        self.change(0, |m| {
            let s = m.slide_mut();
            let id = s.next_id();
            let on = |o: &Arc<Obj>| ids.contains(&o.id) && !o.lock && o.ph.is_none();
            let kids: Vec<_> = s.objs.iter().filter(|o| on(o)).cloned().collect();
            let Some(r) = kids.iter().map(|o| o.bounds()).reduce(|a, b| a.union(&b)) else {
                return;
            };
            if kids.len() < 2 {
                return;
            }
            let top = s.objs.iter().rposition(on).unwrap_or(0);
            let below = s.objs[..top].iter().filter(|o| on(o)).count();
            s.objs.retain(|o| !on(o));
            let mut g = Obj::new("Group", r, Kind::Group(kids));
            g.id = id;
            s.objs.insert(top - below, Arc::new(g));
            m.sel = vec![id]
        })
    }
    fn ungroup(&mut self) {
        let ids = self.sel.clone();
        self.change(0, |m| {
            let mut out = vec![];
            let mut sel = vec![];
            for o in m.slide_mut().objs.drain(..) {
                match &o.kind {
                    Kind::Group(v) if ids.contains(&o.id) && !o.lock => {
                        for c in v {
                            let mut c = (**c).clone();
                            // The group's rotation and flips move into each child.
                            let g = o.r.center();
                            let mut q = c.r.center();
                            if o.flip_h {
                                q.x = 2. * g.x - q.x;
                                c.flip_h = !c.flip_h;
                                c.rot = -c.rot
                            }
                            if o.flip_v {
                                q.y = 2. * g.y - q.y;
                                c.flip_v = !c.flip_v;
                                c.rot = -c.rot
                            }
                            let q = turn(q, g, o.rot);
                            let old = c.r.center();
                            c.shift(q.x - old.x, q.y - old.y);
                            c.rot = (c.rot + o.rot).rem_euclid(360.);
                            sel.push(c.id);
                            out.push(Arc::new(c))
                        }
                    }
                    _ => out.push(o),
                }
            }
            m.slide_mut().objs = out;
            if !sel.is_empty() {
                m.sel = sel
            }
        })
    }
    fn duplicate(&mut self) {
        let ids = self.sel.clone();
        self.change(0, |m| m.copy_objs(&ids, 16., 16.))
    }
    /// Copies objects on top and selects the copies.
    pub fn copy_objs(&mut self, ids: &[u32], dx: f32, dy: f32) {
        let s = self.slide_mut();
        let mut next = s.next_id();
        let mut map = vec![];
        let mut new = vec![];
        for o in s.objs.iter().filter(|o| ids.contains(&o.id)) {
            let mut o = (**o).clone();
            o.ph = None;
            o.lock = false;
            if let Some(b) = o.body_mut() {
                b.levels = None
            }
            map.push((o.id, next));
            renumber(&mut o, &mut next);
            o.shift(dx, dy);
            new.push(o)
        }
        relink(&mut new, &map);
        let sel = new.iter().map(|o| o.id).collect();
        s.objs.extend(new.into_iter().map(Arc::new));
        s.reconnect();
        self.sel = sel
    }
}
pub const IMAGES: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "jfif",
];
/// Office files hold PNG, JPEG, GIF, BMP and TIFF. Other formats become PNG.
fn office_picture(bytes: Vec<u8>, ext: &str) -> Option<(Vec<u8>, String)> {
    let kind = match &bytes[..bytes.len().min(4)] {
        [0x89, b'P', b'N', b'G'] => "png",
        [0xff, 0xd8, ..] => "jpeg",
        [b'G', b'I', b'F', _] => "gif",
        [b'B', b'M', ..] => "bmp",
        [b'I', b'I', ..] | [b'M', b'M', ..] => "tiff",
        _ => "",
    };
    if !kind.is_empty() {
        return Some((bytes, kind.into()));
    }
    let _ = ext;
    let i = warraq_ui::gfx::Image::decode(&bytes, 4000)?;
    let (w, h) = i.size();
    let png = gfx().encode(w as u32, h as u32, i.pixels(), false).ok()?;
    Some((png, "png".into()))
}
/// Gives an object and its children fresh ids.
pub fn renumber(o: &mut Obj, next: &mut u32) {
    o.id = *next;
    *next += 1;
    if let Kind::Group(v) = &mut o.kind {
        for c in v {
            renumber(Arc::make_mut(c), next)
        }
    }
}
/// Points copied connectors at copied shapes and frees the others.
fn relink(new: &mut [Obj], map: &[(u32, u32)]) {
    for o in new {
        if let Kind::Wire(w) = &mut o.kind {
            for j in [&mut w.from, &mut w.to] {
                *j = j.and_then(|j| {
                    let to = map.iter().find(|m| m.0 == j.obj)?.1;
                    Some(Joint { obj: to, ..j })
                })
            }
        }
    }
}
pub fn unglue(o: &mut Obj) {
    if let Kind::Wire(w) = &mut o.kind {
        (w.from, w.to) = (None, None)
    }
}
fn strip_raw(o: &mut Obj) {
    o.raw = None;
    if let Kind::Group(v) = &mut o.kind {
        v.retain(|c| !matches!(c.kind, Kind::Other { .. }));
        v.iter_mut().for_each(|c| strip_raw(Arc::make_mut(c)))
    }
}

/// Command arguments for colors: "none", "slot,r,g,b,a" or a hex value.
pub fn color_arg(c: Option<Color>) -> String {
    match c {
        None => "none".into(),
        Some(c) if c.a < 0. => format!("slot,{},{},{},{}", c.r, c.g, c.b, c.a),
        Some(c) => c.hex(),
    }
}
fn arg_color(s: &str) -> Option<Color> {
    if let Some(s) = s.strip_prefix("slot,") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        return match v[..] {
            [r, g, b, a] => Some(Color { r, g, b, a }),
            _ => None,
        };
    }
    Color::parse(s)
}
pub fn key_of(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    s.hash(&mut h);
    h.finish() | 1
}

// ---- menus ----
impl Minbar {
    pub fn layout_items(&self, cmd: &str, ar: bool) -> Vec<Item> {
        let cur = self.slide().layout;
        self.deck
            .layouts
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let it = item(cmd, layouts::label(l, ar)).arg(i.to_string());
                if cmd == "layout" {
                    it.check(i == cur)
                } else {
                    it
                }
            })
            .collect()
    }
    fn trans_items(&self, ar: bool) -> Vec<Item> {
        let cur = self.slide().trans;
        TRANS
            .iter()
            .map(|t| {
                item("trans", if ar { t.3 } else { t.2 })
                    .arg(t.1)
                    .check(t.0 == cur)
            })
            .collect()
    }
    pub fn arrange_items(&self, ar: bool) -> Vec<Item> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let s = self.selected();
        let any = !s.is_empty();
        let grouped = s.iter().any(|o| matches!(o.kind, Kind::Group(_)));
        vec![
            item("front", t("Bring to front", "إلى الأمام تماماً"))
                .icon("front")
                .key("Ctrl+Shift+]")
                .on(any),
            item("forward", t("Bring forward", "تقديم خطوة"))
                .icon("forward")
                .key("Ctrl+]")
                .on(any),
            item("backward", t("Send backward", "تأخير خطوة"))
                .icon("backward")
                .key("Ctrl+[")
                .on(any),
            item("back", t("Send to back", "إلى الخلف تماماً"))
                .icon("back")
                .key("Ctrl+Shift+[")
                .on(any),
            separator(),
            item("group", t("Group", "تجميع"))
                .icon("group")
                .key("Ctrl+G")
                .on(s.len() > 1),
            item("ungroup", t("Ungroup", "فك التجميع"))
                .key("Ctrl+Shift+G")
                .on(grouped),
            separator(),
            submenu(
                t("Align", "محاذاة"),
                vec![
                    item("align", t("Left", "يسار"))
                        .arg("left")
                        .icon("alignL")
                        .on(any),
                    item("align", t("Centre", "وسط"))
                        .arg("centre")
                        .icon("alignC")
                        .on(any),
                    item("align", t("Right", "يمين"))
                        .arg("right")
                        .icon("alignR")
                        .on(any),
                    item("align", t("Top", "أعلى"))
                        .arg("top")
                        .icon("alignT")
                        .on(any),
                    item("align", t("Middle", "منتصف"))
                        .arg("middle")
                        .icon("alignM")
                        .on(any),
                    item("align", t("Bottom", "أسفل"))
                        .arg("bottom")
                        .icon("alignB")
                        .on(any),
                    separator(),
                    item("disth", t("Distribute horizontally", "توزيع أفقي"))
                        .icon("distH")
                        .on(s.len() > 2),
                    item("distv", t("Distribute vertically", "توزيع عمودي"))
                        .icon("distV")
                        .on(s.len() > 2),
                ],
            ),
            item("rotate90", t("Rotate 90°", "تدوير ٩٠°"))
                .icon("rotateR")
                .on(any),
            item("fliph", t("Flip horizontally", "قلب أفقي"))
                .icon("flipH")
                .on(any),
            item("flipv", t("Flip vertically", "قلب عمودي"))
                .icon("flipV")
                .on(any),
            separator(),
            item("lock", t("Lock position and size", "قفل الموضع والحجم"))
                .icon("lockObj")
                .on(any)
                .check(any && s.iter().all(|o| o.lock)),
        ]
    }
    fn list_items(&self, ar: bool) -> Vec<Item> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let b = self.look().map(|l| l.1.bullet);
        let on = b.is_some();
        let x = |k: &str, l: String, v: Bullet| item("list", l).arg(k).on(on).check(b == Some(v));
        vec![
            x("num", t("1. 2. 3.", "1. 2. 3."), Bullet::Num),
            x(
                "numar",
                t("Arabic digits ١. ٢. ٣.", "أرقام عربية ١. ٢. ٣."),
                Bullet::NumAr,
            ),
            x(
                "abjad",
                t("Arabic letters أ. ب. ج.", "حروف عربية أ. ب. ج."),
                Bullet::Abjad,
            ),
            x("alpha", t("a. b. c.", "a. b. c."), Bullet::Alpha),
            x("roman", t("i. ii. iii.", "i. ii. iii."), Bullet::Roman),
            x("dash", t("Dashes", "شرطات"), Bullet::Char('–')),
        ]
    }
    fn space_items(&self) -> Vec<Item> {
        let v = self.look().map_or(1., |l| l.1.line.max(0.));
        let v = if v == 0. { 1. } else { v };
        [1., 1.15, 1.5, 2.]
            .iter()
            .map(|x| {
                item("spacing", format!("{x}"))
                    .arg(format!("{x}"))
                    .check((v - x).abs() < 0.01)
            })
            .collect()
    }
    pub fn context_items(&self, ar: bool) -> Vec<Item> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let mut v = vec![];
        if self.typing.is_some() {
            v.extend([
                item("cut", t("Cut", "قص")).icon("cut").key("Ctrl+X"),
                item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
                item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
                separator(),
                item("link", t("Link…", "رابط…")).icon("link").key("Ctrl+K"),
            ]);
        } else if self.sel.is_empty() {
            return vec![
                item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
                item("newslide", t("New slide", "شريحة جديدة"))
                    .icon("plus")
                    .key("Ctrl+M"),
                separator(),
                submenu(t("Layout", "التخطيط"), self.layout_items("layout", ar)),
                submenu(t("Transition", "الانتقال"), self.trans_items(ar)),
                item("hideslide", t("Hide in the show", "إخفاء في العرض"))
                    .icon("eyeOff")
                    .check(self.slide().hide),
                separator(),
                item("selectall", t("Select all", "تحديد الكل")).key("Ctrl+A"),
                item(
                    "presenthere",
                    t("Present from this slide", "عرض من هذه الشريحة"),
                )
                .icon("playFrom")
                .key("Shift+F5"),
            ];
        }
        let one = self.only();
        let cell = self.typing.as_ref().and_then(|x| x.cell);
        if let (Some(o), Some((i, j))) = (&one, cell) {
            if let Kind::Table(tb) = &o.kind {
                let c = &tb.rows[i].cells[j];
                let split = c.cols > 1 || c.rows > 1;
                v.extend([
                    separator(),
                    item("table", t("Insert row above", "إدراج صف أعلى"))
                        .arg("above")
                        .icon("insertRow"),
                    item("table", t("Insert row below", "إدراج صف أسفل"))
                        .arg("below")
                        .icon("insertRow"),
                    item("table", t("Insert column before", "إدراج عمود قبل"))
                        .arg("before")
                        .icon("insertCol"),
                    item("table", t("Insert column after", "إدراج عمود بعد"))
                        .arg("after")
                        .icon("insertCol"),
                    item("table", t("Delete row", "حذف الصف"))
                        .arg("delrow")
                        .on(tb.rows.len() > 1),
                    item("table", t("Delete column", "حذف العمود"))
                        .arg("delcol")
                        .on(tb.cols.len() > 1),
                    separator(),
                    item(
                        "table",
                        t("Merge with the next cell", "دمج مع الخلية التالية"),
                    )
                    .arg("right")
                    .icon("merge")
                    .on(j + (c.cols as usize) < tb.cols.len()),
                    item(
                        "table",
                        t("Merge with the cell below", "دمج مع الخلية أسفل"),
                    )
                    .arg("down")
                    .icon("merge")
                    .on(i + (c.rows as usize) < tb.rows.len()),
                    item("table", t("Split cell", "فصل الخلية"))
                        .arg("split")
                        .icon("unmerge")
                        .on(split),
                    item("cellfill", t("Cell shading…", "تظليل الخلية…")).icon("shading"),
                ])
            }
        }
        if self.typing.is_some() {
            return v;
        }
        v.extend([
            item("cut", t("Cut", "قص")).icon("cut").key("Ctrl+X"),
            item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
            item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
            item("duplicate", t("Duplicate", "تكرار"))
                .icon("dup")
                .key("Ctrl+D"),
            item("delete", t("Delete", "حذف")).icon("trash"),
            separator(),
        ]);
        if let Some(o) = &one {
            match &o.kind {
                Kind::Shape(_) if o.is_role(PhRole::Picture) => {
                    v.push(item("picture", t("Add a picture…", "إضافة صورة…")).icon("image"))
                }
                Kind::Shape(_) | Kind::Table(_) => v.push(
                    item("edittext", t("Edit text", "تحرير النص"))
                        .icon("textBox")
                        .key("F2"),
                ),
                Kind::Picture(_) => v.extend([
                    item("replacepic", t("Replace picture…", "استبدال الصورة…")).icon("image"),
                    item("crop", t("Crop", "اقتصاص")).icon("crop"),
                    item("picfit", t("Fill the frame", "ملء الإطار")).arg("fill"),
                    item("picfit", t("Fit inside the frame", "احتواء داخل الإطار")).arg("fit"),
                ]),
                Kind::Chart(_) => {
                    v.push(item("editchart", t("Edit chart…", "تحرير المخطط…")).icon("chart"))
                }
                _ => {}
            }
            v.push(item("alt", t("Description (alt text)…", "الوصف (نص بديل)…")).icon("note"));
            v.push(separator())
        }
        v.extend(self.arrange_items(ar));
        v
    }
    pub fn film_items(&self, ar: bool) -> Vec<Item> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let mut v = self.slide_items(ar);
        v.insert(0, separator());
        v.insert(
            0,
            item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
        );
        v.insert(0, item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"));
        v.insert(0, item("cut", t("Cut", "قص")).icon("cut").key("Ctrl+X"));
        v.push(separator());
        v.push(
            item(
                "presenthere",
                t("Present from this slide", "عرض من هذه الشريحة"),
            )
            .icon("playFrom")
            .key("Shift+F5"),
        );
        v
    }
    fn slide_items(&self, ar: bool) -> Vec<Item> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let p = self.film.picked(self.cur);
        let n = self.deck.slides.len();
        let (first, last) = (p[0], p[p.len() - 1]);
        vec![
            item("newslide", t("New slide", "شريحة جديدة"))
                .icon("plus")
                .key("Ctrl+M"),
            item("dupslide", t("Duplicate slide", "تكرار الشريحة")).icon("dup"),
            item("delslide", t("Delete slide", "حذف الشريحة")).icon("trash"),
            item("hideslide", t("Hide in the show", "إخفاء في العرض"))
                .icon("eyeOff")
                .check(self.slide().hide),
            separator(),
            submenu(t("Layout", "التخطيط"), self.layout_items("layout", ar)),
            submenu(t("Transition", "الانتقال"), self.trans_items(ar)),
            separator(),
            item("slideup", t("Move up", "نقل لأعلى"))
                .key("Ctrl+Shift+Up")
                .on(first > 0),
            item("slidedown", t("Move down", "نقل لأسفل"))
                .key("Ctrl+Shift+Down")
                .on(last + 1 < n),
            item("slidefirst", t("Move to the start", "نقل إلى البداية")).on(first > 0),
            item("slidelast", t("Move to the end", "نقل إلى النهاية")).on(last + 1 < n),
        ]
    }
    fn menu_list(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let look = self.look();
        let text = look.is_some();
        let (s, f) = look.unwrap_or((style(20.), ParaFmt::default()));
        let any = !self.sel.is_empty();
        let al = f.align;
        let start = !matches!(al, Align::Center | Align::End | Align::Justify);
        vec![
            (
                t("Edit", "تحرير"),
                vec![
                    item("undo", t("Undo", "تراجع"))
                        .icon("undo")
                        .key("Ctrl+Z")
                        .on(self.hist.can_undo()),
                    item("redo", t("Redo", "إعادة"))
                        .icon("redo")
                        .key("Ctrl+Y")
                        .on(self.hist.can_redo()),
                    separator(),
                    item("cut", t("Cut", "قص")).icon("cut").key("Ctrl+X"),
                    item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
                    item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
                    item("pasteplain", t("Paste text only", "لصق النص فقط")).key("Ctrl+Shift+V"),
                    item("duplicate", t("Duplicate", "تكرار"))
                        .icon("dup")
                        .key("Ctrl+D"),
                    item("delete", t("Delete", "حذف")).icon("trash").on(any),
                    separator(),
                    item("selectall", t("Select all", "تحديد الكل")).key("Ctrl+A"),
                    item("find", t("Find…", "بحث…"))
                        .icon("search")
                        .key("Ctrl+F"),
                    item("replace", t("Find and replace…", "بحث واستبدال…"))
                        .icon("replace")
                        .key("Ctrl+H"),
                ],
            ),
            (
                t("View", "عرض"),
                vec![
                    item("zoomin", t("Zoom in", "تكبير"))
                        .icon("zoomIn")
                        .key("Ctrl+="),
                    item("zoomout", t("Zoom out", "تصغير"))
                        .icon("zoomOut")
                        .key("Ctrl+-"),
                    item("zoomreset", t("Actual size", "الحجم الفعلي")).key("Ctrl+0"),
                    item("zoomfit", t("Fit the slide", "ملاءمة الشريحة"))
                        .key("Ctrl+9")
                        .check(self.fit),
                    separator(),
                    item("film", t("Slide panel", "لوحة الشرائح"))
                        .icon("slides")
                        .check(self.shown[0]),
                    item("notes", t("Speaker notes", "ملاحظات المتحدث"))
                        .icon("notes")
                        .check(self.shown[1]),
                    item("side", t("Format panel", "لوحة التنسيق"))
                        .icon("sliders")
                        .check(self.shown[2]),
                    item("sorter", t("Slide sorter", "فارز الشرائح"))
                        .icon("grid")
                        .check(self.sorter),
                    separator(),
                    item("present", t("Present from the start", "عرض من البداية"))
                        .icon("present")
                        .key("F5"),
                    item(
                        "presenthere",
                        t("Present from this slide", "عرض من هذه الشريحة"),
                    )
                    .icon("playFrom")
                    .key("Shift+F5"),
                    item("presenter", t("Presenter view", "شاشة المقدّم"))
                        .icon("notes")
                        .key("Alt+F5"),
                ],
            ),
            (
                t("Insert", "إدراج"),
                vec![
                    submenu(
                        t("New slide", "شريحة جديدة"),
                        self.layout_items("newslide", ar),
                    ),
                    separator(),
                    item("textbox", t("Text box", "مربع نص")).icon("textBox"),
                    item("shapes", t("Shape…", "شكل…")).icon("shapes"),
                    item("line", t("Line", "خط")).icon("line"),
                    item("arrow", t("Arrow", "سهم")).icon("arrow"),
                    item("elbow", t("Elbow connector", "موصل بزاوية")),
                    item("curve", t("Curved connector", "موصل منحنٍ")),
                    separator(),
                    item("picture", t("Picture…", "صورة…")).icon("image"),
                    item("tables", t("Table…", "جدول…")).icon("table"),
                    submenu(
                        t("Chart", "مخطط"),
                        chart::Kind::ALL
                            .iter()
                            .map(|k| item("chart", k.name(ar)).arg(k.name(false)).icon(k.icon()))
                            .collect(),
                    ),
                    separator(),
                    item("link", t("Link…", "رابط…"))
                        .icon("link")
                        .key("Ctrl+K")
                        .on(any || text),
                    item("slidenum", t("Slide number", "رقم الشريحة"))
                        .icon("pageNum")
                        .on(self.typing.is_some()),
                ],
            ),
            (t("Slide", "الشريحة"), self.slide_items(ar)),
            (
                t("Format", "تنسيق"),
                vec![
                    submenu(
                        t("Text", "النص"),
                        vec![
                            item("bold", t("Bold", "غامق"))
                                .icon("bold")
                                .key("Ctrl+B")
                                .on(text)
                                .check(s.weight > 500),
                            item("italic", t("Italic", "مائل"))
                                .icon("italic")
                                .key("Ctrl+I")
                                .on(text)
                                .check(s.italic),
                            item("underline", t("Underline", "تسطير"))
                                .icon("underline")
                                .key("Ctrl+U")
                                .on(text)
                                .check(s.underline),
                            item("strike", t("Strikethrough", "يتوسطه خط"))
                                .icon("strike")
                                .on(text)
                                .check(s.strike),
                            item("super", t("Superscript", "مرتفع"))
                                .icon("superscript")
                                .on(text)
                                .check(s.script > 0),
                            item("sub", t("Subscript", "منخفض"))
                                .icon("subscript")
                                .on(text)
                                .check(s.script < 0),
                            separator(),
                            item("sizeup", t("Larger", "أكبر"))
                                .icon("sizeUp")
                                .key("Ctrl+Shift+.")
                                .on(text),
                            item("sizedown", t("Smaller", "أصغر"))
                                .icon("sizeDown")
                                .key("Ctrl+Shift+,")
                                .on(text),
                            item("unlink", t("Remove link", "إزالة الرابط"))
                                .on(self.link_at().is_some()),
                            item("clearfmt", t("Clear formatting", "مسح التنسيق"))
                                .icon("clearFmt")
                                .on(text),
                        ],
                    ),
                    submenu(
                        t("Align text", "محاذاة النص"),
                        vec![
                            item("al", t("Align to the start", "محاذاة للبداية"))
                                .arg("start")
                                .icon("alignLeft")
                                .on(text)
                                .check(start),
                            item("al", t("Center", "توسيط"))
                                .arg("center")
                                .icon("alignCenter")
                                .key("Ctrl+E")
                                .on(text)
                                .check(al == Align::Center),
                            item("al", t("Align to the end", "محاذاة للنهاية"))
                                .arg("end")
                                .icon("alignRight")
                                .on(text)
                                .check(al == Align::End),
                            item("al", t("Justify", "ضبط"))
                                .arg("justify")
                                .icon("alignJustify")
                                .key("Ctrl+J")
                                .on(text)
                                .check(al == Align::Justify),
                        ],
                    ),
                    submenu(
                        t("Direction", "الاتجاه"),
                        vec![
                            item("dir", t("Right-to-left", "من اليمين لليسار"))
                                .arg("rtl")
                                .icon("rtl")
                                .on(text)
                                .check(f.rtl == Some(true)),
                            item("dir", t("Left-to-right", "من اليسار لليمين"))
                                .arg("ltr")
                                .icon("ltr")
                                .on(text)
                                .check(f.rtl == Some(false)),
                            item("dir", t("Direction from the text", "الاتجاه حسب النص"))
                                .arg("auto")
                                .on(text)
                                .check(f.rtl.is_none()),
                        ],
                    ),
                    submenu(t("Lists", "القوائم"), {
                        let mut v = vec![item("list", t("Bulleted list", "قائمة نقطية"))
                            .arg("dot")
                            .icon("bulletList")
                            .key("Ctrl+Shift+L")
                            .on(text)
                            .check(matches!(f.bullet, Bullet::Char(_)))];
                        v.extend(self.list_items(ar));
                        v.extend([
                            separator(),
                            item("indentmore", t("Increase indent", "زيادة المسافة البادئة"))
                                .icon("indentMore")
                                .on(text),
                            item("indentless", t("Decrease indent", "إنقاص المسافة البادئة"))
                                .icon("indentLess")
                                .on(text),
                        ]);
                        v
                    }),
                    submenu(t("Line spacing", "تباعد الأسطر"), self.space_items()),
                ],
            ),
            (t("Arrange", "ترتيب"), self.arrange_items(ar)),
            (
                t("Tools", "أدوات"),
                vec![
                    item("stats", t("Word count", "عدد الكلمات")),
                    item("templates", t("New from a template…", "جديد من قالب…")).icon("theme"),
                    submenu(
                        t("Print", "طباعة"),
                        [
                            ("slides", t("Full slides", "شرائح كاملة")),
                            ("2", t("Handout, 2 per page", "نشرة، شريحتان في الصفحة")),
                            ("3", t("Handout, 3 with lines", "نشرة، ٣ شرائح مع أسطر")),
                            ("6", t("Handout, 6 per page", "نشرة، ٦ شرائح في الصفحة")),
                            ("notes", t("Notes pages", "صفحات الملاحظات")),
                        ]
                        .into_iter()
                        .map(|(k, l)| item("printas", l).arg(k))
                        .collect(),
                    ),
                    item(
                        "exportpng",
                        t("Export this slide as PNG…", "تصدير الشريحة كصورة PNG…"),
                    )
                    .icon("image"),
                ],
            ),
        ]
    }
    fn toolbar_items(&self, ar: bool) -> Vec<ToolItem> {
        let t = |a: &str, b: &str| if ar { b } else { a }.to_owned();
        let look = self.look();
        let on = look.is_some();
        let (s, f) = look.unwrap_or((style(20.), ParaFmt::default()));
        let pal = self.deck.pal(self.slide());
        let b = |c: &str, l: String, i: &'static str| item(c, l).icon(i);
        let menu = |l: String, i: &'static str, sub: Vec<Item>| {
            ToolItem::Menu(Item {
                sub,
                ..item("", l).icon(i)
            })
        };
        let family = pal.font(&s.family).to_string();
        let al =
            |a: &str, l: String, i, v: bool| ToolItem::Button(b("al", l, i).arg(a).on(on).check(v));
        vec![
            ToolItem::Button(
                b("undo", t("Undo", "تراجع"), "undo")
                    .key("Ctrl+Z")
                    .on(self.hist.can_undo()),
            ),
            ToolItem::Button(
                b("redo", t("Redo", "إعادة"), "redo")
                    .key("Ctrl+Y")
                    .on(self.hist.can_redo()),
            ),
            ToolItem::Sep,
            ToolItem::Wide(b("newslide", t("Slide", "شريحة"), "plus")),
            ToolItem::Menu(Item {
                sub: self.layout_items("newslide", ar),
                ..item(
                    "",
                    t(
                        "Choose a layout for the new slide",
                        "اختر تخطيطاً للشريحة الجديدة",
                    ),
                )
                .icon("layout")
            }),
            ToolItem::Sep,
            ToolItem::Button(b("textbox", t("Text box", "مربع نص"), "textBox")),
            ToolItem::Button(b("shapes", t("Shapes", "الأشكال"), "shapes")),
            ToolItem::Button(b("line", t("Line", "خط"), "line")),
            ToolItem::Button(b("arrow", t("Arrow", "سهم"), "arrow")),
            ToolItem::Button(b("picture", t("Picture", "صورة"), "image")),
            ToolItem::Button(b("tables", t("Table", "جدول"), "table")),
            ToolItem::Button(b("chart", t("Chart", "مخطط"), "chart").arg("Column")),
            ToolItem::Sep,
            ToolItem::Combo {
                cmd: "font".into(),
                tip: t("Font", "الخط"),
                value: if on { family } else { String::new() },
                width: 140.,
                options: self.fonts.clone(),
                fonts: true,
            },
            ToolItem::Button(
                b("sizedown", t("Smaller", "أصغر"), "sizeDown")
                    .key("Ctrl+Shift+,")
                    .on(on),
            ),
            ToolItem::Combo {
                cmd: "size".into(),
                tip: t("Font size", "حجم الخط"),
                value: if on {
                    format!("{}", (s.size * 10.).round() / 10.)
                } else {
                    String::new()
                },
                width: 58.,
                options: Rc::new(SIZE_STEPS.iter().map(|s| format!("{s}")).collect()),
                fonts: false,
            },
            ToolItem::Button(
                b("sizeup", t("Larger", "أكبر"), "sizeUp")
                    .key("Ctrl+Shift+.")
                    .on(on),
            ),
            ToolItem::Button(
                b("bold", t("Bold", "غامق"), "bold")
                    .key("Ctrl+B")
                    .on(on)
                    .check(on && s.weight > 500),
            ),
            ToolItem::Button(
                b("italic", t("Italic", "مائل"), "italic")
                    .key("Ctrl+I")
                    .on(on)
                    .check(on && s.italic),
            ),
            ToolItem::Button(
                b("underline", t("Underline", "تسطير"), "underline")
                    .key("Ctrl+U")
                    .on(on)
                    .check(on && s.underline),
            ),
            ToolItem::Button(
                b("strike", t("Strikethrough", "يتوسطه خط"), "strike")
                    .on(on)
                    .check(on && s.strike),
            ),
            ToolItem::Button(b("textcolor", t("Text color", "لون النص"), "textColor").on(on)),
            ToolItem::Button(b("highlight", t("Highlight", "تمييز"), "highlighter").on(on)),
            ToolItem::Sep,
            al(
                "start",
                t("Align to the start", "محاذاة للبداية"),
                if ar { "alignRight" } else { "alignLeft" },
                on && !matches!(f.align, Align::Center | Align::End | Align::Justify),
            ),
            al(
                "center",
                t("Center", "توسيط"),
                "alignCenter",
                on && f.align == Align::Center,
            ),
            al(
                "end",
                t("Align to the end", "محاذاة للنهاية"),
                if ar { "alignLeft" } else { "alignRight" },
                on && f.align == Align::End,
            ),
            al(
                "justify",
                t("Justify", "ضبط"),
                "alignJustify",
                on && f.align == Align::Justify,
            ),
            ToolItem::Button(
                b("dir", t("Left-to-right", "من اليسار لليمين"), "ltr")
                    .arg("ltr")
                    .on(on)
                    .check(on && f.rtl == Some(false)),
            ),
            ToolItem::Button(
                b("dir", t("Right-to-left", "من اليمين لليسار"), "rtl")
                    .arg("rtl")
                    .on(on)
                    .check(on && f.rtl == Some(true)),
            ),
            ToolItem::Sep,
            ToolItem::Button(
                b("list", t("Bulleted list", "قائمة نقطية"), "bulletList")
                    .arg("dot")
                    .key("Ctrl+Shift+L")
                    .on(on)
                    .check(on && matches!(f.bullet, Bullet::Char(_))),
            ),
            menu(
                t("Numbered list", "قائمة مرقمة"),
                "numberList",
                self.list_items(ar),
            ),
            ToolItem::Button(
                b(
                    "indentless",
                    t("Decrease indent", "إنقاص المسافة البادئة"),
                    "indentLess",
                )
                .on(on),
            ),
            ToolItem::Button(
                b(
                    "indentmore",
                    t("Increase indent", "زيادة المسافة البادئة"),
                    "indentMore",
                )
                .on(on),
            ),
            menu(
                t("Line spacing", "تباعد الأسطر"),
                "lineSpacing",
                self.space_items(),
            ),
            ToolItem::Sep,
            ToolItem::Button(
                b(
                    "painter",
                    t("Copy text format", "نسخ تنسيق النص"),
                    "painter",
                )
                .on(on)
                .check(self.painter.is_some()),
            ),
            menu(t("Arrange", "ترتيب"), "front", self.arrange_items(ar)),
        ]
    }
}

impl Editor for Minbar {
    fn tool(&self) -> Tool {
        Tool::Minbar
    }
    fn ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        self.ar = ui.ar;
        self.cache.tick();
        self.cache.sync(&self.deck);
        if self.fonts.is_empty() {
            let mut v: Vec<String> = FONT_MENU
                .iter()
                .filter(|f| gfx().has_font(f))
                .map(|f| f.to_string())
                .collect();
            for f in gfx().families() {
                if !v.contains(&f) {
                    v.push(f)
                }
            }
            self.fonts = Rc::new(v)
        }
        if self.show.is_some() {
            self.show_ui(ui, area, cx);
            self.request_pictures(cx);
            return;
        }
        let wide = [area.w >= 620., area.h >= 420., area.w >= 860.];
        for (i, w) in wide.into_iter().enumerate() {
            self.shown[i] = self.panes[i].unwrap_or(w)
        }
        let (bar, rest) = area.top(40.);
        let (status, body) = rest.bottom_strip(30.);
        ui.p.fill(bar, ui.t.paper);
        ui.p.fill(rect(bar.x, bar.bottom() - 1., bar.w, 1.), ui.t.line);
        let items = self.toolbar_items(ui.ar);
        let (en, ar) = ("Present", "عرض");
        let show = [ToolItem::Wide(
            item("present", ui.tr(en, ar)).icon("present").key("F5"),
        )];
        let wide = ui.measure(ui.tr(en, ar), 13., 500) + 45.;
        let (end, tools) = bar.inset(8., 0.).end(wide, ui.ar);
        let mut run = ui.toolbar("minbar-tools", tools, &items);
        run = ui.toolbar("minbar-show", end, &show).or(run);
        self.status_bar(ui, status, cx);
        if self.sorter {
            self.sorter_ui(ui, body, cx)
        } else {
            let mut body = body;
            if self.shown[2] {
                let (r, b) = body.end(292f32.min(body.w * 0.6), ui.ar);
                self.side_ui(ui, r, cx);
                body = b
            }
            if self.shown[0] {
                let (r, b) = body.start(self.film_w, ui.ar);
                self.film_ui(ui, r, cx);
                let (line, b) = b.start(1., ui.ar);
                if let Some(d) = ui.splitter("film-w", line, true) {
                    let d = if ui.ar { -d } else { d };
                    self.film_w = (self.film_w + d).clamp(120., 320.)
                }
                body = b
            }
            if self.shown[1] {
                let (r, b) = body.bottom_strip(self.notes_h.min(body.h * 0.5));
                let (line, r) = r.top(1.);
                self.notes_ui(ui, r);
                if let Some(d) = ui.splitter("notes-h", line, false) {
                    self.notes_h = (self.notes_h - d).clamp(48., 360.)
                }
                body = b
            }
            self.stage_ui(ui, body, cx)
        }
        if let Some(r) = self.pickers(ui, bar) {
            run = Some(r)
        }
        if let Some((c, a)) = run {
            self.command(&c, &a, cx);
            if !matches!(&*c, "font" | "size") || self.typing.is_some() {
                self.focus_stage = true
            }
            ui.again()
        }
        self.dialog_ui(ui, cx);
        self.request_pictures(cx)
    }
    fn menus(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        if self.show.is_some() {
            return vec![];
        }
        self.menu_list(ar)
    }
    fn command(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool {
        if self.show.is_some() {
            return self.show_command(cmd, cx);
        }
        if self.gesture.is_some() {
            // A shortcut during a drag would change what the drag restores.
            return true;
        }
        let toggle = |v: bool, on: u16| if v { 400 } else { on };
        match cmd {
            "undo" | "redo" => {
                let now = self.snap();
                let r = if cmd == "undo" {
                    self.hist.undo(now)
                } else {
                    self.hist.redo(now)
                };
                if let Ok(s) = r {
                    self.restore(s);
                    self.film.reveal = true
                }
            }
            "copy" => {
                self.copy(cx);
            }
            "cut" => {
                if self.copy(cx) {
                    if self.typing.is_some() {
                        self.edit_text(0, |b, t| {
                            t.b = b.flow.delete(t.a, t.b);
                            t.a = t.b
                        })
                    } else if !self.sel.is_empty() && !self.film.focused {
                        self.delete_objs()
                    } else {
                        self.delete_slides()
                    }
                }
            }
            "paste" => self.paste(false, cx),
            "pasteplain" => self.paste(true, cx),
            "duplicate" => {
                if self.sel.is_empty() || self.film.focused {
                    self.duplicate_slides()
                } else {
                    self.leave_text();
                    self.duplicate()
                }
            }
            "delete" => {
                if self.typing.is_some() {
                    self.edit_text(0, |b, t| {
                        if t.a == t.b {
                            t.b = b.flow.right(t.b)
                        }
                        t.b = b.flow.delete(t.a, t.b);
                        t.a = t.b
                    })
                } else if self.sel.is_empty() || self.film.focused {
                    self.delete_slides()
                } else {
                    self.delete_objs()
                }
            }
            "selectall" => {
                if let Some(t) = &self.typing {
                    let end = self.body_of(t.id, t.cell).map(|b| b.flow.end());
                    if let (Some(t), Some(e)) = (&mut self.typing, end) {
                        (t.a, t.b) = (Default::default(), e)
                    }
                } else if self.film.focused {
                    self.film.pick_range(0, self.deck.slides.len() - 1)
                } else {
                    self.sel = self
                        .slide()
                        .objs
                        .iter()
                        .filter(|o| !o.lock && !o.hidden)
                        .map(|o| o.id)
                        .collect()
                }
            }
            "find" | "replace" => {
                let q = self.typing.as_ref().and_then(|t| {
                    let b = self.body_of(t.id, t.cell)?;
                    let s = b.flow.slice(t.a, t.b).text();
                    (!s.is_empty() && !s.contains('\n')).then_some(s)
                });
                let f = self.find.get_or_insert_with(Find::default);
                f.replace = cmd == "replace" || f.replace;
                f.focus = true;
                if let Some(q) = q {
                    f.query = TextEdit::all(q)
                }
                self.sorter = false
            }
            "zoomin" | "zoomout" => {
                let z = self.zoom * 100.;
                let z = if cmd == "zoomin" {
                    (z / 10. + 0.01).floor() + 1.
                } else {
                    (z / 10. - 0.01).ceil() - 1.
                };
                self.set_zoom(z / 10., None)
            }
            "zoomreset" => self.set_zoom(1., None),
            "zoomfit" => self.fit = true,
            "film" | "notes" | "side" => {
                let i = match cmd {
                    "film" => 0,
                    "notes" => 1,
                    _ => 2,
                };
                self.panes[i] = Some(!self.shown[i])
            }
            "sorter" => {
                self.leave_text();
                self.sorter = !self.sorter
            }
            "newslide" => self.insert_slide(arg.parse().ok()),
            "dupslide" => self.duplicate_slides(),
            "delslide" => self.delete_slides(),
            "hideslide" => {
                let h = !self.slide().hide;
                self.edit_slides(false, 0, |s| s.hide = h)
            }
            "slideup" | "slidedown" | "slidefirst" | "slidelast" => {
                let p = self.film.picked(self.cur);
                let n = self.deck.slides.len();
                let to = match cmd {
                    "slideup" if p[0] > 0 => p[0] - 1,
                    "slidedown" if p[p.len() - 1] + 1 < n => p[p.len() - 1] + 2,
                    "slidefirst" => 0,
                    "slidelast" => n,
                    _ => return true,
                };
                self.move_slides(&p, to)
            }
            "layout" => {
                if let Ok(l) = arg.parse() {
                    self.set_layout(l)
                }
            }
            "trans" => {
                if let Some(x) = TRANS.iter().find(|x| x.1 == arg) {
                    self.edit_slides(false, 0, |s| s.trans = x.0)
                }
            }
            "transall" => {
                let x = self.slide().trans;
                self.edit_slides(true, 0, |s| s.trans = x);
                cx.toast(
                    cx.tr("Applied to every slide", "طُبّق على كل الشرائح")
                        .to_owned(),
                )
            }
            "textbox" => {
                let r = self.centre(360., 48.);
                let id = self.add(text_box(r, "", 28.));
                self.start_typing(id, None, None)
            }
            "shapes" => self.popup = Some("shapes"),
            "tables" => self.popup = Some("tables"),
            "textcolor" => self.popup = Some("textcolor"),
            "highlight" => self.popup = Some("highlight"),
            "cellfill" => self.popup = Some("cellfill"),
            "shape" => {
                let (w, h) = if matches!(arg, "rect" | "roundRect") {
                    (240., 140.)
                } else {
                    (180., 180.)
                };
                let r = self.centre(w, h);
                self.add(shape(arg, r));
            }
            "line" | "arrow" | "elbow" | "curve" => {
                let route = match cmd {
                    "elbow" => Route::Elbow,
                    "curve" => Route::Curve,
                    _ => Route::Straight,
                };
                let h = if route == Route::Straight { 0. } else { 120. };
                let r = self.centre(260., h);
                let end = if cmd == "line" { Tip::None } else { Tip::Arrow };
                let (a, b) = (pt(r.x, r.y), pt(r.right(), r.bottom()));
                let (a, b) = if self.deck.rtl {
                    (pt(b.x, a.y), pt(a.x, b.y))
                } else {
                    (a, b)
                };
                self.add(wire(a, b, route, Tip::None, end));
            }
            "picture" | "replacepic" => {
                self.picking = None;
                if cmd == "replacepic" {
                    self.picking = self.only().map(|o| o.id)
                }
                cx.requests.push(Request::PickFile {
                    tag: "picture",
                    title: cx.tr("Choose a picture", "اختر صورة").into(),
                    exts: IMAGES.to_vec(),
                })
            }
            "table" => return self.table_command(arg),
            "chart" => {
                let k = chart::Kind::ALL
                    .into_iter()
                    .find(|k| k.name(false) == arg)
                    .unwrap_or_default();
                let mut c = chart::Chart::sample(k, cx.ar);
                c.rtl = self.deck.rtl;
                let r = self.centre(480., 300.);
                self.add(Obj::new("Chart", r, Kind::Chart(Arc::new(c))));
                self.open_chart()
            }
            "editchart" => self.open_chart(),
            "link" => {
                let u = self.link_at().map(|l| l.to_string()).unwrap_or_default();
                self.dialog = Some(Dialog::Link(TextEdit::all(u)))
            }
            "unlink" => self.set_link(None),
            "alt" => {
                if let Some(o) = self.only() {
                    let mut e = TextEdit::multi(&*o.alt);
                    e.select_all();
                    self.dialog = Some(Dialog::Alt(o.id, e))
                }
            }
            "slidenum" => {
                if let Some(t) = &self.typing {
                    let mut s = self.body_of(t.id, t.cell).map_or(style(20.), |b| {
                        b.flow.paras[t.b.para].style_at(t.b.byte).clone()
                    });
                    let old = s.clone();
                    s.object = FIELD_NUM;
                    let n = digits(self.cur + 1, self.deck.rtl);
                    self.edit_text(0, |b, t| {
                        let at = b.flow.delete(t.a, t.b);
                        t.b = b.flow.insert(at, &n, &s);
                        t.a = t.b;
                        t.style = Some(old.clone())
                    })
                }
            }
            "bold" => {
                let w = toggle(self.look().is_some_and(|l| l.0.weight > 500), 700);
                self.style_edit(0, |s| s.weight = w)
            }
            "italic" => {
                let v = !self.look().is_some_and(|l| l.0.italic);
                self.style_edit(0, |s| s.italic = v)
            }
            "underline" => {
                let v = !self.look().is_some_and(|l| l.0.underline);
                self.style_edit(0, |s| s.underline = v)
            }
            "strike" => {
                let v = !self.look().is_some_and(|l| l.0.strike);
                self.style_edit(0, |s| s.strike = v)
            }
            "super" | "sub" => {
                let want = if cmd == "super" { 1 } else { -1 };
                let v = if self.look().is_some_and(|l| l.0.script == want) {
                    0
                } else {
                    want
                };
                self.style_edit(0, |s| s.script = v)
            }
            "font" => {
                if !arg.trim().is_empty() {
                    let f: Arc<str> = arg.trim().into();
                    self.style_edit(0, |s| s.family = f.clone())
                }
            }
            "size" => {
                if let Some(z) = parse_num(arg).filter(|z| *z > 0.) {
                    let z = z.clamp(1., 400.);
                    self.style_edit(0, |s| s.size = z)
                }
            }
            "sizeup" | "sizedown" => {
                let up = cmd == "sizeup";
                self.style_edit(key_of("size"), |s| s.size = step_size(s.size, up))
            }
            "color" => {
                let c = arg_color(arg).unwrap_or(slot(INK));
                self.style_edit(0, |s| s.color = Some(c))
            }
            "marker" => {
                let c = arg_color(arg);
                self.style_edit(0, |s| s.highlight = c)
            }
            "clearfmt" => {
                let keep = |s: &mut Style| {
                    let base = style(s.size);
                    *s = Style {
                        object: s.object,
                        link: s.link.clone(),
                        ..base
                    }
                };
                self.style_edit(0, keep)
            }
            "al" => {
                let a = match arg {
                    "center" => Align::Center,
                    "end" => Align::End,
                    "justify" => Align::Justify,
                    _ => Align::Start,
                };
                self.para_edit(0, |f| f.align = a)
            }
            "dir" => {
                let v = match arg {
                    "rtl" => Some(true),
                    "ltr" => Some(false),
                    _ => None,
                };
                self.para_edit(0, |f| f.rtl = v)
            }
            "list" => {
                let want = match arg {
                    "num" => Bullet::Num,
                    "numar" => Bullet::NumAr,
                    "abjad" => Bullet::Abjad,
                    "alpha" => Bullet::Alpha,
                    "roman" => Bullet::Roman,
                    "dash" => Bullet::Char('–'),
                    _ => Bullet::Char('•'),
                };
                let now = self.look().map(|l| l.1.bullet).unwrap_or_default();
                let off = now == want || (arg == "dot" && matches!(now, Bullet::Char(_)));
                self.para_edit(0, |f| {
                    f.bullet = if off { Bullet::None } else { want };
                    f.margin = None
                })
            }
            "indentmore" => self.para_edit(0, |f| {
                f.level = (f.level + 1).min(8);
                f.margin = None
            }),
            "indentless" => self.para_edit(0, |f| {
                f.level = f.level.saturating_sub(1);
                f.margin = None
            }),
            "spacing" => {
                if let Some(v) = parse_num(arg) {
                    self.para_edit(0, |f| {
                        f.line = if v == 1. { 0. } else { v };
                        f.exact = 0.
                    })
                }
            }
            "painter" => {
                self.painter = match self.painter {
                    Some(_) => None,
                    None => self.look(),
                }
            }
            "front" | "forward" | "backward" | "back" => self.order(cmd),
            "group" => self.group(),
            "ungroup" => self.ungroup(),
            "align" => self.align(arg),
            "disth" => self.distribute(true),
            "distv" => self.distribute(false),
            "rotate90" => self.edit_sel(0, |o| {
                if !o.lock {
                    unglue(o);
                    o.rot = (o.rot + 90.).rem_euclid(360.)
                }
            }),
            "fliph" => self.edit_sel(0, |o| {
                if !o.lock {
                    unglue(o);
                    o.flip_h = !o.flip_h
                }
            }),
            "flipv" => self.edit_sel(0, |o| {
                if !o.lock {
                    unglue(o);
                    o.flip_v = !o.flip_v
                }
            }),
            "lock" => {
                let v = !self.selected().iter().all(|o| o.lock);
                self.edit_sel(0, |o| o.lock = v)
            }
            "edittext" => {
                if let Some(o) = self.only() {
                    self.edit_or_open(&o, cx)
                }
            }
            "crop" => {
                self.leave_text();
                self.crop = match self.crop {
                    Some(_) => None,
                    None => self
                        .only()
                        .filter(|o| matches!(&o.kind, Kind::Picture(p) if p.media.is_some()))
                        .map(|o| o.id),
                }
            }
            "picfit" => self.fit_picture(arg),
            "stats" => self.dialog = Some(Dialog::Stats),
            "templates" => self.dialog = Some(Dialog::Templates(vec![])),
            "template" => cx.requests.push(Request::Open {
                name: templates::LIST
                    .iter()
                    .find(|t| t.0 == arg)
                    .map_or("", |t| if cx.ar { t.2 } else { t.1 })
                    .into(),
                editor: Box::new(Minbar::new(templates::build(arg, cx.ar))),
            }),
            "printas" => {
                self.paper.set(match arg {
                    "notes" => pages::Paper::Notes,
                    n => n
                        .parse()
                        .map_or(pages::Paper::Slides, pages::Paper::Handout),
                });
                cx.requests.push(Request::Command("print"))
            }
            "exportpng" => self.export_png(cx),
            "present" => self.start_show(0, false, cx),
            "presenthere" => self.start_show(self.cur, false, cx),
            "presenter" => self.start_show(self.cur, true, cx),
            _ => return false,
        }
        true
    }
    fn revision(&self) -> u64 {
        self.rev
    }
    fn formats(&self) -> Vec<Format> {
        vec![Format {
            ext: "pptx",
            label: "PowerPoint (.pptx)".into(),
            full: true,
        }]
    }
    fn save(&mut self, ext: &str) -> Result<SaveJob, String> {
        if ext != "pptx" {
            return Err(format!("Minbar cannot write .{ext} files."));
        }
        self.flush_field();
        let deck = self.deck.clone();
        Ok(Box::new(move || write::pptx(&deck)))
    }
    fn losses(&self, ar: bool) -> Vec<String> {
        self.deck
            .losses
            .iter()
            .map(|l| if ar { l.1.clone() } else { l.0.clone() })
            .collect()
    }
    fn pages(&self) -> Option<Box<dyn Pages>> {
        Some(Box::new(pages::Printed::new(
            self.deck.clone(),
            self.paper.take(),
            self.ar,
        )))
    }
    fn picked(&mut self, tag: &str, path: PathBuf, bytes: Vec<u8>, cx: &mut Cx) {
        if tag == "picture" {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            self.insert_picture(bytes, &ext, None, cx)
        }
    }
    fn dropped(&mut self, ext: &str, bytes: &[u8], cx: &mut Cx) -> bool {
        if !IMAGES.contains(&ext) || self.show.is_some() {
            return false;
        }
        self.insert_picture(bytes.to_vec(), ext, None, cx);
        true
    }
    fn finished(&mut self, tag: &str, result: Box<dyn std::any::Any + Send>, _cx: &mut Cx) {
        if tag == "image" {
            if let Ok(d) = result.downcast::<Decoded>() {
                self.cache.decoded(*d);
                self.film.forget()
            }
        }
    }
    fn suspend(&mut self) {
        self.cancel_gesture();
        self.cache.clear();
        self.film.release()
    }
    fn view_state(&self) -> String {
        format!(
            "{};{};{}",
            self.cur,
            if self.fit { 0. } else { self.zoom },
            self.film_w
        )
    }
    fn restore_view(&mut self, s: &str) {
        let v: Vec<f32> = s
            .split(';')
            .filter_map(|x| x.parse().ok())
            .filter(|x: &f32| x.is_finite())
            .collect();
        if let [slide, zoom, film] = v[..] {
            self.go(slide.max(0.) as usize);
            if zoom > 0. {
                self.fit = false;
                self.zoom = zoom.clamp(0.1, 4.)
            }
            self.film_w = film.clamp(120., 320.)
        }
    }
    fn plain_text(&self) -> String {
        let mut out = String::new();
        for s in &self.deck.slides {
            for o in &s.objs {
                o.each_body(&mut |_, _, b| {
                    if !b.flow.is_empty() {
                        out += &b.flow.text().replace(BREAK, "\n");
                        out.push('\n')
                    }
                })
            }
            if !s.notes.is_empty() {
                out += &s.notes;
                out.push('\n')
            }
        }
        out
    }
}
pub fn parse_num(s: &str) -> Option<f32> {
    let s: String = s
        .trim()
        .chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - 0x660) as u8),
            '٫' | ',' => '.',
            c => c,
        })
        .filter(|c| !matches!(c, '%' | '٪' | '°' | '\u{200e}' | '\u{200f}'))
        .collect();
    s.trim().parse().ok().filter(|v: &f32| v.is_finite())
}
pub fn step_size(z: f32, up: bool) -> f32 {
    if up {
        SIZE_STEPS
            .iter()
            .copied()
            .find(|s| *s > z + 0.01)
            .unwrap_or((z + 12.).min(400.))
    } else {
        SIZE_STEPS
            .iter()
            .rev()
            .copied()
            .find(|s| *s < z - 0.01)
            .unwrap_or((z - 1.).max(1.))
    }
}

// ---- frame parts ----
impl Minbar {
    fn request_pictures(&mut self, cx: &mut Cx) {
        for m in self.cache.wanted.drain(..) {
            cx.requests.push(Request::Work {
                tag: "image",
                job: Box::new(move || Box::new(render::decode_job(m))),
            })
        }
    }
    fn export_png(&mut self, cx: &mut Cx) {
        self.leave_text();
        self.cache.wait = true;
        let px = render::pixels(&self.deck, self.cur, 1920., false, cx.ar, &mut self.cache);
        self.cache.wait = false;
        let name = self.slide().title();
        let name: String = name
            .chars()
            .filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c))
            .take(60)
            .collect();
        let name = if name.trim().is_empty() {
            format!("{} {}", cx.tr("Slide", "شريحة"), self.cur + 1)
        } else {
            name.trim().into()
        };
        match px {
            Some((w, h, px)) => cx.requests.push(Request::SaveFile {
                name,
                ext: "png",
                job: Box::new(move || {
                    gfx()
                        .encode(w, h, &px, false)
                        .map_err(|e| e.message().to_string())
                }),
            }),
            None => cx.error(
                cx.tr(
                    "The slide could not be drawn as a picture.",
                    "تعذّر رسم الشريحة كصورة.",
                )
                .to_owned(),
            ),
        }
    }
    fn status_bar(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        ui.p.fill(r, ui.t.paper);
        ui.p.fill(rect(r.x, r.y, r.w, 1.), ui.t.line);
        let (zoom, r) = r.inset(8., 0.).end(212f32.min(r.w * 0.5), ui.ar);
        let mut z = self.zoom;
        if ui.zoom_control(zoom, &mut z, (0.1, 4.)) && (z - self.zoom).abs() > 0.006 {
            self.set_zoom(z, None)
        }
        let (fit, mut r) = r.end(30., ui.ar);
        let tip = ui.tr("Fit the slide", "ملاءمة الشريحة").to_owned();
        if ui
            .icon_button("fit", fit.inset(2., 2.), "fitW", &tip, self.fit, true)
            .clicked
        {
            self.fit = true
        }
        let panes = [
            (
                "side",
                "sliders",
                ui.tr("Format panel", "لوحة التنسيق").to_owned(),
                2,
            ),
            (
                "notes",
                "notes",
                ui.tr("Speaker notes", "ملاحظات المتحدث").to_owned(),
                1,
            ),
            (
                "film",
                "slides",
                ui.tr("Slide panel", "لوحة الشرائح").to_owned(),
                0,
            ),
        ];
        for (cmd, icon, tip, i) in panes {
            let (b, rest) = r.end(30., ui.ar);
            r = rest;
            if ui
                .icon_button(cmd, b.inset(2., 2.), icon, &tip, self.shown[i], true)
                .clicked
            {
                self.command(cmd, "", cx);
                ui.again()
            }
        }
        if self.words.0 != self.rev {
            self.words = (self.rev, self.deck.words())
        }
        let (n, i) = (self.deck.slides.len(), self.cur + 1);
        let s = if ui.ar {
            digits(format!("الشريحة {i} من {n}"), true)
        } else {
            format!("Slide {i} of {n}")
        };
        let w = ui.measure(&s, 12.5, 500) + 18.;
        let (a, r) = r.start(w, ui.ar);
        ui.label(a, &s, 12.5, 500, ui.t.ink2, Align::Start);
        let s = if ui.ar {
            digits(format!("{} كلمة", self.words.1), true)
        } else {
            format!("{} words", self.words.1)
        };
        if ui.measure(&s, 12.5, 400) < r.w {
            ui.label(r, &s, 12.5, 400, ui.t.ink3, Align::Start)
        }
    }
    fn notes_ui(&mut self, ui: &mut Ui, r: Rect) {
        let s = self.slide().clone();
        if self.notes_of.0 != s.id || self.notes_of.1 != s.notes {
            self.notes = TextEdit::multi(&*s.notes);
            self.notes_of = (s.id, s.notes.clone())
        }
        ui.p.fill(r, ui.t.paper);
        let label = ui.tr("Speaker notes", "ملاحظات المتحدث").to_owned();
        let hint = ui
            .tr(
                "Click to add notes for this slide",
                "انقر لإضافة ملاحظات لهذه الشريحة",
            )
            .to_owned();
        let mut e = std::mem::take(&mut self.notes);
        if ui.text_box("notes-box", r.inset(8., 6.), &label, &hint, &mut e) {
            let text: String = e.text.chars().take(100_000).collect();
            self.notes_of.1 = text.clone();
            self.change(key_of("notes") ^ s.id << 1, |m| m.slide_mut().notes = text)
        }
        self.notes = e;
        if ui.box_focused("notes-box") {
            self.film.focused = false
        }
    }
    pub fn set_zoom(&mut self, z: f32, about: Option<Point>) {
        let z = z.clamp(0.1, 4.);
        if let Some(p) = about {
            // `p` is relative to the stage centre; the slide point under it stays put.
            let k = z / self.zoom;
            self.pan = pt(p.x - (p.x - self.pan.x) * k, p.y - (p.y - self.pan.y) * k)
        } else {
            let k = z / self.zoom;
            self.pan = pt(self.pan.x * k, self.pan.y * k)
        }
        self.zoom = z;
        self.fit = false
    }
    /// Layout of the text being edited.
    pub fn typing_layout(&mut self) -> Option<Rc<BodyLayout>> {
        let t = self.typing.as_ref()?;
        let (id, cell) = (t.id, t.cell);
        let s = self.slide().clone();
        let o = obj_ref(&s.objs, id)?.clone();
        let cx = Ctx::new(&self.deck, &s, self.cur, true, false);
        self.cache.sync(&self.deck);
        self.cache
            .body(&o, cell, &cx, if cell.is_some() { &cx.number } else { "" })
    }
}
