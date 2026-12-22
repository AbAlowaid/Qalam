//! The document window: state, history, commands, menus, toolbar and status bar.
use crate::{
    date::Stamp,
    dialogs::Dialog,
    draw,
    model::*,
    output,
    panels::{Find, Side},
    picture,
    raster::Raster,
    read::{OpenError, Source},
    view::{Fit, Gesture, Typing, View, What},
    write,
};
use serde::{Deserialize, Serialize};
use std::{any::Any, collections::HashMap, path::PathBuf, rc::Rc, sync::Arc};
use warraq_ui::{
    clipboard,
    edit::{History, TextEdit},
    editor::*,
    gfx::{gfx, Image},
    text::Align,
    theme::*,
    ui::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Select,
    Pan,
    Text,
    Pen,
    Eraser,
    Markup(Kind),
    Shape(Kind),
    Mark(Kind),
    Date,
    Link,
    Note,
    Whiteout,
    Redact,
}
/// Settings for new objects.
pub struct Props {
    pub ink: Color,
    pub ink_width: f32,
    pub highlight: Color,
    pub rule: Color,
    pub stroke: Color,
    pub stroke_width: f32,
    pub fill: Option<Color>,
    pub mark: Color,
    pub style: TextStyle,
}
/// A file that needs a password first.
pub struct Locked {
    pub bytes: Arc<Vec<u8>>,
    pub password: TextEdit,
    pub wrong: bool,
    pub busy: bool,
}
pub struct Qalam {
    pub st: State,
    pub hist: History<State>,
    pub main: Option<Arc<Source>>,
    pub locked: Option<Locked>,
    pub act: Act,
    pub props: Props,
    pub stamp: Stamp,
    pub sel: Vec<u64>,
    /// Selected page text: (page, byte) of the anchor and the caret.
    pub text_sel: Option<((usize, usize), (usize, usize))>,
    pub typing: Option<Typing>,
    pub gesture: Option<Gesture>,
    pub view: View,
    pub side: Side,
    pub find: Find,
    pub dialog: Option<Dialog>,
    pub raster: Raster,
    pub ready: HashMap<u64, draw::Ready>,
    pub images: HashMap<usize, (Arc<Asset>, Option<Image>)>,
    /// Form field with keyboard focus: page and index in its source.
    pub at_field: Option<(usize, usize)>,
    /// Where the context menu was opened.
    pub menu_at: Option<(usize, Point)>,
    /// Where merged or picked content goes.
    pub insert_at: usize,
    /// Set once the interface language is known and defaults follow it.
    greeted: bool,
    /// The first frame gives the pages, or the password box, keyboard focus.
    ready_for_keys: bool,
    fonts: Rc<Vec<String>>,
    sizes: Rc<Vec<String>>,
    widths: Rc<Vec<String>>,
}
#[derive(Serialize, Deserialize)]
struct Copied {
    obj: Obj,
    asset: Option<(Vec<u8>, bool, u32, u32)>,
}
const CLIP: &str = "Warraq.Qalam";
pub const IMAGES: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "webp"];

impl Qalam {
    pub fn new(pages: Vec<Arc<Page>>, main: Option<Arc<Source>>, ar: bool) -> Qalam {
        Qalam {
            st: State {
                pages: Arc::new(pages),
                forms: Arc::default(),
                rev: uid(),
            },
            hist: History::default(),
            side: Side::new(main.as_ref().is_some_and(|m| m.pages.len() > 1)),
            main,
            locked: None,
            act: Act::Select,
            props: Props {
                ink: rgb(0x1f3fbf),
                ink_width: 2.,
                highlight: rgb(0xffe14d),
                rule: rgb(0xd32f2f),
                stroke: rgb(0xbf3b24),
                stroke_width: 2.,
                fill: None,
                mark: Color::BLACK,
                style: TextStyle {
                    family: if ar { "Noto Naskh Arabic" } else { "Arimo" }.into(),
                    ..Default::default()
                },
            },
            stamp: Stamp::new(ar),
            sel: vec![],
            text_sel: None,
            typing: None,
            gesture: None,
            view: View::default(),
            find: Find::default(),
            dialog: None,
            raster: Raster::default(),
            ready: HashMap::new(),
            images: HashMap::new(),
            at_field: None,
            menu_at: None,
            insert_at: 0,
            greeted: false,
            ready_for_keys: false,
            fonts: Rc::default(),
            sizes: Rc::new(
                [
                    8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 60, 72, 96,
                ]
                .map(|v: i32| v.to_string())
                .to_vec(),
            ),
            widths: Rc::new(
                ["0.5", "1", "1.5", "2", "3", "4", "6", "8", "12", "16", "24"]
                    .map(String::from)
                    .to_vec(),
            ),
        }
    }
    pub fn from_source(s: Source, ar: bool) -> Qalam {
        let s = Arc::new(s);
        Qalam::new(s.state(), Some(s), ar)
    }
    pub fn from_locked(bytes: Vec<u8>, ar: bool) -> Qalam {
        let mut q = Qalam::new(vec![Arc::new(Page::blank(A4.0, A4.1))], None, ar);
        q.locked = Some(Locked {
            bytes: Arc::new(bytes),
            password: TextEdit::new(""),
            wrong: false,
            busy: false,
        });
        q
    }
    /// One undoable change. Equal non-zero keys in a row join into one step.
    pub fn change(&mut self, key: u64, f: impl FnOnce(&mut State)) {
        let before = self.st.clone();
        f(&mut self.st);
        self.st.rev = uid();
        self.hist.push(before, key)
    }
    /// Records a change that a gesture or typing already made.
    pub fn commit(&mut self, before: State) {
        self.st.rev = uid();
        self.hist.push(before, 0)
    }
    fn restore(&mut self, s: State) {
        self.st = s;
        self.sel.retain(|id| self.st.page_of(*id).is_some());
        self.text_sel = None;
        self.at_field = None;
        self.side.clamp(self.st.pages.len())
    }
    pub fn selected(&self) -> Vec<Arc<Obj>> {
        self.sel
            .iter()
            .filter_map(|id| self.st.page_of(*id).map(|x| x.1.clone()))
            .collect()
    }
    /// Changes every selected object.
    pub fn edit_sel(&mut self, key: u64, f: impl Fn(&mut Obj)) {
        let ids = match &self.typing {
            Some(Typing {
                what: What::Obj(id),
                ..
            }) => vec![*id],
            _ => self.sel.clone(),
        };
        if ids.is_empty() {
            return;
        }
        // While typing, the whole session is one step.
        if self.typing.is_some() {
            for id in ids {
                self.st.edit(id, &f)
            }
            self.st.rev = uid()
        } else {
            self.change(key, |s| ids.iter().for_each(|id| s.edit(*id, &f)))
        }
    }
    pub fn delete_sel(&mut self) {
        let ids = std::mem::take(&mut self.sel);
        if !ids.is_empty() {
            self.change(0, |s| ids.iter().for_each(|id| s.remove(*id)))
        }
    }
    /// Adds objects to a page and selects them.
    pub fn add(&mut self, page: usize, objs: Vec<Obj>) {
        self.sel = objs.iter().map(|o| o.id).collect();
        self.change(0, |s| {
            if let Some(p) = s.page_mut(page) {
                p.objs.extend(objs.into_iter().map(Arc::new))
            }
        })
    }
    /// Places a new object in the middle of what is visible.
    pub fn place(&mut self, mut o: Obj, cx: &mut Cx) {
        let (page, c) = self.view_center();
        let Some(p) = self.st.pages.get(page) else {
            return;
        };
        let v = p.view();
        let k = (v.w * 0.8 / o.w.max(1.))
            .min(v.h * 0.8 / o.h.max(1.))
            .min(1.);
        (o.w, o.h) = (o.w * k, o.h * k);
        o.x = (c.x - o.w / 2.).clamp(v.x, (v.right() - o.w).max(v.x));
        o.y = (c.y - o.h / 2.).clamp(v.y, (v.bottom() - o.h).max(v.y));
        if p.rot % 360 != 0 {
            o.rot = -p.rot as f32
        }
        self.act = Act::Select;
        self.add(page, vec![o]);
        self.reveal_sel();
        let _ = cx;
    }
    pub fn place_image(&mut self, bytes: &[u8], cx: &mut Cx) -> bool {
        let Some(a) = picture::load(bytes) else {
            cx.error(
                cx.tr("That image could not be read.", "تعذّرت قراءة هذه الصورة.")
                    .to_owned(),
            );
            return false;
        };
        let mut o = Obj::new(
            Kind::Image,
            rect(0., 0., a.w as f32 * 0.75, a.h as f32 * 0.75),
        );
        let k = (320. / o.w).min(320. / o.h).min(1.);
        (o.w, o.h) = (o.w * k, o.h * k);
        o.width = 0.;
        o.asset = Some(Arc::new(a));
        self.place(o, cx);
        true
    }
    fn copy(&mut self) -> bool {
        if let Some(t) = &self.typing {
            if !t.edit.selected().is_empty() {
                clipboard::set_text(t.edit.selected())
            }
            return true;
        }
        if let Some(s) = self.selected_text() {
            clipboard::set_text(&s);
            return true;
        }
        let objs = self.selected();
        if objs.is_empty() {
            return true;
        }
        let list: Vec<Copied> = objs
            .iter()
            .map(|o| Copied {
                obj: (**o).clone(),
                asset: o
                    .asset
                    .as_ref()
                    .map(|a| (a.bytes.clone(), a.jpeg, a.w, a.h)),
            })
            .collect();
        let text: Vec<&str> = objs
            .iter()
            .map(|o| {
                if o.text.is_empty() {
                    &o.url[..]
                } else {
                    &o.text
                }
            })
            .filter(|t| !t.is_empty())
            .collect();
        let png = match &objs[..] {
            [o] => o.asset.as_ref().and_then(|a| {
                if !a.jpeg {
                    return Some(a.bytes.clone());
                }
                let i = Image::decode(&a.bytes, 8192)?;
                gfx()
                    .encode(i.size().0 as u32, i.size().1 as u32, i.pixels(), false)
                    .ok()
            }),
            _ => None,
        };
        clipboard::set(clipboard::Data {
            text: Some(text.join("\n")).filter(|t| !t.is_empty()),
            png,
            custom: serde_json::to_vec(&list).ok().map(|v| (CLIP, v)),
            ..Default::default()
        });
        true
    }
    fn paste(&mut self, cx: &mut Cx) {
        if let Some(t) = &mut self.typing {
            if let Some(s) = clipboard::text() {
                t.edit.insert(&s.replace("\r\n", "\n"));
                self.typed()
            }
            return;
        }
        if let Some(v) = clipboard::custom(CLIP)
            .and_then(|b| serde_json::from_slice::<Vec<Copied>>(&b).ok())
            .filter(|v| !v.is_empty())
        {
            let page = self.view_center().0;
            let here = self.st.pages[page].view();
            let taken = |x: f32, y: f32| {
                self.st.pages[page]
                    .objs
                    .iter()
                    .any(|o| (o.x - x).abs() + (o.y - y).abs() < 1.)
            };
            let mut by = 0.;
            while taken(v[0].obj.x + by, v[0].obj.y + by) && by < 400. {
                by += 12.
            }
            let objs = v
                .into_iter()
                .filter(|c| {
                    [c.obj.x, c.obj.y, c.obj.w, c.obj.h]
                        .iter()
                        .all(|v| v.is_finite())
                })
                .map(|c| {
                    let mut o = c.obj;
                    o.id = uid();
                    o.x = (o.x + by).min(here.right() - 12.);
                    o.y = (o.y + by).min(here.bottom() - 12.);
                    o.tag.clear();
                    o.asset = c
                        .asset
                        .map(|(bytes, jpeg, w, h)| Arc::new(Asset { bytes, jpeg, w, h }));
                    o
                })
                .collect();
            self.act = Act::Select;
            self.add(page, objs);
            return;
        }
        if let Some(b) = clipboard::png() {
            self.place_image(&b, cx);
            return;
        }
        for f in clipboard::files() {
            let ext = f
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if IMAGES.contains(&&ext[..]) {
                if let Ok(b) = std::fs::read(f) {
                    self.place_image(&b, cx);
                }
                return;
            }
        }
        if let Some(s) = clipboard::text().filter(|s| !s.trim().is_empty()) {
            let mut o = Obj::new(Kind::Text, rect(0., 0., 10., 10.));
            o.text = s.replace("\r\n", "\n").trim_end().to_owned();
            o.style = self.props.style.clone();
            o.auto = true;
            draw::fit(&mut o);
            if o.w > 420. {
                o.auto = false;
                o.w = 420.;
                draw::fit(&mut o)
            }
            self.place(o, cx)
        }
    }
    fn duplicate(&mut self) {
        let objs = self.selected();
        let Some(page) = objs
            .first()
            .and_then(|o| self.st.page_of(o.id))
            .map(|x| x.0)
        else {
            return;
        };
        let copies = objs
            .iter()
            .map(|o| {
                let mut c = (**o).clone();
                (c.id, c.origin, c.native, c.replaces) = (uid(), None, false, None);
                c.tag.clear();
                c.x += 12.;
                c.y += 12.;
                c
            })
            .collect();
        self.add(page, copies)
    }
    fn restack(&mut self, front: bool) {
        let ids = self.sel.clone();
        let pages: std::collections::BTreeSet<usize> = ids
            .iter()
            .filter_map(|i| self.st.page_of(*i).map(|x| x.0))
            .collect();
        if ids.is_empty() {
            return;
        }
        self.change(0, |s| {
            for p in pages {
                s.detach_page(p);
                if let Some(p) = s.page_mut(p) {
                    let (mut a, mut b): (Vec<_>, Vec<_>) =
                        p.objs.drain(..).partition(|o| ids.contains(&o.id));
                    if front {
                        std::mem::swap(&mut a, &mut b)
                    }
                    a.append(&mut b);
                    p.objs = a
                }
            }
        })
    }
    /// Marks up the selected page text.
    fn mark_text(&mut self, kind: Kind) -> bool {
        let list = self.selected_rects();
        if list.is_empty() {
            return false;
        }
        let quote = self.selected_text().unwrap_or_default();
        let mut objs = vec![];
        for (page, rects) in list {
            if kind == Kind::Redact || kind == Kind::Link {
                for r in rects {
                    let mut o = Obj::new(kind, r);
                    o.url = if quote.starts_with("http") {
                        quote.trim().into()
                    } else {
                        String::new()
                    };
                    objs.push((page, o))
                }
            } else {
                objs.push((page, self.markup(kind, &rects)))
            }
        }
        self.sel = objs.iter().map(|o| o.1.id).collect();
        self.change(0, |s| {
            for (page, o) in objs {
                if let Some(p) = s.page_mut(page) {
                    p.objs.push(Arc::new(o))
                }
            }
        });
        self.text_sel = None;
        true
    }
    pub fn markup(&self, kind: Kind, rects: &[Rect]) -> Obj {
        let b = rects
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default();
        let mut o = Obj::new(kind, b);
        o.rects = rects.iter().map(|r| r.offset(-b.x, -b.y).into()).collect();
        o.color = if kind == Kind::Highlight {
            self.props.highlight
        } else {
            self.props.rule
        };
        o
    }
    pub fn turn_pages(&mut self, pages: &[usize], by: i32) {
        self.change(0, |s| {
            for i in pages {
                if let Some(p) = s.page_mut(*i) {
                    p.rot = (p.rot + by).rem_euclid(360)
                }
            }
        })
    }
    pub fn delete_pages(&mut self, pages: &[usize], cx: &mut Cx) {
        if pages.len() >= self.st.pages.len() {
            cx.toast(
                cx.tr(
                    "A document needs at least one page.",
                    "يجب أن يحتوي المستند على صفحة واحدة على الأقل.",
                )
                .to_owned(),
            );
            return;
        }
        self.change(0, |s| {
            let mut i = 0;
            Arc::make_mut(&mut s.pages).retain(|_| {
                i += 1;
                !pages.contains(&(i - 1))
            })
        });
        self.sel.clear();
        self.text_sel = None;
        let to = pages
            .iter()
            .min()
            .copied()
            .unwrap_or(0)
            .min(self.st.pages.len() - 1);
        self.side.pick(to);
        self.view.stay = Some((to, 0.));
        cx.toast(if pages.len() == 1 {
            cx.tr(
                "Page deleted. Undo brings it back.",
                "حُذفت الصفحة. التراجع يعيدها.",
            )
            .to_owned()
        } else {
            cx.tr(
                "Pages deleted. Undo brings them back.",
                "حُذفت الصفحات. التراجع يعيدها.",
            )
            .to_owned()
        })
    }
    pub fn insert_pages(&mut self, at: usize, pages: Vec<Arc<Page>>) {
        let at = at.min(self.st.pages.len());
        let n = pages.len();
        self.change(0, |s| {
            Arc::make_mut(&mut s.pages).splice(at..at, pages);
        });
        self.side.sel = (at..at + n).collect();
        self.side.anchor = at;
        self.goto(at)
    }
    pub fn duplicate_pages(&mut self, pages: &[usize]) {
        let Some(last) = pages.iter().max() else {
            return;
        };
        let copies = pages
            .iter()
            .filter_map(|i| self.st.pages.get(*i))
            .map(|p| {
                let mut p = (**p).clone();
                p.id = uid();
                for o in &mut p.objs {
                    Arc::make_mut(o).id = uid()
                }
                Arc::new(p)
            })
            .collect();
        self.insert_pages(last + 1, copies)
    }
    /// Moves pages in front of `to`, counted before the move.
    pub fn move_pages(&mut self, pages: &[usize], to: usize) {
        let mut v = self.st.pages.to_vec();
        let take: Vec<Arc<Page>> = pages.iter().filter_map(|i| v.get(*i).cloned()).collect();
        let at = to - pages.iter().filter(|p| **p < to).count();
        let mut i = 0;
        v.retain(|_| {
            i += 1;
            !pages.contains(&(i - 1))
        });
        let n = take.len();
        v.splice(at..at, take);
        let same = v
            .iter()
            .zip(self.st.pages.iter())
            .all(|(a, b)| a.id == b.id);
        self.side.sel = (at..at + n).collect();
        self.side.anchor = at;
        if !same {
            self.change(0, |s| s.pages = Arc::new(v))
        }
    }
    /// Pages a page command works on: the ones picked in the panel, or the one in view.
    pub fn target_pages(&self) -> Vec<usize> {
        if self.side.open && self.side.tab == 0 && self.side.sel.len() > 1 {
            self.side.sel.clone()
        } else {
            vec![self.view.page]
        }
    }
    fn select_all(&mut self) {
        if let Some(t) = &mut self.typing {
            t.edit.select_all();
            return;
        }
        let page = self.view.page;
        let objs: Vec<u64> = self.st.pages[page].objs.iter().map(|o| o.id).collect();
        // First the page's objects, then all the text of the document.
        if !objs.is_empty() && self.sel.len() < objs.len() && self.text_sel.is_none() {
            self.sel = objs;
            return;
        }
        self.sel.clear();
        let last = self.st.pages.len() - 1;
        let end = self.page_text(last).map_or(0, |t| t.text.len());
        self.text_sel = Some(((0, 0), (last, end)))
    }
    pub fn set_act(&mut self, a: Act) {
        self.act = a;
        if !matches!(a, Act::Select) {
            self.sel.clear()
        }
        self.at_field = None
    }
    fn style_now(&self) -> TextStyle {
        self.current()
            .filter(|o| o.kind.typed())
            .map_or_else(|| self.props.style.clone(), |o| o.style.clone())
    }
    /// The object whose settings the toolbar shows.
    pub fn current(&self) -> Option<Arc<Obj>> {
        if let Some(Typing {
            what: What::Obj(id),
            ..
        }) = &self.typing
        {
            return self.st.page_of(*id).map(|x| x.1.clone());
        }
        self.sel
            .first()
            .and_then(|id| self.st.page_of(*id).map(|x| x.1.clone()))
    }
    fn restyle(&mut self, key: u64, f: impl Fn(&mut TextStyle)) {
        if self.current().is_some() {
            self.edit_sel(key, |o| {
                if o.kind.typed() {
                    f(&mut o.style);
                    draw::fit(o)
                }
            })
        }
        // New text follows the last choice.
        f(&mut self.props.style)
    }
    fn wants_style(&self) -> bool {
        matches!(self.act, Act::Text | Act::Date) || self.current().is_some_and(|o| o.kind.typed())
    }
    fn recolor(&mut self, cmd: &str, c: Option<Color>) {
        match (cmd, c) {
            ("textcolor", Some(c)) => self.restyle(7, |s| s.color = c),
            ("fill", c) => {
                self.edit_sel(8, |o| {
                    if o.kind.shape() || o.kind == Kind::Whiteout {
                        o.fill = c
                    }
                });
                if self.sel.is_empty() {
                    self.props.fill = c
                }
            }
            ("stroke", Some(c)) => {
                self.edit_sel(9, |o| {
                    if o.kind != Kind::Text {
                        o.color = c
                    }
                });
                let k = self.current().map(|o| o.kind);
                match (k, self.act) {
                    (Some(Kind::Highlight), _) | (None, Act::Markup(Kind::Highlight)) => {
                        self.props.highlight = c
                    }
                    (Some(Kind::Underline | Kind::Strike), _) | (None, Act::Markup(_)) => {
                        self.props.rule = c
                    }
                    (Some(Kind::Ink), _) | (None, Act::Pen) => self.props.ink = c,
                    (Some(k), _) if k.mark() => self.props.mark = c,
                    (None, Act::Mark(_)) => self.props.mark = c,
                    (Some(k), _) if k.shape() || k.line() => self.props.stroke = c,
                    (None, _) => self.props.stroke = c,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn toolbar_items(&mut self, ar: bool, narrow: bool) -> Vec<ToolItem> {
        let tr = |en: &str, a: &str| if ar { a.to_owned() } else { en.to_owned() };
        if self.fonts.is_empty() {
            self.fonts = Rc::new(gfx().families())
        }
        let b = |cmd: &str, label: String, icon, key| {
            ToolItem::Button(item(cmd, label).icon(icon).key(key))
        };
        let act = self.act;
        let tool = |a: Act, cmd: &str, label: String, icon, key| {
            ToolItem::Button(item(cmd, label).icon(icon).key(key).check(act == a))
        };
        let mut v = vec![
            ToolItem::Button(
                item("sidebar", tr("Side panel", "اللوحة الجانبية"))
                    .icon("sidebar")
                    .check(self.side.open),
            ),
            ToolItem::Button(
                item("undo", tr("Undo", "تراجع"))
                    .icon("undo")
                    .key("Ctrl+Z")
                    .on(self.can_undo()),
            ),
            ToolItem::Button(
                item("redo", tr("Redo", "إعادة"))
                    .icon("redo")
                    .key("Ctrl+Y")
                    .on(self.can_redo()),
            ),
            ToolItem::Sep,
            tool(Act::Select, "select", tr("Select", "تحديد"), "select", "V"),
            tool(Act::Pan, "pan", tr("Move", "تحريك"), "hand", ""),
        ];
        let style = self.wants_style();
        let current = self.current();
        // On small windows the settings of what is selected come before the other tools.
        let props = self.prop_items(ar, style, current.as_deref());
        let tools = {
            let mut t = vec![
                tool(Act::Text, "text", tr("Text", "نص"), "textT", "T"),
                tool(Act::Pen, "pen", tr("Draw", "رسم"), "draw", "P"),
                tool(
                    Act::Eraser,
                    "eraser",
                    tr("Erase drawing", "محو الرسم"),
                    "eraser",
                    "E",
                ),
            ];
            let markup =
                |k, cmd: &str, l: String, i| item(cmd, l).icon(i).check(act == Act::Markup(k));
            let shape =
                |k, cmd: &str, l: String, i| item(cmd, l).icon(i).check(act == Act::Shape(k));
            let mark = |k, cmd: &str, l: String, i| item(cmd, l).icon(i).check(act == Act::Mark(k));
            let icon = match act {
                Act::Markup(Kind::Underline) => "underline",
                Act::Markup(Kind::Strike) => "strike",
                _ => "highlighter",
            };
            t.push(ToolItem::Menu(Item {
                checked: Some(matches!(act, Act::Markup(_))),
                sub: vec![
                    markup(
                        Kind::Highlight,
                        "highlight",
                        tr("Highlight", "تمييز"),
                        "highlighter",
                    )
                    .key("H"),
                    markup(
                        Kind::Underline,
                        "underline-text",
                        tr("Underline", "تسطير"),
                        "underline",
                    ),
                    markup(
                        Kind::Strike,
                        "strike-text",
                        tr("Strikethrough", "شطب"),
                        "strike",
                    ),
                ],
                ..item("", tr("Highlight", "تمييز")).icon(icon)
            }));
            t.push(ToolItem::Menu(Item {
                checked: Some(matches!(act, Act::Shape(_))),
                sub: vec![
                    shape(Kind::Rect, "rect", tr("Rectangle", "مستطيل"), "rect").key("R"),
                    shape(
                        Kind::Ellipse,
                        "ellipse",
                        tr("Ellipse", "شكل بيضاوي"),
                        "ellipse",
                    ),
                    shape(
                        Kind::Triangle,
                        "triangle",
                        tr("Triangle", "مثلث"),
                        "triangle",
                    ),
                    shape(Kind::Line, "line", tr("Line", "خط"), "line"),
                    shape(Kind::Arrow, "arrow", tr("Arrow", "سهم"), "arrow"),
                ],
                ..item("", tr("Shapes", "أشكال")).icon("shapes")
            }));
            t.push(ToolItem::Menu(Item {
                checked: Some(matches!(act, Act::Mark(_) | Act::Date)),
                sub: vec![
                    mark(Kind::Check, "check", tr("Check", "علامة الصواب"), "check"),
                    mark(Kind::Cross, "cross", tr("Cross", "علامة الخطأ"), "cross"),
                    mark(Kind::Dot, "dot", tr("Dot", "نقطة"), "dot"),
                    mark(Kind::Dash, "dash", tr("Dash", "شرطة"), "dash"),
                    separator(),
                    item("date", tr("Date…", "التاريخ…")).icon("calendar"),
                ],
                ..item("", tr("Symbols", "رموز")).icon("check")
            }));
            t.extend([
                b("image", tr("Image", "صورة"), "image", "I"),
                b("sign", tr("Sign", "توقيع"), "sign", "S"),
                tool(Act::Link, "link", tr("Link", "رابط"), "link", "L"),
                tool(Act::Note, "note", tr("Note", "ملاحظة"), "note2", "N"),
                tool(
                    Act::Whiteout,
                    "whiteout",
                    tr(
                        "Cover with white (what is under it stays in the file)",
                        "تغطية بالأبيض (يبقى ما تحتها في الملف)",
                    ),
                    "blank",
                    "",
                ),
                tool(
                    Act::Redact,
                    "redact",
                    tr(
                        "Redact (removes what is under it when you save)",
                        "حجب نهائي (يحذف ما تحته عند الحفظ)",
                    ),
                    "blackout",
                    "",
                ),
            ]);
            t
        };
        if narrow && !props.is_empty() {
            v.push(ToolItem::Sep);
            v.extend(props);
            v.push(ToolItem::Sep);
            v.extend(tools)
        } else {
            v.extend(tools);
            if !props.is_empty() {
                v.push(ToolItem::Sep);
                v.extend(props)
            }
        }
        v
    }
    fn prop_items(&self, ar: bool, style: bool, o: Option<&Obj>) -> Vec<ToolItem> {
        let tr = |en: &str, a: &str| if ar { a.to_owned() } else { en.to_owned() };
        let mut v = vec![];
        let kind = o.map(|o| o.kind).or(match self.act {
            Act::Pen => Some(Kind::Ink),
            Act::Markup(k) | Act::Shape(k) | Act::Mark(k) => Some(k),
            Act::Whiteout => Some(Kind::Whiteout),
            _ => None,
        });
        if style {
            let s = self.style_now();
            let toggle = |cmd: &str, l: String, i, key, on| {
                ToolItem::Button(item(cmd, l).icon(i).key(key).check(on))
            };
            v.extend([
                ToolItem::Combo {
                    cmd: "font".into(),
                    tip: tr("Font", "الخط"),
                    value: s.family.to_string(),
                    width: 128.,
                    options: self.fonts.clone(),
                    fonts: true,
                },
                ToolItem::Combo {
                    cmd: "size".into(),
                    tip: tr("Size", "الحجم"),
                    value: trim(s.size),
                    width: 56.,
                    options: self.sizes.clone(),
                    fonts: false,
                },
                toggle("bold", tr("Bold", "غامق"), "bold", "Ctrl+B", s.bold),
                toggle("italic", tr("Italic", "مائل"), "italic", "Ctrl+I", s.italic),
                toggle(
                    "underline",
                    tr("Underline", "تسطير"),
                    "underline",
                    "Ctrl+U",
                    s.underline,
                ),
                ToolItem::Color {
                    cmd: "textcolor".into(),
                    tip: tr("Text color", "لون النص"),
                    icon: "textColor",
                    value: Some(s.color),
                    clearable: false,
                },
            ]);
            let al = |a: Align, cmd: &str, l: String, i| {
                item("align", l).arg(cmd).icon(i).check(s.align == a)
            };
            let line = |v: f32| {
                item("spacing", digits(trim(v), ar))
                    .arg(trim(v))
                    .check((s.line - v).abs() < 0.01)
            };
            v.push(ToolItem::Menu(Item {
                sub: vec![
                    al(
                        Align::Left,
                        "left",
                        tr("Align left", "محاذاة لليسار"),
                        "alignLeft",
                    ),
                    al(
                        Align::Center,
                        "center",
                        tr("Align center", "توسيط"),
                        "alignCenter",
                    ),
                    al(
                        Align::Right,
                        "right",
                        tr("Align right", "محاذاة لليمين"),
                        "alignRight",
                    ),
                    separator(),
                    item("dir", tr("Automatic direction", "اتجاه تلقائي")).check(s.rtl.is_none()),
                    item("dir", tr("Left to right", "من اليسار إلى اليمين"))
                        .arg("ltr")
                        .icon("ltr")
                        .check(s.rtl == Some(false)),
                    item("dir", tr("Right to left", "من اليمين إلى اليسار"))
                        .arg("rtl")
                        .icon("rtl")
                        .check(s.rtl == Some(true)),
                    separator(),
                    submenu(
                        tr("Line spacing", "تباعد الأسطر"),
                        [1., 1.15, 1.25, 1.5, 1.75, 2.].map(line).to_vec(),
                    ),
                ],
                ..item("", tr("Paragraph", "الفقرة")).icon(match s.align {
                    Align::Center => "alignCenter",
                    Align::Right => "alignRight",
                    Align::Left => "alignLeft",
                    _ if ar => "alignRight",
                    _ => "alignLeft",
                })
            }));
        }
        let Some(kind) = kind else { return v };
        let color = |cmd: &str, tip, icon, value, clearable| ToolItem::Color {
            cmd: cmd.into(),
            tip,
            icon,
            value,
            clearable,
        };
        let has_color =
            kind.markup() || kind.stroked() || kind.mark() || matches!(kind, Kind::Note | Kind::Qr);
        if has_color {
            let c = o.map_or(
                match kind {
                    Kind::Highlight => self.props.highlight,
                    Kind::Underline | Kind::Strike => self.props.rule,
                    Kind::Ink => self.props.ink,
                    k if k.mark() => self.props.mark,
                    _ => self.props.stroke,
                },
                |o| o.color,
            );
            let tip = if kind.shape() {
                tr("Line color", "لون الإطار")
            } else {
                tr("Color", "اللون")
            };
            v.push(color("stroke", tip, "pen", Some(c), false))
        }
        if kind.shape() || kind == Kind::Whiteout {
            let c = o.map_or(
                if kind == Kind::Whiteout {
                    Some(Color::WHITE)
                } else {
                    self.props.fill
                },
                |o| o.fill,
            );
            v.push(color(
                "fill",
                tr("Fill", "التعبئة"),
                "fill",
                c,
                kind != Kind::Whiteout,
            ))
        }
        if kind.stroked() {
            let w = o.map_or(
                if kind == Kind::Ink {
                    self.props.ink_width
                } else {
                    self.props.stroke_width
                },
                |o| o.width,
            );
            v.push(ToolItem::Combo {
                cmd: "width".into(),
                tip: tr("Width", "السماكة"),
                value: trim(w),
                width: 56.,
                options: self.widths.clone(),
                fonts: false,
            })
        }
        if let Some(o) = o {
            if !matches!(kind, Kind::Link | Kind::Redact | Kind::Whiteout) {
                let one = |p: i32| {
                    item("opacity", digits(format!("{p}%"), ar))
                        .arg(p.to_string())
                        .check((o.opacity * 100. - p as f32).abs() < 1.)
                };
                v.push(ToolItem::Menu(Item {
                    sub: [100, 90, 75, 50, 35, 20, 10].map(one).to_vec(),
                    ..item("", tr("Opacity", "الشفافية")).icon("opacity")
                }))
            }
            if kind == Kind::Image {
                v.push(ToolItem::Button(
                    item("cutout", tr("Remove background", "إزالة الخلفية")).icon("scan"),
                ))
            }
            if kind == Kind::Link {
                v.push(ToolItem::Button(
                    item("editlink", tr("Web address", "عنوان الموقع")).icon("pen"),
                ));
                v.push(ToolItem::Button(
                    item("openlink", tr("Open link", "فتح الرابط"))
                        .icon("open")
                        .on(!o.url.is_empty()),
                ))
            }
            v.push(ToolItem::Button(
                item("delete", tr("Delete", "حذف")).icon("trash").key("Del"),
            ))
        }
        v
    }
    fn can_undo(&self) -> bool {
        self.typing.is_some() || self.hist.can_undo()
    }
    fn can_redo(&self) -> bool {
        self.typing.is_some() || self.hist.can_redo()
    }
    fn hint(&self, ar: bool) -> &'static str {
        let t = |en, a| if ar { a } else { en };
        if self.typing.is_some() {
            return t(
                "Typing. Press Esc or click outside to finish.",
                "جارٍ الكتابة. اضغط Esc أو انقر خارج النص للإنهاء.",
            );
        }
        match self.act {
            Act::Select if self.sel.len() == 1 => match self.current().map(|o| o.kind) {
                Some(k) if k.shape() => t(
                    "Double-click the shape to type inside it.",
                    "انقر على الشكل مرتين للكتابة داخله.",
                ),
                _ => t(
                    "Arrow keys move it, Delete removes it.",
                    "مفاتيح الأسهم تحركه، وDelete تحذفه.",
                ),
            },
            Act::Select => t(
                "Double-click text to edit. Hold Space and drag to pan.",
                "انقر مرتين لتحرير النص. اضغط مفتاح المسافة واسحب للتنقل.",
            ),
            Act::Pan => t("Drag to move around the page.", "اسحب للتنقل في الصفحة."),
            Act::Text => t(
                "Click existing text to edit it, or click empty space to add new text.",
                "انقر على نص موجود لتعديله، أو انقر على مساحة فارغة لإضافة نص جديد.",
            ),
            Act::Pen => t("Press and drag to draw.", "اضغط واسحب للرسم."),
            Act::Eraser => t(
                "Drag over a drawing to erase its strokes.",
                "اسحب فوق الرسم لمحو خطوطه.",
            ),
            Act::Markup(_) => t("Drag across text to mark it.", "اسحب فوق النص لتمييزه."),
            Act::Shape(_) => t("Drag to draw a shape.", "اسحب لرسم شكل."),
            Act::Mark(_) | Act::Date => t("Click the page to place it.", "انقر على الصفحة لوضعها."),
            Act::Link => t(
                "Drag over the area that should open the link.",
                "اسحب فوق المنطقة التي ستفتح الرابط.",
            ),
            Act::Note => t(
                "Click the page to add a note.",
                "انقر على الصفحة لإضافة ملاحظة.",
            ),
            Act::Whiteout => t(
                "Covers an area. What is under it stays in the file.",
                "تغطية فقط. يبقى ما تحتها موجودًا في الملف.",
            ),
            Act::Redact => t(
                "Draw over what must go. Saving removes it from the file for good.",
                "ارسم فوق ما تريد حذفه. الحفظ يحذفه من الملف نهائيًا.",
            ),
        }
    }
    fn status(&mut self, ui: &mut Ui, r: Rect) {
        ui.p.fill(r, ui.t.paper);
        ui.p.fill(rect(r.x, r.y, r.w, 1.), ui.t.line);
        let ar = ui.ar;
        let (z, mut r) = r.inset(8., 0.).end(212f32.min(r.w * 0.5), ar);
        let mut zoom = self.view.zoom;
        if ui.zoom_control(z, &mut zoom, (0.1, 16.)) {
            self.view.fit = Fit::Free;
            self.zoom_to(zoom, None)
        }
        for (cmd, icon, en, a, on) in [
            (
                "two",
                "splitCols",
                "Two pages side by side",
                "صفحتان متجاورتان",
                self.view.two,
            ),
            (
                "fitpage",
                "fitH",
                "Fit page",
                "ملاءمة الصفحة",
                self.view.fit == Fit::Page,
            ),
            (
                "fitwidth",
                "fitWidth",
                "Fit width",
                "ملاءمة العرض",
                self.view.fit == Fit::Width,
            ),
        ] {
            let (b, rest) = r.end(30., ar);
            r = rest;
            let tip = ui.tr(en, a).to_owned();
            if ui
                .icon_button(
                    cmd,
                    rect(b.x + 1., b.center().y - 14., 28., 28.),
                    icon,
                    &tip,
                    on,
                    true,
                )
                .clicked
            {
                self.view_command(cmd);
                ui.again()
            }
        }
        let n = self.st.pages.len();
        let at = self.view.page;
        let (b, rest) = r.start(28., ar);
        let small = |b: Rect| rect(b.x, b.center().y - 13., 26., 26.);
        let tip = ui.tr("Previous page", "الصفحة السابقة").to_owned();
        if ui
            .icon_button("pgup", small(b), "chevU", &tip, false, at > 0)
            .clicked
        {
            self.goto(at - 1);
            ui.again()
        }
        let (b, rest) = rest.start(28., ar);
        let tip = ui.tr("Next page", "الصفحة التالية").to_owned();
        if ui
            .icon_button("pgdn", small(b), "chevD", &tip, false, at + 1 < n)
            .clicked
        {
            self.goto(at + 1);
            ui.again()
        }
        let s = if ar {
            digits(format!("صفحة {} من {n}", at + 1), true)
        } else {
            format!("Page {} of {n}", at + 1)
        };
        let w = ui.measure(&s, 12.5, 500) + 20.;
        let (b, rest) = rest.start(w, ar);
        let id = ui.id("page-box");
        let tip = ui.tr("Go to page", "الانتقال إلى صفحة").to_owned();
        let q = rect(b.x, b.y + 3., b.w, b.h - 6.);
        let resp = ui.interact(id, q, Role::Button, &tip, true);
        if resp.hovered {
            ui.p.round(q, 5., ui.t.paper3)
        }
        ui.tooltip(&resp, q, &tip);
        ui.label(b, &s, 12.5, 500, ui.t.ink2, Align::Center);
        if resp.clicked {
            self.view.goto = TextEdit::all((at + 1).to_string());
            ui.open_popup(id, q);
            ui.focus(ui.id("goto"))
        }
        let label = ui.tr("Page", "صفحة").to_owned();
        if ui.popup_open(id) {
            let enter = ui.pressed(key::ENTER, Mods::default());
            let e = &mut self.view.goto;
            ui.popup(id, 120., 46., |ui, r| {
                ui.text_box("goto", r.inset(6., 6.), &label, "", e);
            });
            if enter {
                let t: String = crate::textmap::fold(&self.view.goto.text).0;
                if let Ok(p) = t.trim().parse::<usize>() {
                    self.goto(p.clamp(1, n) - 1)
                }
                ui.close_popup(id);
                ui.again()
            }
        }
        if rest.w > 160. {
            let h = self.hint(ar);
            // A cut-off hint helps nobody.
            if ui.measure(h, 12., 400) > rest.w - 20. {
                return;
            }
            ui.label(rest.inset(10., 0.), h, 12., 400, ui.t.ink3, Align::Start)
        }
    }
    pub fn view_command(&mut self, cmd: &str) {
        match cmd {
            "two" => {
                self.view.stay = Some((self.view.page, 0.));
                self.view.two = !self.view.two
            }
            "fitpage" => {
                self.view.stay = Some((self.view.page, 0.));
                self.view.fit = Fit::Page
            }
            _ => self.view.fit = Fit::Width,
        }
    }
    pub fn work<T: Any + Send>(
        cx: &mut Cx,
        tag: &'static str,
        f: impl FnOnce() -> T + Send + 'static,
    ) {
        cx.requests.push(Request::Work {
            tag,
            job: Box::new(move || Box::new(f())),
        })
    }
    /// Everything that is not saved in place exactly as shown.
    fn notes(&self, ar: bool) -> Vec<String> {
        let tr = |en: &str, a: &str| if ar { a.to_owned() } else { en.to_owned() };
        let mut v = vec![];
        if let Some(m) = &self.main {
            if m.signed {
                v.push(tr(
                    "The digital signature in this file will no longer be valid.",
                    "التوقيع الرقمي في هذا الملف لن يبقى صالحًا.",
                ))
            }
            if m.decrypted {
                v.push(tr(
                    "The saved file will open without a password.",
                    "الملف المحفوظ سيُفتح بلا كلمة مرور.",
                ))
            }
        }
        if self
            .st
            .pages
            .iter()
            .any(|p| p.objs.iter().any(|o| o.kind == Kind::Redact))
        {
            v.push(tr(
                "Everything under the black boxes will be removed for good.",
                "سيُحذف كل ما تحت المربعات السوداء نهائيًا.",
            ));
            let n = write::picture_pages(&self.st);
            if n > 0 {
                v.push(digits(
                    if ar {
                        format!("صفحات ستتحول إلى صور لأن الحجب يغطي صورة أو رسمًا فيها: {n}. لن يمكن تحديد نصها.")
                    } else {
                        format!("Pages that become pictures because redaction covers an image or drawing: {n}. Their text can no longer be selected.")
                    },
                    ar,
                ))
            }
        }
        if self.st.pages.iter().any(|p| {
            p.objs
                .iter()
                .any(|o| o.replaces.as_ref().is_some_and(|r| r.covered))
        }) {
            v.push(tr(
                "Some replaced text could not be removed. It is covered, but stays in the file.",
                "تعذّرت إزالة بعض النص المستبدل. غُطِّي لكنه يبقى في الملف.",
            ))
        }
        v
    }
}
pub fn trim(v: f32) -> String {
    crate::font::num((v * 100.).round() / 100.)
}
impl Editor for Qalam {
    fn tool(&self) -> Tool {
        Tool::Qalam
    }
    fn ui(&mut self, ui: &mut Ui, area: Rect, cx: &mut Cx) {
        if !std::mem::replace(&mut self.ready_for_keys, true) {
            let first = if self.locked.is_some() {
                "password"
            } else {
                "pages"
            };
            ui.focus(ui.id(first))
        }
        if self.locked.is_some() {
            self.password_ui(ui, area, cx);
            return;
        }
        if !std::mem::replace(&mut self.greeted, true) && ui.ar {
            // Files are parsed without knowing the interface language.
            self.props.style.family = "Noto Naskh Arabic".into();
            self.stamp = Stamp::new(true)
        }
        let (bar, rest) = area.top(40.);
        let (foot, body) = rest.bottom_strip(30.);
        ui.p.fill(bar, ui.t.paper);
        ui.p.fill(rect(bar.x, bar.bottom() - 1., bar.w, 1.), ui.t.line);
        let items = self.toolbar_items(ui.ar, area.w < 900.);
        if let Some((cmd, arg)) = ui.toolbar("qalam-tools", bar.inset(8., 0.), &items) {
            self.command(&cmd, &arg, cx);
            // Shortcuts work right after choosing a tool.
            if self.dialog.is_none() && !self.find.focus {
                ui.focus(ui.id("pages"))
            }
            ui.again()
        }
        self.raster.begin();
        let canvas = self.side_panel(ui, body, cx);
        self.canvas(ui, canvas, cx);
        self.status(ui, foot);
        self.search_step(ui);
        self.dialogs(ui, cx);
        if self.raster.end() {
            ui.wake(16)
        }
    }
    fn menus(&self, ar: bool) -> Vec<(String, Vec<Item>)> {
        let t = |en: &str, a: &str| if ar { a.to_owned() } else { en.to_owned() };
        if self.locked.is_some() {
            return vec![];
        }
        let any = !self.sel.is_empty();
        let edit = vec![
            item("undo", t("Undo", "تراجع"))
                .icon("undo")
                .key("Ctrl+Z")
                .on(self.can_undo()),
            item("redo", t("Redo", "إعادة"))
                .icon("redo")
                .key("Ctrl+Y")
                .on(self.can_redo()),
            separator(),
            item("cut", t("Cut", "قص")).icon("cut").key("Ctrl+X"),
            item("copy", t("Copy", "نسخ")).icon("copy").key("Ctrl+C"),
            item("paste", t("Paste", "لصق")).icon("paste").key("Ctrl+V"),
            item("duplicate", t("Duplicate", "تكرار"))
                .icon("dup")
                .key("Ctrl+D")
                .on(any),
            item("delete", t("Delete", "حذف")).icon("trash").on(any),
            separator(),
            item("selectall", t("Select all", "تحديد الكل")).key("Ctrl+A"),
            item("find", t("Find", "بحث")).icon("search").key("Ctrl+F"),
            item("replace", t("Replace", "استبدال"))
                .icon("replace")
                .key("Ctrl+H"),
            separator(),
            item("front", t("Bring to front", "إحضار إلى الأمام"))
                .icon("front")
                .key("Ctrl+]")
                .on(any),
            item("back", t("Send to back", "إرسال إلى الخلف"))
                .icon("back")
                .key("Ctrl+[")
                .on(any),
            item("turn", t("Rotate 90 degrees", "تدوير 90 درجة"))
                .icon("rotate")
                .on(any),
        ];
        let v = &self.view;
        let view = vec![
            item("sidebar", t("Side panel", "اللوحة الجانبية"))
                .icon("sidebar")
                .check(self.side.open),
            separator(),
            item("zoomin", t("Zoom in", "تكبير"))
                .icon("zoomIn")
                .key("Ctrl+="),
            item("zoomout", t("Zoom out", "تصغير"))
                .icon("zoomOut")
                .key("Ctrl+-"),
            item("zoomreset", t("Actual size", "الحجم الفعلي")).key("Ctrl+0"),
            item("fitwidth", t("Fit width", "ملاءمة العرض"))
                .icon("fitWidth")
                .check(v.fit == Fit::Width),
            item("fitpage", t("Fit page", "ملاءمة الصفحة"))
                .icon("fitH")
                .check(v.fit == Fit::Page),
            item("two", t("Two pages side by side", "صفحتان متجاورتان"))
                .icon("splitCols")
                .check(v.two),
        ];
        let insert = vec![
            item("text", t("Text", "نص")).icon("textT"),
            item("image", t("Image", "صورة")).icon("image"),
            item("sign", t("Signature", "توقيع")).icon("sign"),
            item("date", t("Date…", "التاريخ…")).icon("calendar"),
            item("note", t("Note", "ملاحظة")).icon("note2"),
            item("link", t("Link", "رابط")).icon("link"),
            item("qr", t("QR code…", "رمز QR…")).icon("qr"),
            separator(),
            item("numbers", t("Page numbers…", "ترقيم الصفحات…")).icon("pageNum"),
        ];
        let cropped = self.st.pages.get(v.page).is_some_and(|p| p.crop.is_some());
        let page = vec![
            item(
                "addblank",
                t("Insert a blank page after", "إدراج صفحة فارغة بعدها"),
            )
            .icon("blank"),
            item("addpdf", t("Pages from PDF…", "صفحات من PDF…")).icon("merge"),
            item("pagedup", t("Duplicate page", "تكرار الصفحة")).icon("dup"),
            item("pagedel", t("Delete page", "حذف الصفحة"))
                .icon("trash")
                .on(self.st.pages.len() > 1),
            separator(),
            item("pageright", t("Rotate page right", "تدوير الصفحة لليمين")).icon("rotateR"),
            item("pageleft", t("Rotate page left", "تدوير الصفحة لليسار")).icon("rotateLeft"),
            item("crop", t("Crop page…", "قص الصفحة…")).icon("crop"),
            item("uncrop", t("Remove crop", "إزالة القص")).on(cropped),
            separator(),
            item("pageup", t("Move page up", "نقل الصفحة للأعلى")).on(v.page > 0),
            item("pagedown", t("Move page down", "نقل الصفحة للأسفل"))
                .on(v.page + 1 < self.st.pages.len()),
            separator(),
            item(
                "extract",
                t(
                    "Extract pages as a new document",
                    "استخراج الصفحات في مستند جديد",
                ),
            )
            .icon("split"),
            item("export", t("Export and compress…", "تصدير وضغط…")).icon("compress"),
        ];
        vec![
            (t("Edit", "تحرير"), edit),
            (t("View", "عرض"), view),
            (t("Insert", "إدراج"), insert),
            (t("Page", "الصفحة"), page),
        ]
    }
    fn command(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool {
        if self.locked.is_some() {
            return false;
        }
        let number = |max: f32| {
            crate::textmap::fold(arg)
                .0
                .trim()
                .trim_end_matches('%')
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
                .map(|v| v.min(max))
        };
        // Everything but editing keys and styling ends typing first.
        let keeps = matches!(
            cmd,
            "undo"
                | "redo"
                | "cut"
                | "copy"
                | "paste"
                | "selectall"
                | "font"
                | "size"
                | "bold"
                | "italic"
                | "underline"
                | "textcolor"
                | "align"
                | "dir"
                | "spacing"
                | "stroke"
                | "fill"
                | "width"
                | "opacity"
                | "zoomin"
                | "zoomout"
                | "zoomreset"
                | "fitwidth"
                | "fitpage"
        );
        if !keeps {
            self.finish_typing(cx)
        }
        match cmd {
            "undo" | "redo" => {
                if let Some(t) = &mut self.typing {
                    if if cmd == "undo" {
                        t.edit.undo()
                    } else {
                        t.edit.redo()
                    } {
                        self.typed()
                    } else if cmd == "undo" {
                        self.finish_typing(cx)
                    }
                    return true;
                }
                if self.gesture.is_some() {
                    return true;
                }
                let now = self.st.clone();
                let r = if cmd == "undo" {
                    self.hist.undo(now)
                } else {
                    self.hist.redo(now)
                };
                if let Ok(s) = r {
                    self.restore(s)
                }
            }
            "copy" => {
                self.copy();
            }
            "cut" => {
                self.copy();
                if let Some(t) = &mut self.typing {
                    let r = t.edit.selection();
                    if !r.is_empty() {
                        t.edit.delete(r);
                        self.typed()
                    }
                } else {
                    self.delete_sel()
                }
            }
            "paste" => self.paste(cx),
            "delete" => self.delete_sel(),
            "duplicate" => self.duplicate(),
            "selectall" => self.select_all(),
            "front" => self.restack(true),
            "back" => self.restack(false),
            "turn" => self.edit_sel(0, |o| {
                if o.kind.rotates() {
                    o.rot = (o.rot + 90.).rem_euclid(360.)
                }
            }),
            "find" | "replace" => self.open_find(cmd == "replace"),
            "zoomin" => {
                self.view.fit = Fit::Free;
                self.zoom_to((self.view.zoom * 10. + 1.01).floor() / 10., None)
            }
            "zoomout" => {
                self.view.fit = Fit::Free;
                self.zoom_to((self.view.zoom * 10. - 0.99).floor() / 10., None)
            }
            "zoomreset" => {
                self.view.fit = Fit::Free;
                self.zoom_to(1., None)
            }
            "fitwidth" | "fitpage" | "two" => self.view_command(cmd),
            "sidebar" => self.side.open = !self.side.open,
            "select" => self.set_act(Act::Select),
            "pan" => self.set_act(Act::Pan),
            "text" => self.set_act(Act::Text),
            "pen" => self.set_act(Act::Pen),
            "eraser" => self.set_act(Act::Eraser),
            "highlight" | "underline-text" | "strike-text" => {
                let k = match cmd {
                    "highlight" => Kind::Highlight,
                    "strike-text" => Kind::Strike,
                    _ => Kind::Underline,
                };
                if !self.mark_text(k) {
                    self.set_act(Act::Markup(k))
                }
            }
            "rect" => self.set_act(Act::Shape(Kind::Rect)),
            "ellipse" => self.set_act(Act::Shape(Kind::Ellipse)),
            "triangle" => self.set_act(Act::Shape(Kind::Triangle)),
            "line" => self.set_act(Act::Shape(Kind::Line)),
            "arrow" => self.set_act(Act::Shape(Kind::Arrow)),
            "check" => self.set_act(Act::Mark(Kind::Check)),
            "cross" => self.set_act(Act::Mark(Kind::Cross)),
            "dot" => self.set_act(Act::Mark(Kind::Dot)),
            "dash" => self.set_act(Act::Mark(Kind::Dash)),
            "date" => {
                self.stamp.day = crate::date::today();
                self.dialog = Some(Dialog::Date)
            }
            "note" => self.set_act(Act::Note),
            "whiteout" => self.set_act(Act::Whiteout),
            "redact" => {
                if !self.mark_text(Kind::Redact) {
                    self.set_act(Act::Redact)
                }
            }
            "link" => {
                if self.mark_text(Kind::Link) {
                    self.link_dialog(false)
                } else {
                    self.set_act(Act::Link)
                }
            }
            "editlink" => self.link_dialog(false),
            "openlink" => {
                if let Some(u) = self
                    .current()
                    .map(|o| o.url.clone())
                    .filter(|u| !u.is_empty())
                {
                    cx.requests.push(Request::Link(u))
                }
            }
            "qr" => {
                self.sel.clear();
                self.link_dialog(true)
            }
            "image" | "addimage" => cx.requests.push(Request::PickFile {
                tag: "image",
                title: cx.tr("Choose an image", "اختر صورة").to_owned(),
                exts: IMAGES.to_vec(),
            }),
            "cutout" => self.cutout_dialog(cx),
            "sign" => self.sign_dialog(),
            "numbers" => self.numbers_dialog(cx.ar),
            "crop" => self.crop_dialog(),
            "uncrop" => {
                let v = self.target_pages();
                self.change(0, |s| {
                    for i in v {
                        if let Some(p) = s.page_mut(i) {
                            p.crop = None
                        }
                    }
                });
                cx.toast(cx.tr("Crop removed.", "أُزيل القص.").to_owned())
            }
            "export" => self.export_dialog(),
            "addblank" => {
                let v = self.target_pages();
                let at = v.iter().max().copied().unwrap_or(0);
                let (w, h) = self.st.pages[at].size();
                self.insert_pages(at + 1, vec![Arc::new(Page::blank(w, h))])
            }
            "addpdf" => {
                self.insert_at = self.target_pages().iter().max().map_or(0, |i| i + 1);
                cx.requests.push(Request::PickFile {
                    tag: "merge",
                    title: cx.tr("Pages from PDF", "صفحات من PDF").to_owned(),
                    exts: vec!["pdf"],
                })
            }
            "pagedup" => {
                let v = self.target_pages();
                self.duplicate_pages(&v)
            }
            "pagedel" => {
                let v = self.target_pages();
                self.delete_pages(&v, cx)
            }
            "pageright" | "pageleft" => {
                let v = self.target_pages();
                self.turn_pages(&v, if cmd == "pageright" { 90 } else { 270 })
            }
            "pageup" | "pagedown" => {
                let v = self.target_pages();
                let (a, b) = (v[0], v[v.len() - 1]);
                if cmd == "pageup" && a > 0 {
                    self.move_pages(&v, a - 1);
                    self.goto(a - 1)
                } else if cmd == "pagedown" && b + 1 < self.st.pages.len() {
                    self.move_pages(&v, b + 2);
                    self.goto(a + 1)
                }
            }
            "extract" => {
                let v = self.target_pages();
                let (st, main) = (self.st.clone(), self.main.clone());
                Self::work(cx, "extract", move || {
                    let o = write::Options {
                        pages: Some(v),
                        ..Default::default()
                    };
                    write::save(&st, main.as_ref(), &o)
                        .and_then(|x| Source::open(x.0, None).map_err(|_| "open".into()))
                })
            }
            "font" if self.wants_style() => {
                let known = self
                    .fonts
                    .iter()
                    .find(|f| f.eq_ignore_ascii_case(arg.trim()));
                if let Some(f) = known.cloned() {
                    self.restyle(0, |s| s.family = (*f).into())
                }
            }
            "size" => {
                if let Some(v) = number(500.) {
                    self.restyle(0, |s| s.size = v.max(1.))
                }
            }
            "bold" | "italic" | "underline" if self.wants_style() => {
                let now = self.style_now();
                match cmd {
                    "bold" => self.restyle(0, |s| s.bold = !now.bold),
                    "italic" => self.restyle(0, |s| s.italic = !now.italic),
                    _ => self.restyle(0, |s| s.underline = !now.underline),
                }
            }
            "align" => {
                let a = match arg {
                    "left" => Align::Left,
                    "center" => Align::Center,
                    _ => Align::Right,
                };
                self.restyle(0, |s| s.align = a)
            }
            "dir" => {
                let d = match arg {
                    "rtl" => Some(true),
                    "ltr" => Some(false),
                    _ => None,
                };
                self.restyle(0, |s| s.rtl = d)
            }
            "spacing" => {
                if let Some(v) = number(5.) {
                    self.restyle(0, |s| s.line = v.max(0.6))
                }
            }
            "textcolor" | "stroke" | "fill" => self.recolor(cmd, Color::parse(arg)),
            "width" => {
                if let Some(v) = number(100.) {
                    if self.sel.is_empty() && self.act == Act::Pen {
                        self.props.ink_width = v
                    } else if self.sel.is_empty() {
                        self.props.stroke_width = v
                    }
                    self.edit_sel(0, |o| {
                        if o.kind.stroked() {
                            o.width = v
                        }
                    })
                }
            }
            "opacity" => {
                if let Some(v) = number(100.) {
                    self.edit_sel(0, |o| o.opacity = v / 100.)
                }
            }
            "selecttag" => {
                if let Some(t) = self
                    .current()
                    .map(|o| o.tag.clone())
                    .filter(|t| !t.is_empty())
                {
                    self.sel = self
                        .st
                        .pages
                        .iter()
                        .flat_map(|p| &p.objs)
                        .filter(|o| o.tag == t)
                        .map(|o| o.id)
                        .collect()
                }
            }
            "edittext" => {
                if let Some((page, at)) = self.menu_at {
                    self.edit_page_text(page, at, cx);
                }
            }
            "typein" => {
                if let Some(id) = self.sel.first().copied() {
                    self.type_in(id, None)
                }
            }
            "texthere" => {
                if let Some((page, at)) = self.menu_at {
                    self.new_text(page, at, None)
                }
            }
            _ => return false,
        }
        true
    }
    fn revision(&self) -> u64 {
        self.st.rev
    }
    fn formats(&self) -> Vec<Format> {
        vec![
            Format {
                ext: "pdf",
                label: "PDF".into(),
                full: true,
            },
            Format {
                ext: "txt",
                label: "Text".into(),
                full: false,
            },
        ]
    }
    fn save(&mut self, ext: &str) -> Result<SaveJob, String> {
        if let Some(l) = &self.locked {
            // Recovery and "save as" of a file nobody unlocked keep it as it came.
            let b = l.bytes.clone();
            return Ok(Box::new(move || Ok(b.to_vec())));
        }
        self.finish_typing(&mut Cx::default());
        if ext == "txt" {
            let t = self.plain_text();
            return Ok(Box::new(move || Ok(t.replace('\n', "\r\n").into_bytes())));
        }
        if ext != "pdf" {
            return Err(ext.into());
        }
        let (st, main) = (self.st.clone(), self.main.clone());
        Ok(Box::new(move || {
            write::save(&st, main.as_ref(), &write::Options::default()).map(|r| r.0)
        }))
    }
    fn losses(&self, ar: bool) -> Vec<String> {
        self.notes(ar)
    }
    fn pages(&self) -> Option<Box<dyn Pages>> {
        if self.locked.is_some() {
            return None;
        }
        Some(Box::new(output::Printed::new(
            self.st.clone(),
            self.main.clone(),
        )))
    }
    fn picked(&mut self, tag: &str, path: PathBuf, bytes: Vec<u8>, cx: &mut Cx) {
        match tag {
            "image" => {
                self.place_image(&bytes, cx);
            }
            "signature" => self.sign_picked(&bytes, cx),
            "merge" => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Self::work(cx, "merge", move || (name, Source::open(bytes, None)))
            }
            _ => {}
        }
    }
    fn dropped(&mut self, ext: &str, bytes: &[u8], cx: &mut Cx) -> bool {
        self.locked.is_none() && IMAGES.contains(&ext) && {
            self.finish_typing(cx);
            self.place_image(bytes, cx)
        }
    }
    fn finished(&mut self, tag: &str, result: Box<dyn Any + Send>, cx: &mut Cx) {
        match tag {
            "unlock" => {
                let Ok(r) = result.downcast::<Result<Source, OpenError>>() else {
                    return;
                };
                match *r {
                    Ok(s) => {
                        let fresh = Qalam::from_source(s, cx.ar);
                        *self = fresh
                    }
                    Err(_) => {
                        if let Some(l) = &mut self.locked {
                            (l.busy, l.wrong) = (false, true);
                            l.password.select_all()
                        }
                    }
                }
            }
            "merge" => {
                let Ok(r) = result.downcast::<(String, Result<Source, OpenError>)>() else {
                    return;
                };
                let (name, r) = *r;
                match r {
                    Ok(s) => {
                        let pages = Arc::new(s).state();
                        let n = pages.len();
                        self.insert_pages(self.insert_at, pages);
                        cx.toast(if cx.ar {
                            digits(format!("أُضيفت صفحات من \u{2068}{name}\u{2069}: {n}."), true)
                        } else {
                            format!("{n} pages added from {name}")
                        })
                    }
                    Err(OpenError::Password) => cx.error(
                        cx.tr(
                            "This PDF needs a password. Open it on its own first, save a copy without the password, then add that copy.",
                            "ملف PDF هذا محمي بكلمة مرور. افتحه وحده أولًا واحفظ نسخة بلا كلمة مرور، ثم أضف تلك النسخة.",
                        )
                        .to_owned(),
                    ),
                    Err(_) => cx.error(
                        cx.tr(
                            "The file may be damaged or is not a valid PDF.",
                            "قد يكون الملف تالفًا أو ليس ملف PDF صالحًا.",
                        )
                        .to_owned(),
                    ),
                }
            }
            "extract" => {
                let Ok(r) = result.downcast::<Result<Source, String>>() else {
                    return;
                };
                match *r {
                    Ok(s) => cx.requests.push(Request::Open {
                        name: cx.tr("Extracted pages", "صفحات مستخرجة").to_owned(),
                        editor: Box::new(Qalam::from_source(s, cx.ar)),
                    }),
                    Err(_) => cx.error(
                        cx.tr("Could not build the PDF", "تعذّر إنشاء ملف PDF")
                            .to_owned(),
                    ),
                }
            }
            "cutout" => self.cutout_done(result, cx),
            _ => {}
        }
    }
    fn suspend(&mut self) {
        self.raster.clear();
        self.ready.clear();
        self.images.clear()
    }
    fn view_state(&self) -> String {
        let v = &self.view;
        format!(
            "{};{:.4};{};{};{}",
            v.page, v.zoom, v.fit as u8, v.two as u8, self.side.open as u8
        )
    }
    fn restore_view(&mut self, s: &str) {
        let v: Vec<f32> = s.split(';').filter_map(|p| p.parse().ok()).collect();
        let [page, zoom, fit, two, side] = v[..] else {
            return;
        };
        self.view.zoom = zoom.clamp(0.1, 16.);
        self.view.fit = match fit as u8 {
            0 => Fit::Free,
            2 => Fit::Page,
            _ => Fit::Width,
        };
        self.view.two = two > 0.;
        self.side.open = side > 0.;
        self.goto((page.max(0.) as usize).min(self.st.pages.len() - 1))
    }
    fn plain_text(&self) -> String {
        let mut out = String::new();
        for (i, p) in self.st.pages.iter().enumerate() {
            if let Some(t) = self.page_text(i) {
                for l in &t.lines {
                    if !self.gone(p, l.rect.center()) {
                        out.push_str(t.slice(l.bytes.clone()));
                        out.push('\n')
                    }
                }
            }
            for o in p.objs.iter().filter(|o| !o.text.is_empty()) {
                out.push_str(&o.text);
                out.push('\n')
            }
        }
        out
    }
}
