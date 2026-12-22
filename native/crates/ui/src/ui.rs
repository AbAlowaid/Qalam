//! Immediate-mode widgets. One call to the interface function handles one input event and paints.
use crate::{edit::TextEdit, gfx::*, text::*, theme::*};
pub use accesskit::Role;
use std::{
    any::Any,
    collections::HashMap,
    hash::{Hash, Hasher},
    time::Instant,
};
use windows::Win32::Graphics::Direct2D::ID2D1CommandList;

pub type Id = u64;
pub mod key {
    pub const BACK: u16 = 8;
    pub const TAB: u16 = 9;
    pub const ENTER: u16 = 13;
    pub const ESC: u16 = 27;
    pub const SPACE: u16 = 32;
    pub const PGUP: u16 = 33;
    pub const PGDN: u16 = 34;
    pub const END: u16 = 35;
    pub const HOME: u16 = 36;
    pub const LEFT: u16 = 37;
    pub const UP: u16 = 38;
    pub const RIGHT: u16 = 39;
    pub const DOWN: u16 = 40;
    pub const INSERT: u16 = 45;
    pub const DELETE: u16 = 46;
    pub const F1: u16 = 112;
    pub const F2: u16 = 113;
    pub const F4: u16 = 115;
    pub const F5: u16 = 116;
    pub const F10: u16 = 121;
    pub const F11: u16 = 122;
    pub const APPS: u16 = 93;
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    None,
    /// `clicks` counts 1, 2, 3 for repeated presses.
    Down {
        button: Button,
        clicks: u8,
        touch: bool,
    },
    Move,
    Up {
        button: Button,
    },
    /// Capture was lost or the gesture was canceled. Restore the state before the press.
    Cancel,
    /// DIPs of scrolling; positive moves content down/right (towards the start).
    Wheel {
        dx: f32,
        dy: f32,
    },
    /// Ctrl+wheel or pinch about the pointer position.
    Zoom(f32),
    /// Virtual key code. See [`key`]; letters use their uppercase ASCII code on every layout.
    Key(u16),
    Text(String),
    Compose(String),
    /// Assistive technology activated a widget.
    Activate(Id),
    /// Assistive technology moved focus.
    FocusOn(Id),
    /// Assistive technology changed a value.
    SetValue(Id, String),
    Tick,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Text,
    Cross,
    Move,
    SizeWE,
    SizeNS,
    SizeNWSE,
    SizeNESW,
    No,
    Wait,
}
#[derive(Clone, Debug)]
pub struct Access {
    pub id: Id,
    pub role: Role,
    pub label: String,
    pub value: Option<String>,
    pub rect: Rect,
    pub on: Option<bool>,
    pub enabled: bool,
    pub focusable: bool,
}
struct Popup {
    id: Id,
    anchor: Rect,
    z: u32,
    fresh: bool,
    /// Stays open while its parent menu is clicked.
    sub: bool,
}
#[derive(Default)]
struct MenuState {
    sel: Option<usize>,
    sub: Option<usize>,
}
/// Interface state kept between frames.
#[derive(Default)]
pub struct Mem {
    pub focus: Id,
    pub key_nav: bool,
    pub pos: Point,
    pub mods: Mods,
    active: Id,
    active_button: Option<Button>,
    hot: Id,
    press: Point,
    overlays: Vec<(u32, Rect)>,
    top: u32,
    popups: Vec<Popup>,
    modals: Vec<(Id, Id)>,
    scroll: HashMap<Id, f32>,
    pub state: HashMap<Id, Box<dyn Any>>,
    cache: HashMap<u64, (TextLayout, u32)>,
    frame: u32,
    anims: HashMap<Id, (f32, Instant)>,
    hover_since: Option<(Id, Instant)>,
    pub access: Vec<Access>,
    pub ime: Option<Rect>,
    pub cursor: Cursor,
    /// Next frame wanted in this many milliseconds.
    pub wake: Option<u32>,
    pub again: bool,
    pub reduced_motion: bool,
}
impl Mem {
    pub fn captured(&self) -> bool {
        self.active != 0
    }
    /// Where the current press began, while a button is down.
    pub fn active_press(&self) -> Option<Point> {
        (self.active != 0).then_some(self.press)
    }
    pub fn popup_open(&self) -> bool {
        !self.popups.is_empty()
    }
    pub fn overlay_open(&self) -> bool {
        !self.popups.is_empty() || !self.modals.is_empty()
    }
    pub fn close_popups(&mut self) {
        self.popups.clear()
    }
    /// Is the point over a popup or dialog?
    pub fn covered(&self, p: Point) -> bool {
        self.overlays.iter().any(|o| o.1.contains(p))
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Response {
    pub id: Id,
    pub hovered: bool,
    /// Pressed and held on this widget.
    pub held: bool,
    pub clicked: bool,
    pub double: bool,
    pub right: bool,
    pub focused: bool,
}
/// A command shown in menus, toolbars and the palette.
#[derive(Clone, Debug)]
pub struct Item {
    pub cmd: String,
    pub arg: String,
    pub label: String,
    /// For example "Ctrl+Shift+S". The shell routes it.
    pub key: &'static str,
    pub icon: &'static str,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub sub: Vec<Item>,
    pub sep: bool,
}
pub fn item(cmd: impl Into<String>, label: impl Into<String>) -> Item {
    Item {
        cmd: cmd.into(),
        arg: String::new(),
        label: label.into(),
        key: "",
        icon: "",
        enabled: true,
        checked: None,
        sub: vec![],
        sep: false,
    }
}
pub fn separator() -> Item {
    Item {
        sep: true,
        ..item("", "")
    }
}
pub fn submenu(label: impl Into<String>, sub: Vec<Item>) -> Item {
    Item {
        sub,
        ..item("", label)
    }
}
impl Item {
    pub fn key(mut self, k: &'static str) -> Item {
        self.key = k;
        self
    }
    pub fn icon(mut self, k: &'static str) -> Item {
        self.icon = k;
        self
    }
    pub fn arg(mut self, a: impl Into<String>) -> Item {
        self.arg = a.into();
        self
    }
    pub fn on(mut self, e: bool) -> Item {
        self.enabled = e;
        self
    }
    pub fn check(mut self, c: bool) -> Item {
        self.checked = Some(c);
        self
    }
}
/// Does a key event match a shortcut such as "Ctrl+Shift+S"?
pub fn shortcut(s: &str, k: u16, m: Mods) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut want = Mods::default();
    let mut rest = s;
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            want.ctrl = true;
            rest = r
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            want.shift = true;
            rest = r
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            want.alt = true;
            rest = r
        } else {
            break;
        }
    }
    let code = match rest {
        "Enter" => key::ENTER,
        "Delete" | "Del" => key::DELETE,
        "Backspace" => key::BACK,
        "Home" => key::HOME,
        "End" => key::END,
        "PgUp" => key::PGUP,
        "PgDn" => key::PGDN,
        "Left" => key::LEFT,
        "Right" => key::RIGHT,
        "Up" => key::UP,
        "Down" => key::DOWN,
        "Tab" => key::TAB,
        "Space" => key::SPACE,
        "Esc" => key::ESC,
        "+" | "=" => 187,
        "-" => 189,
        "," => 188,
        "." => 190,
        ";" => 186,
        "/" => 191,
        "`" => 192,
        "[" => 219,
        "\\" => 220,
        "]" => 221,
        "'" => 222,
        f if f.len() > 1 && f.starts_with('F') => f[1..].parse::<u16>().map_or(0, |n| 111 + n),
        c => c
            .bytes()
            .next()
            .map_or(0, |b| b.to_ascii_uppercase() as u16),
    };
    let k = match k {
        107 => 187,
        109 => 189,
        96..=105 if want.ctrl => k - 48,
        k => k,
    };
    code == k && want == m
}
/// Digits as the interface language writes them.
pub fn digits(s: impl std::fmt::Display, ar: bool) -> String {
    let s = s.to_string();
    if !ar {
        return s;
    }
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x660 + c as u32 - 48).unwrap(),
            '%' => '٪',
            c => c,
        })
        .collect()
}
/// Toolbar controls. Results come back as (command, argument).
#[derive(Clone, Debug)]
pub enum ToolItem {
    /// Icon button, or a text button when the icon is empty. `checked` shows a pressed state.
    Button(Item),
    /// Icon and text together.
    Wide(Item),
    /// Opens `sub`.
    Menu(Item),
    /// Editable choice list. Returns the chosen or typed text.
    Combo {
        cmd: String,
        tip: String,
        value: String,
        width: f32,
        options: std::rc::Rc<Vec<String>>,
        /// Draw each option in its own font.
        fonts: bool,
    },
    Color {
        cmd: String,
        tip: String,
        icon: &'static str,
        value: Option<Color>,
        /// Offer "none" and return an empty argument for it.
        clearable: bool,
    },
    Sep,
}
impl ToolItem {
    fn width(&self, ui: &Ui) -> f32 {
        match self {
            ToolItem::Button(i) if i.icon.is_empty() => ui.measure(&i.label, 13., 500) + 20.,
            ToolItem::Button(_) => 32.,
            ToolItem::Wide(i) => ui.measure(&i.label, 13., 500) + 44.,
            ToolItem::Menu(i) if i.icon.is_empty() => ui.measure(&i.label, 13., 500) + 34.,
            ToolItem::Menu(_) => 44.,
            ToolItem::Combo { width, .. } => width + 4.,
            ToolItem::Color { .. } => 44.,
            ToolItem::Sep => 13.,
        }
    }
}
pub const PALETTE: [[u32; 10]; 6] = [
    [
        0x000000, 0x434343, 0x666666, 0x999999, 0xB7B7B7, 0xCCCCCC, 0xD9D9D9, 0xEFEFEF, 0xF7F7F7,
        0xFFFFFF,
    ],
    [
        0x980000, 0xC00000, 0xE06B00, 0xFFC000, 0x2E8B57, 0x008C95, 0x2D5FA8, 0x1F3FBF, 0x7030A0,
        0xC2185B,
    ],
    [
        0xE6B8AF, 0xF4CCCC, 0xFCE5CD, 0xFFF2CC, 0xD9EAD3, 0xD0E0E3, 0xC9DAF8, 0xCFE2F3, 0xD9D2E9,
        0xEAD1DC,
    ],
    [
        0xDD7E6B, 0xEA9999, 0xF9CB9C, 0xFFE599, 0xB6D7A8, 0xA2C4C9, 0xA4C2F4, 0x9FC5E8, 0xB4A7D6,
        0xD5A6BD,
    ],
    [
        0xA61C00, 0xCC0000, 0xE69138, 0xF1C232, 0x6AA84F, 0x45818E, 0x3C78D8, 0x3D85C6, 0x674EA7,
        0xA64D79,
    ],
    [
        0x5B0F00, 0x660000, 0x783F04, 0x7F6000, 0x274E13, 0x0C343D, 0x1C4587, 0x073763, 0x20124D,
        0x4C1130,
    ],
];
pub struct Ui<'a> {
    pub p: &'a Painter,
    pub mem: &'a mut Mem,
    pub t: Theme,
    pub ar: bool,
    pub ev: Event,
    pub size: Rect,
    z: u32,
    clip: Rect,
    layers: Vec<(u32, ID2D1CommandList)>,
    order: Vec<(Id, u32)>,
    overlays: Vec<(u32, Rect)>,
    floats: Vec<u32>,
    modals: Vec<Id>,
    seed: Id,
    tip: Option<(String, Rect)>,
}
fn mix(seed: Id, v: impl Hash) -> Id {
    let mut h = std::hash::DefaultHasher::new();
    seed.hash(&mut h);
    v.hash(&mut h);
    h.finish() | 1
}
impl<'a> Ui<'a> {
    /// Runs one frame: `f` handles `ev` and paints everything.
    pub fn frame<R>(
        p: &'a Painter,
        mem: &'a mut Mem,
        t: Theme,
        ar: bool,
        size: Rect,
        ev: Event,
        f: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        mem.frame = mem.frame.wrapping_add(1);
        let now = mem.frame;
        if now.is_multiple_of(64) {
            mem.cache.retain(|_, v| now.wrapping_sub(v.1) < 64)
        }
        mem.access.clear();
        mem.ime = None;
        mem.cursor = Cursor::Arrow;
        mem.wake = None;
        mem.again = false;
        mem.hot = 0;
        let mut ev = ev;
        match &ev {
            Event::Down { .. } => {
                mem.key_nav = false;
                mem.press = mem.pos;
                mem.hover_since = None;
                let pos = mem.pos;
                let on = mem
                    .overlays
                    .iter()
                    .filter(|o| o.1.contains(pos))
                    .map(|o| o.0)
                    .max()
                    .unwrap_or(0);
                let keep = |x: &Popup| x.z <= on || (on > 0 && x.sub && x.z == on + 1);
                if !mem.popups.iter().all(keep) {
                    mem.popups.retain(keep);
                    ev = Event::None;
                    mem.again = true;
                }
            }
            Event::Key(key::ESC) if mem.popups.last().is_some_and(|x| x.z == mem.top) => {
                mem.popups.pop();
                ev = Event::None;
                mem.again = true;
            }
            Event::FocusOn(id) => {
                mem.focus = *id;
                mem.key_nav = true
            }
            _ => {}
        }
        for x in &mut mem.popups {
            x.fresh = false
        }
        let mut ui = Ui {
            p,
            mem,
            t,
            ar,
            ev,
            size,
            z: 0,
            clip: size,
            layers: vec![],
            order: vec![],
            overlays: vec![],
            floats: vec![],
            modals: vec![],
            seed: 1,
            tip: None,
        };
        let r = f(&mut ui);
        ui.finish();
        r
    }
    fn finish(mut self) {
        if let Some((text, at)) = self.tip.take() {
            self.draw_tip(&text, at)
        }
        self.layers.sort_by_key(|l| l.0);
        for (_, l) in &self.layers {
            self.p.replay(l)
        }
        let floats = &self.floats;
        let top = self
            .overlays
            .iter()
            .map(|o| o.0)
            .filter(|z| !floats.contains(z))
            .max()
            .unwrap_or(0);
        let m = self.mem;
        // Popups whose owner disappeared close themselves.
        let shown = &self.overlays;
        m.popups
            .retain(|x| x.fresh || shown.iter().any(|o| o.0 == x.z));
        let ids: Vec<Id> = self
            .order
            .iter()
            .filter(|x| x.1 == top || (top == 0 && floats.contains(&x.1)))
            .map(|x| x.0)
            .collect();
        if let Event::Key(key::TAB) = self.ev {
            if !m.mods.ctrl && !m.mods.alt && !ids.is_empty() {
                let at = ids.iter().position(|i| *i == m.focus);
                let n = ids.len();
                m.focus = ids[match (at, m.mods.shift) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, false) => 0,
                    (None, true) => n - 1,
                }];
                m.key_nav = true;
                m.again = true;
            }
        }
        for id in &self.modals {
            if !m.modals.iter().any(|x| x.0 == *id) {
                m.modals.push((*id, m.focus));
                if !ids.contains(&m.focus) {
                    m.focus = ids.first().copied().unwrap_or(0);
                }
                m.again = true;
            }
        }
        while let Some((id, back)) = m.modals.last().copied() {
            if self.modals.contains(&id) {
                break;
            }
            m.modals.pop();
            m.focus = back;
            m.again = true;
        }
        m.again |= top != m.top;
        m.overlays = self.overlays;
        m.top = top;
        if matches!(self.ev, Event::Up { .. } | Event::Cancel) {
            m.active = 0;
            m.active_button = None;
        }
    }
    /// Picks the wording for the interface language.
    pub fn tr<'s>(&self, en: &'s str, ar: &'s str) -> &'s str {
        if self.ar {
            ar
        } else {
            en
        }
    }
    pub fn id(&self, v: impl Hash) -> Id {
        mix(self.seed, v)
    }
    /// Scopes ids created inside `f`.
    pub fn scope<R>(&mut self, v: impl Hash, f: impl FnOnce(&mut Ui) -> R) -> R {
        let old = self.seed;
        self.seed = mix(old, v);
        let r = f(self);
        self.seed = old;
        r
    }
    pub fn pos(&self) -> Point {
        self.mem.pos
    }
    pub fn mods(&self) -> Mods {
        self.mem.mods
    }
    /// Where the current press started.
    pub fn press_pos(&self) -> Point {
        self.mem.press
    }
    pub fn again(&mut self) {
        self.mem.again = true
    }
    pub fn wake(&mut self, ms: u32) {
        self.mem.wake = Some(self.mem.wake.map_or(ms, |w| w.min(ms)))
    }
    pub fn cursor(&mut self, c: Cursor) {
        self.mem.cursor = c
    }
    pub fn clip_rect(&self) -> Rect {
        self.clip
    }
    pub fn clip<R>(&mut self, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
        let old = self.clip;
        self.clip = old.intersect(&r);
        self.p.push_clip(r);
        let v = f(self);
        self.p.pop_clip();
        self.clip = old;
        v
    }
    /// Is the pointer over `r`, not clipped and not covered by a popup?
    pub fn over(&self, r: Rect) -> bool {
        let p = self.mem.pos;
        r.contains(p)
            && self.clip.contains(p)
            && !self
                .mem
                .overlays
                .iter()
                .any(|o| o.0 > self.z && o.1.contains(p))
    }
    pub fn focused(&self, id: Id) -> bool {
        self.mem.focus == id
    }
    pub fn focus(&mut self, id: Id) {
        self.mem.focus = id
    }
    /// The widget holding a mouse press.
    pub fn is_active(&self, id: Id) -> bool {
        self.mem.active == id
    }
    /// Keyboard events reach only widgets in the topmost popup or dialog.
    pub fn receives_keys(&self) -> bool {
        self.z >= self.mem.top
    }
    /// True once when this key arrives with exactly these modifiers. Consumes it.
    pub fn pressed(&mut self, k: u16, m: Mods) -> bool {
        if self.receives_keys() && self.ev == Event::Key(k) && self.mem.mods == m {
            self.ev = Event::None;
            return true;
        }
        false
    }
    /// Press, hover, click and keyboard activation for a rectangle.
    pub fn interact(
        &mut self,
        id: Id,
        r: Rect,
        role: Role,
        label: &str,
        enabled: bool,
    ) -> Response {
        let mut o = Response {
            id,
            ..Default::default()
        };
        if enabled {
            self.order.push((id, self.z))
        }
        if r.intersect(&self.clip).w > 0. || self.mem.focus == id {
            self.mem.access.push(Access {
                id,
                role,
                label: label.into(),
                value: None,
                rect: r,
                on: None,
                enabled,
                focusable: true,
            });
        }
        let over = self.over(r);
        o.hovered = over && (self.mem.active == 0 || self.mem.active == id);
        o.focused = self.mem.focus == id;
        if o.hovered {
            self.mem.hot = id
        }
        if !enabled {
            return Response {
                hovered: o.hovered,
                id,
                ..Default::default()
            };
        }
        match self.ev {
            Event::Down { button, clicks, .. } if over && self.mem.active == 0 => {
                self.mem.active = id;
                self.mem.active_button = Some(button);
                self.mem.focus = id;
                o.focused = true;
                o.held = true;
                o.double = clicks == 2 && button == Button::Left;
                self.ev = Event::None;
            }
            Event::Up { button } if self.mem.active == id => {
                o.clicked = over && button == Button::Left;
                o.right = over && button == Button::Right;
                self.mem.active = 0;
                self.mem.active_button = None;
                self.ev = Event::None;
                self.mem.again = true;
            }
            Event::Cancel if self.mem.active == id => self.mem.active = 0,
            Event::Key(key::ENTER | key::SPACE)
                if o.focused
                    && self.receives_keys()
                    && !self.mem.mods.ctrl
                    && !self.mem.mods.alt =>
            {
                o.clicked = true;
                self.ev = Event::None;
                self.mem.again = true;
            }
            Event::Activate(x) if x == id => {
                o.clicked = true;
                self.ev = Event::None;
                self.mem.again = true;
            }
            _ => {}
        }
        o.held |= self.mem.active == id && self.mem.active_button == Some(Button::Left);
        o
    }
    /// Raw input for a document surface. Returns the event when it belongs to this surface:
    /// presses inside, everything while captured, wheel and zoom when hovered, keys when focused.
    pub fn canvas(&mut self, id: Id, r: Rect, label: &str, value: Option<String>) -> Event {
        self.order.push((id, self.z));
        self.mem.access.push(Access {
            id,
            role: Role::Document,
            label: label.into(),
            value,
            rect: r,
            on: None,
            enabled: true,
            focusable: true,
        });
        let over = self.over(r);
        if over && (self.mem.active == 0 || self.mem.active == id) {
            self.mem.hot = id
        }
        let mine = match &self.ev {
            Event::Down { button, .. } if over && self.mem.active == 0 => {
                self.mem.active = id;
                self.mem.active_button = Some(*button);
                self.mem.focus = id;
                true
            }
            Event::Move => self.mem.active == id || (over && self.mem.active == 0),
            Event::Up { .. } | Event::Cancel if self.mem.active == id => {
                self.mem.active = 0;
                self.mem.active_button = None;
                true
            }
            Event::Wheel { .. } | Event::Zoom(_) => over,
            Event::Key(_) | Event::Text(_) | Event::Compose(_) => {
                self.mem.focus == id && self.receives_keys()
            }
            _ => false,
        };
        if mine {
            // Tab stays available for leaving the canvas unless the editor takes it from `ui.ev`.
            std::mem::replace(&mut self.ev, Event::None)
        } else {
            Event::None
        }
    }
    /// Returns an event a canvas did not use, for example Tab.
    pub fn give_back(&mut self, e: Event) {
        self.ev = e
    }
    /// Adds state to the most recent accessible node.
    pub fn describe(&mut self, on: Option<bool>, value: Option<String>) {
        if let Some(a) = self.mem.access.last_mut() {
            a.on = on;
            a.value = value
        }
    }
    pub fn focus_ring(&self, id: Id, r: Rect, radius: f32) {
        if self.mem.focus == id && self.mem.key_nav {
            self.p
                .round_stroke(r.inset(-2., -2.), radius + 2., self.t.accent, 2.)
        }
    }
    /// Eased 0..1 transition toward `on`.
    pub fn anim(&mut self, id: Id, on: bool) -> f32 {
        let goal = on as u8 as f32;
        if self.mem.reduced_motion {
            return goal;
        }
        let now = Instant::now();
        let e = self.mem.anims.entry(id).or_insert((goal, now));
        let dt = now.duration_since(e.1).as_secs_f32().min(0.05) / 0.11;
        e.1 = now;
        if e.0 != goal {
            e.0 = if e.0 < goal {
                (e.0 + dt).min(goal)
            } else {
                (e.0 - dt).max(goal)
            };
        }
        let v = e.0;
        if v != goal {
            self.wake(12)
        }
        v
    }
    // ---- text ----
    pub fn layout(&mut self, s: &str, style: &Style, para: &Para) -> TextLayout {
        let mut h = std::hash::DefaultHasher::new();
        s.hash(&mut h);
        style.family.hash(&mut h);
        (
            style.size.to_bits(),
            style.weight,
            style.italic,
            style.underline,
            para.width.to_bits(),
            para.align as u8,
            para.rtl,
            para.wrap,
            para.ellipsis,
        )
            .hash(&mut h);
        let k = h.finish();
        let f = self.mem.frame;
        let e = self
            .mem
            .cache
            .entry(k)
            .or_insert_with(|| (TextLayout::plain(s, style, para), f));
        e.1 = f;
        e.0.clone()
    }
    pub fn measure(&self, s: &str, size: f32, weight: u16) -> f32 {
        TextLayout::plain(s, &Style::ui(size, weight), &Para::default()).width
    }
    /// One line, vertically centred, trimmed with an ellipsis.
    pub fn label(&mut self, r: Rect, s: &str, size: f32, weight: u16, c: Color, align: Align) {
        self.styled(r, s, &Style::ui(size, weight), c, align)
    }
    pub fn styled(&mut self, r: Rect, s: &str, style: &Style, c: Color, align: Align) {
        if s.is_empty() || r.w <= 0. {
            return;
        }
        let l = self.layout(
            s,
            style,
            &Para {
                width: r.w,
                align,
                rtl: self.ar,
                ellipsis: true,
                ..Default::default()
            },
        );
        self.p
            .text(&l, pt(r.x, self.p.snap(r.y + (r.h - l.height) / 2.)), c)
    }
    /// Wrapped text. Returns its height.
    pub fn paragraph(&mut self, r: Rect, s: &str, size: f32, c: Color) -> f32 {
        let l = self.layout(
            s,
            &Style::ui(size, 400),
            &Para {
                width: r.w,
                rtl: self.ar,
                wrap: true,
                ..Default::default()
            },
        );
        self.p.text(&l, pt(r.x, r.y), c);
        l.height
    }
    pub fn heading(&mut self, r: Rect, s: &str) {
        self.label(r, s, 13., 600, self.t.ink, Align::Start)
    }
    // ---- controls ----
    fn tip_for(&mut self, r: &Response, at: Rect, tip: &str) {
        if tip.is_empty() || !r.hovered || r.held {
            return;
        }
        match self.mem.hover_since {
            Some((id, t)) if id == r.id => {
                let ms = t.elapsed().as_millis() as u32;
                if ms >= 450 {
                    self.tip = Some((tip.into(), at))
                } else {
                    self.wake(460 - ms)
                }
            }
            _ => {
                self.mem.hover_since = Some((r.id, Instant::now()));
                self.wake(460)
            }
        }
    }
    /// Shows a tooltip for a custom widget after a short hover.
    pub fn tooltip(&mut self, r: &Response, at: Rect, tip: &str) {
        self.tip_for(r, at, tip)
    }
    fn draw_tip(&mut self, s: &str, at: Rect) {
        let l = TextLayout::plain(
            s,
            &Style::ui(12.5, 400),
            &Para {
                width: 320.,
                wrap: true,
                rtl: self.ar,
                ..Default::default()
            },
        );
        let one = self.measure(s, 12.5, 400).min(320.) + 18.;
        let h = l.height + 10.;
        let x = (at.center().x - one / 2.).clamp(4., (self.size.w - one - 4.).max(4.));
        let mut y = at.bottom() + 7.;
        if y + h > self.size.h {
            y = at.y - h - 7.
        }
        let r = rect(x, y, one, h);
        let (p, t) = (self.p, self.t);
        let shift = if self.ar { 320. - one + 18. } else { 0. };
        if let Some(c) = p.record(|| {
            p.shadow(r, 6., 8., Color::BLACK.alpha(0.2));
            p.round(r, 6., t.ink);
            p.text(&l, pt(r.x + 9. - shift, r.y + 5.), t.paper)
        }) {
            self.layers.push((u32::MAX, c))
        }
    }
    /// 32 px icon button. `tip` doubles as the accessible name.
    pub fn icon_button(
        &mut self,
        id: impl Hash,
        r: Rect,
        icon: &str,
        tip: &str,
        on: bool,
        enabled: bool,
    ) -> Response {
        let id = self.id(id);
        let o = self.interact(id, r, Role::Button, tip, enabled);
        if on {
            self.describe(Some(true), None)
        }
        self.face(&o, r, on, enabled);
        let c = if !enabled {
            self.t.ink3.alpha(0.45)
        } else if on {
            self.t.accent
        } else {
            self.t.ink
        };
        self.p.icon(icon, r, 19., c);
        self.tip_for(&o, r, tip);
        o
    }
    fn face(&mut self, o: &Response, r: Rect, on: bool, enabled: bool) {
        if on {
            self.p.round(r, 6., self.t.accent_soft)
        }
        if enabled {
            if o.held && o.hovered {
                self.p.round(r, 6., self.t.paper3)
            } else {
                let a = self.anim(o.id, o.hovered);
                if a > 0. && !on {
                    self.p.round(r, 6., self.t.paper3.alpha(0.75 * a))
                }
            }
        }
        self.focus_ring(o.id, r, 6.)
    }
    pub fn button(
        &mut self,
        r: Rect,
        label: &str,
        icon: &str,
        primary: bool,
        enabled: bool,
    ) -> bool {
        let id = self.id(("button", label));
        let o = self.interact(id, r, Role::Button, label, enabled);
        let t = self.t;
        let a = if enabled { 1. } else { 0.45 };
        let (bg, fg) = if primary {
            (t.accent, t.accent_ink)
        } else {
            (t.raised, t.ink)
        };
        let hover = self.anim(id, o.hovered && enabled);
        let bg = if primary {
            bg.mix(t.ink, 0.12 * hover)
        } else {
            bg.mix(t.paper3, 0.7 * hover)
        };
        self.p.round(r, 6., bg.alpha(a));
        if !primary {
            self.p.round_stroke(r, 6., t.line_strong.alpha(0.8 * a), 1.)
        }
        self.focus_ring(id, r, 6.);
        let tw = self.measure(label, 13.5, 500);
        let iw = if icon.is_empty() { 0. } else { 26. };
        let x = r.x + ((r.w - tw - iw) / 2.).max(6.);
        let body = rect(x, r.y, (tw + iw).min(r.w - 12.), r.h);
        if iw > 0. {
            let (ir, _) = body.start(18., self.ar);
            self.p.icon(icon, ir, 18., fg.alpha(a));
        }
        let (tr, _) = body.end(body.w - iw, self.ar);
        self.label(
            tr.inset(-1., 0.),
            label,
            13.5,
            500,
            fg.alpha(a),
            Align::Center,
        );
        o.clicked
    }
    /// Button width that fits its label.
    pub fn button_width(&self, label: &str, icon: &str) -> f32 {
        self.measure(label, 13.5, 500) + 30. + if icon.is_empty() { 0. } else { 26. }
    }
    /// Text-only quiet button.
    pub fn link(&mut self, r: Rect, label: &str) -> bool {
        let id = self.id(("link", label));
        let o = self.interact(id, r, Role::Button, label, true);
        self.face(&o, r, false, true);
        self.label(
            r.inset(6., 0.),
            label,
            13.,
            500,
            self.t.accent,
            Align::Center,
        );
        o.clicked
    }
    pub fn checkbox(&mut self, r: Rect, label: &str, on: &mut bool) -> bool {
        let id = self.id(("check", label));
        let o = self.interact(id, r, Role::CheckBox, label, true);
        if o.clicked {
            *on = !*on
        }
        self.describe(Some(*on), None);
        let (b, rest) = r.start(18., self.ar);
        let b = rect(b.x, b.center().y - 9., 18., 18.);
        if *on {
            self.p.round(b, 4., self.t.accent);
            self.p.icon("check", b, 15., self.t.accent_ink)
        } else {
            self.p.round(b, 4., self.t.raised);
            self.p.round_stroke(
                b,
                4.,
                if o.hovered {
                    self.t.accent
                } else {
                    self.t.line_strong
                },
                1.4,
            )
        }
        self.focus_ring(id, b, 4.);
        let (_, text) = rest.start(8., self.ar);
        self.label(text, label, 13.5, 400, self.t.ink, Align::Start);
        o.clicked
    }
    /// Segmented single choice. Returns true when changed.
    pub fn segments(&mut self, id: impl Hash, r: Rect, labels: &[&str], sel: &mut usize) -> bool {
        let base = self.id(id);
        let old = *sel;
        self.p.round(r, 6., self.t.raised);
        let w = r.w / labels.len() as f32;
        for (i, l) in labels.iter().enumerate() {
            let x = if self.ar {
                r.right() - w * (i + 1) as f32
            } else {
                r.x + w * i as f32
            };
            let c = rect(x, r.y, w, r.h);
            let id = mix(base, i);
            let o = self.interact(id, c, Role::RadioButton, l, true);
            self.describe(Some(i == *sel), None);
            if o.clicked {
                *sel = i
            }
            let on = i == *sel;
            if on {
                self.p.round(c.inset(1., 1.), 5., self.t.accent_soft);
                self.p.round_stroke(c, 6., self.t.accent, 1.5)
            } else if o.hovered {
                self.p.round(c.inset(2., 2.), 5., self.t.paper2)
            }
            self.focus_ring(id, c, 6.);
            self.label(
                c.inset(4., 0.),
                l,
                13.,
                500,
                if on { self.t.accent } else { self.t.ink },
                Align::Center,
            );
        }
        self.p
            .round_stroke(r, 6., self.t.line_strong.alpha(0.7), 1.);
        old != *sel
    }
    /// Underlined tab strip. Returns true when changed.
    pub fn tabs(&mut self, id: impl Hash, r: Rect, labels: &[&str], sel: &mut usize) -> bool {
        let base = self.id(id);
        let old = *sel;
        let w = r.w / labels.len() as f32;
        for (i, l) in labels.iter().enumerate() {
            let x = if self.ar {
                r.right() - w * (i + 1) as f32
            } else {
                r.x + w * i as f32
            };
            let c = rect(x, r.y, w, r.h);
            let id = mix(base, i);
            let o = self.interact(id, c, Role::Tab, l, true);
            self.describe(Some(i == *sel), None);
            if o.clicked {
                *sel = i
            }
            let on = i == *sel;
            if on {
                self.p.fill(c, self.t.accent_soft);
                self.p
                    .fill(rect(c.x, c.bottom() - 2., c.w, 2.), self.t.accent)
            } else if o.hovered {
                self.p.fill(c, self.t.paper2)
            }
            self.focus_ring(id, c.inset(3., 3.), 4.);
            self.label(
                c.inset(4., 0.),
                l,
                13.,
                500,
                if on { self.t.accent } else { self.t.ink2 },
                Align::Center,
            );
        }
        self.p.fill(
            rect(r.x, r.bottom() - self.p.px(), r.w, self.p.px()),
            self.t.line,
        );
        old != *sel
    }
    /// Horizontal slider, 0..1 mapped to `range`. Returns true while changing.
    pub fn slider(
        &mut self,
        id: impl Hash,
        r: Rect,
        label: &str,
        v: &mut f32,
        range: (f32, f32),
        step: f32,
    ) -> bool {
        let id = self.id(id);
        let old = *v;
        let o = self.interact(id, r, Role::Slider, label, true);
        let track = rect(r.x + 7., r.center().y - 2., (r.w - 14.).max(1.), 4.);
        if o.held {
            let mut k = ((self.mem.pos.x - track.x) / track.w).clamp(0., 1.);
            if self.ar {
                k = 1. - k
            }
            *v = range.0 + (range.1 - range.0) * k;
        }
        if o.focused && self.receives_keys() {
            let d = match self.ev {
                Event::Key(key::RIGHT) => step * if self.ar { -1. } else { 1. },
                Event::Key(key::LEFT) => step * if self.ar { 1. } else { -1. },
                Event::Key(key::UP) => step,
                Event::Key(key::DOWN) => -step,
                _ => 0.,
            };
            if d != 0. {
                *v += d;
                self.ev = Event::None
            }
        }
        let snapped = ((*v / step).round() * step).clamp(range.0, range.1);
        // A value between steps, such as a fitted zoom, only changes when the user moves it.
        if *v != old {
            *v = snapped
        }
        self.describe(None, Some(format!("{snapped}")));
        let k = (snapped - range.0) / (range.1 - range.0);
        self.p.round(track, 2., self.t.line_strong.alpha(0.5));
        let (fill, _) = track.start(track.w * k, self.ar);
        self.p.round(fill, 2., self.t.accent);
        let x = if self.ar {
            track.right() - track.w * k
        } else {
            track.x + track.w * k
        };
        let knob = rect(x - 7., r.center().y - 7., 14., 14.);
        self.p.ellipse(knob, self.t.accent);
        self.focus_ring(id, knob, 7.);
        old != *v
    }
    fn chevron(&self, r: Rect) {
        self.p.icon("chevD", r, 13., self.t.ink2);
    }
    /// Closed drop-down choice. Returns the newly chosen index.
    pub fn select(
        &mut self,
        id: impl Hash,
        r: Rect,
        label: &str,
        options: &[&str],
        sel: usize,
    ) -> Option<usize> {
        let id = self.id(id);
        let o = self.interact(id, r, Role::ComboBox, label, true);
        let current = options.get(sel).copied().unwrap_or("");
        self.describe(None, Some(current.into()));
        self.p.round(r, 6., self.t.raised);
        self.p.round_stroke(
            r,
            6.,
            if o.hovered {
                self.t.accent
            } else {
                self.t.line_strong.alpha(0.8)
            },
            1.,
        );
        self.focus_ring(id, r, 6.);
        let (c, text) = r.end(26., self.ar);
        self.chevron(c);
        self.label(
            text.inset(10., 0.),
            current,
            13.5,
            400,
            self.t.ink,
            Align::Start,
        );
        let step = if o.focused && self.receives_keys() {
            match self.ev {
                Event::Key(key::DOWN) if !self.mem.mods.alt => {
                    Some((sel + 1).min(options.len() - 1))
                }
                Event::Key(key::UP) => Some(sel.saturating_sub(1)),
                _ => None,
            }
        } else {
            None
        };
        if step.is_some() {
            self.ev = Event::None;
            return step.filter(|s| *s != sel);
        }
        if o.clicked {
            self.open_popup(id, r)
        }
        let items: Vec<Item> = options
            .iter()
            .enumerate()
            .map(|(i, s)| item(i.to_string(), *s).check(i == sel))
            .collect();
        self.menu(id, &items, r.w).and_then(|i| i.cmd.parse().ok())
    }
    /// Single or multi-line text box. The caller owns the state. Returns true when the text changed.
    pub fn text_box(
        &mut self,
        id: impl Hash,
        r: Rect,
        label: &str,
        hint: &str,
        e: &mut TextEdit,
    ) -> bool {
        let id = self.id(id);
        self.field(id, r, label, hint, e, true)
    }
    /// Is the text box with this key focused?
    pub fn box_focused(&self, id: impl Hash) -> bool {
        self.focused(self.id(id))
    }
    pub fn field(
        &mut self,
        id: Id,
        r: Rect,
        label: &str,
        hint: &str,
        e: &mut TextEdit,
        frame: bool,
    ) -> bool {
        let was = self.mem.focus == id;
        self.order.push((id, self.z));
        self.mem.access.push(Access {
            id,
            role: if e.multiline {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            },
            label: label.into(),
            value: Some(e.text.clone()),
            rect: r,
            on: None,
            enabled: true,
            focusable: true,
        });
        let over = self.over(r);
        let before = e.text.clone();
        if over {
            self.cursor(Cursor::Text)
        }
        let focused = was || (over && matches!(self.ev, Event::Down { .. }));
        if frame {
            self.p.round(r, 6., self.t.raised);
            self.p.round_stroke(
                r,
                6.,
                if focused {
                    self.t.accent
                } else {
                    self.t.line_strong.alpha(0.8)
                },
                if focused { 2. } else { 1. },
            )
        }
        let inner = r.inset(
            if frame { 9. } else { 4. },
            if e.multiline { 7. } else { 0. },
        );
        let style = Style::ui(13.5, 400);
        let rtl = first_strong(&e.text).unwrap_or(self.ar);
        let para = Para {
            width: if e.multiline { inner.w } else { f32::INFINITY },
            rtl,
            wrap: e.multiline,
            ..Default::default()
        };
        let shown = |e: &TextEdit| {
            let mut s = e.text.clone();
            s.insert_str(e.caret.min(s.len()), &e.compose);
            s
        };
        let mut l = self.layout(&shown(e), &style, &para);
        let sid = mix(id, "scroll");
        let multiline = e.multiline;
        let origin = |ui: &Ui, l: &TextLayout| {
            let s = ui.mem.scroll.get(&sid).copied().unwrap_or(0.);
            if multiline {
                pt(inner.x, inner.y - s)
            } else {
                let x = if rtl {
                    inner.right() - l.width - 1. + s
                } else {
                    inner.x - s
                };
                pt(x, inner.y + (inner.h - l.height) / 2.)
            }
        };
        let o = origin(self, &l);
        let at = pt(self.mem.pos.x - o.x, self.mem.pos.y - o.y);
        match self.ev.clone() {
            Event::Down { button, clicks, .. } if over && self.mem.active == 0 => {
                self.mem.active = id;
                self.mem.active_button = Some(button);
                self.mem.focus = id;
                let i = l.hit(at).min(e.text.len());
                match (button, clicks) {
                    (Button::Left, 1) => e.move_to(i, self.mem.mods.shift),
                    (Button::Left, 2) => {
                        let w = crate::edit::word_at(&e.text, i);
                        e.anchor = w.start;
                        e.caret = w.end
                    }
                    (Button::Left, _) => e.select_all(),
                    _ => {
                        if e.selection().is_empty() {
                            e.move_to(i, false)
                        }
                    }
                }
                self.ev = Event::None
            }
            Event::Move
                if self.mem.active == id && self.mem.active_button == Some(Button::Left) =>
            {
                e.move_to(l.hit(at).min(e.text.len()), true)
            }
            Event::Up { button } if self.mem.active == id => {
                self.mem.active = 0;
                if button == Button::Right {
                    self.open_popup(
                        mix(id, "menu"),
                        rect(self.mem.pos.x, self.mem.pos.y, 0., 0.),
                    )
                }
                self.ev = Event::None
            }
            Event::Wheel { dy, .. } if over && e.multiline => {
                let max = (l.height - inner.h).max(0.);
                let s = self.mem.scroll.entry(sid).or_default();
                *s = (*s - dy).clamp(0., max);
                self.ev = Event::None
            }
            Event::SetValue(i, v) if i == id => {
                e.select_all();
                e.insert(&v);
                self.ev = Event::None
            }
            ev if focused && self.receives_keys() => {
                if edit_event(e, &ev, self.mem.mods, &l) {
                    self.ev = Event::None
                }
            }
            _ => {}
        }
        let cid = mix(id, "menu");
        let (sel, ar) = (!e.selection().is_empty(), self.ar);
        let l2 = |en: &'static str, a: &'static str| if ar { a } else { en };
        if self.popup_open(cid) {
            let items = [
                item("x", l2("Cut", "قص")).key("Ctrl+X").on(sel).icon("cut"),
                item("c", l2("Copy", "نسخ"))
                    .key("Ctrl+C")
                    .on(sel)
                    .icon("copy"),
                item("v", l2("Paste", "لصق")).key("Ctrl+V").icon("paste"),
                separator(),
                item("a", l2("Select all", "تحديد الكل")).key("Ctrl+A"),
            ];
            if let Some(i) = self.menu(cid, &items, 0.) {
                let m = Mods {
                    ctrl: true,
                    ..Default::default()
                };
                edit_event(
                    e,
                    &Event::Key(i.cmd.as_bytes()[0].to_ascii_uppercase() as u16),
                    m,
                    &l,
                );
            }
        }
        let changed = e.text != before;
        l = self.layout(&shown(e), &style, &para);
        let caret = l.caret(e.caret + e.compose.len());
        if focused {
            // Keep the caret visible.
            let s = self.mem.scroll.entry(sid).or_default();
            if e.multiline {
                let max = (l.height - inner.h).max(0.);
                if changed || !matches!(self.ev, Event::Wheel { .. }) {
                    *s = s.min(caret.y).max(caret.bottom() - inner.h);
                }
                *s = s.clamp(0., max)
            } else {
                let c = if rtl { l.width - caret.x } else { caret.x };
                *s = s
                    .min(c)
                    .max(c - inner.w + 2.)
                    .clamp(0., (l.width - inner.w + 2.).max(0.))
            }
        }
        let o = origin(self, &l);
        let t = self.t;
        self.clip(inner.inset(-2., 0.), |ui| {
            if e.text.is_empty() && e.compose.is_empty() {
                let mut h = inner;
                if e.multiline {
                    h.h = 20.
                }
                ui.label(h, hint, 13.5, 400, t.ink3, Align::Start)
            }
            if focused {
                for q in l.range_rects(e.selection()) {
                    ui.p.fill(q.offset(o.x, o.y), t.accent.alpha(0.28))
                }
            }
            ui.p.text(&l, o, t.ink);
            if !e.compose.is_empty() {
                for q in l.range_rects(e.caret..e.caret + e.compose.len()) {
                    ui.p.fill(rect(q.x + o.x, q.bottom() + o.y - 1., q.w, 1.), t.accent)
                }
            }
            if focused {
                let c = caret.offset(o.x, o.y);
                ui.p.fill(rect(ui.p.snap(c.x), c.y, 1.5, c.h), t.ink);
                ui.mem.ime = Some(c)
            }
        });
        if changed {
            self.mem.again = true
        }
        changed
    }
    // ---- scrolling ----
    /// Vertical scroll area. `f` draws into a rectangle already offset by the scroll position.
    pub fn scroll<R>(
        &mut self,
        id: impl Hash,
        r: Rect,
        content: f32,
        f: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> R {
        let id = self.id(id);
        let max = (content - r.h).max(0.);
        let mut s = self
            .mem
            .scroll
            .get(&id)
            .copied()
            .unwrap_or(0.)
            .clamp(0., max);
        let o = self.clip(r, |ui| f(ui, rect(r.x, r.y - s, r.w, content.max(r.h))));
        if self.over(r) {
            if let Event::Wheel { dy, .. } = self.ev {
                if max > 0. {
                    s -= dy;
                    self.ev = Event::None;
                    self.mem.again = true
                }
            }
        }
        s = self.scrollbar(mix(id, "bar"), r, content, s.clamp(0., max));
        self.mem.scroll.insert(id, s);
        o
    }
    pub fn scroll_to(&mut self, id: impl Hash, top: f32, bottom: f32, view: f32) {
        let id = self.id(id);
        let s = self.mem.scroll.entry(id).or_default();
        *s = s.min(top).max(bottom - view).max(0.)
    }
    /// Vertical bar at the end edge of `r`. Returns the new position.
    pub fn scrollbar(&mut self, id: Id, r: Rect, content: f32, pos: f32) -> f32 {
        self.bar(id, r, content, pos, true)
    }
    /// Horizontal bar at the bottom of `r`.
    pub fn scrollbar_h(&mut self, id: Id, r: Rect, content: f32, pos: f32) -> f32 {
        self.bar(id, r, content, pos, false)
    }
    fn bar(&mut self, id: Id, r: Rect, content: f32, pos: f32, vertical: bool) -> f32 {
        let (len, start) = if vertical { (r.h, r.y) } else { (r.w, r.x) };
        if content <= len + 0.5 {
            return 0.;
        }
        let strip = if vertical {
            r.end(12., self.ar).0
        } else {
            r.bottom_strip(12.).0
        };
        let max = content - len;
        let size = (len * len / content).max(28.).min(len);
        let over = self.over(strip);
        let m = if vertical {
            self.mem.pos.y
        } else {
            self.mem.pos.x
        };
        let mut pos = pos;
        let off = pos / max * (len - size);
        match self.ev {
            Event::Down {
                button: Button::Left,
                ..
            } if over && self.mem.active == 0 => {
                self.mem.active = id;
                self.mem.active_button = Some(Button::Left);
                let g = m - start - off;
                let g = if (0. ..size).contains(&g) {
                    g
                } else {
                    size / 2.
                };
                self.mem.scroll.insert(id, g);
                self.ev = Event::None;
                pos = (m - start - g) / (len - size).max(1.) * max;
            }
            Event::Move if self.mem.active == id => {
                let g = self.mem.scroll.get(&id).copied().unwrap_or(0.);
                pos = (m - start - g) / (len - size).max(1.) * max;
                self.mem.again = true;
            }
            _ => {}
        }
        let pos = pos.clamp(0., max);
        let a = self.anim(id, over || self.mem.active == id);
        let w = 4. + 3. * a;
        let off = start + pos / max * (len - size);
        let c = self.t.line_strong.alpha(0.45 + 0.35 * a);
        let k = if vertical {
            rect(strip.center().x - w / 2., off + 2., w, size - 4.)
        } else {
            rect(off + 2., strip.center().y - w / 2., size - 4., w)
        };
        self.p.round(k, w / 2., c);
        pos
    }
    // ---- overlays ----
    pub fn popup_open(&self, id: Id) -> bool {
        self.mem.popups.iter().any(|p| p.id == id)
    }
    pub fn open_popup(&mut self, id: Id, anchor: Rect) {
        let z = self.z + 1;
        self.mem.popups.retain(|p| p.z < z);
        self.mem.popups.push(Popup {
            id,
            anchor,
            z,
            fresh: true,
            sub: false,
        });
        self.mem.again = true;
    }
    pub fn close_popup(&mut self, id: Id) {
        if let Some(i) = self.mem.popups.iter().position(|p| p.id == id) {
            self.mem.popups.truncate(i);
            self.mem.again = true;
        }
    }
    /// Draws a floating panel of the given size when open, next to its anchor.
    pub fn popup<R>(
        &mut self,
        id: Id,
        w: f32,
        h: f32,
        f: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> Option<R> {
        let p = self.mem.popups.iter().find(|p| p.id == id)?;
        let (a, z) = (p.anchor, p.z);
        let view = self.size;
        let h = h.min(view.h - 12.);
        let x = if self.ar { a.right() - w } else { a.x };
        let x = x.clamp(6., (view.w - w - 6.).max(6.));
        let y = if a.bottom() + 4. + h <= view.h - 6. {
            a.bottom() + 4.
        } else if a.y - h - 4. >= 6. {
            a.y - h - 4.
        } else {
            (view.h - h - 6.).max(6.)
        };
        Some(self.panel(rect(x, y, w, h), z, f))
    }
    fn panel<R>(&mut self, r: Rect, z: u32, f: impl FnOnce(&mut Ui, Rect) -> R) -> R {
        self.layer(z, r, |ui| {
            ui.p.shadow(
                r,
                9.,
                16.,
                Color::BLACK.alpha(if ui.t.dark { 0.5 } else { 0.22 }),
            );
            ui.p.round(r, 9., ui.t.paper.mix(ui.t.raised, 0.5));
            ui.p.round_stroke(r, 9., ui.t.line, 1.);
            f(ui, r)
        })
    }
    /// A layer that leaves the keyboard with whatever has the focus, such as a find bar or a hint.
    pub fn float<R>(&mut self, z: u32, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
        self.floats.push(z);
        self.layer(z, r, f)
    }
    /// Draws above everything with a lower `z` and takes its input inside `r`.
    pub fn layer<R>(&mut self, z: u32, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
        self.overlays.push((z, r));
        let (oz, oc) = (self.z, self.clip);
        self.z = z;
        self.clip = self.size;
        let mut out = None;
        let p = self.p;
        let list = p.record(|| out = Some(f(self)));
        self.z = oz;
        self.clip = oc;
        if let Some(l) = list {
            self.layers.push((z, l))
        }
        out.expect("layer body ran")
    }
    /// Centred dialog. Returns true when the user asked to close it (Escape or the close button).
    pub fn modal<R>(
        &mut self,
        id: impl Hash,
        w: f32,
        h: f32,
        title: &str,
        f: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> (bool, R) {
        let id = self.id(id);
        self.modals.push(id);
        let v = self.size;
        let (w, h) = (w.min(v.w - 24.), h.min(v.h - 24.));
        let r = rect((v.w - w) / 2., ((v.h - h) * 0.42).max(12.), w, h);
        let z = (self.z / 100 + 1) * 100;
        self.layer(z, v, |ui| {
            ui.p.fill(v, Color::BLACK.alpha(if ui.t.dark { 0.5 } else { 0.28 }));
            ui.p.shadow(r, 12., 24., Color::BLACK.alpha(0.3));
            ui.p.round(r, 12., ui.t.paper);
            ui.p.round_stroke(r, 12., ui.t.line, 1.);
            ui.mem.access.push(Access {
                id,
                role: Role::Dialog,
                label: title.into(),
                value: None,
                rect: r,
                on: None,
                enabled: true,
                focusable: false,
            });
            let body = r.inset(20., 16.);
            let (head, rest) = body.top(32.);
            let (x, tr) = head.end(32., ui.ar);
            ui.label(tr, title, 17., 600, ui.t.ink, Align::Start);
            let out = f(ui, rest.top(10.).1);
            // Drawn last so the first field, not the close button, receives initial focus.
            let tip = ui.tr("Close", "إغلاق").to_owned();
            let mut close = ui
                .icon_button(("close", id), x, "close", &tip, false, true)
                .clicked;
            close |= ui.receives_keys() && ui.pressed(key::ESC, Mods::default());
            (close, out)
        })
    }
    /// Popup menu for an id opened with [`Ui::open_popup`]. Returns the chosen item.
    pub fn menu(&mut self, id: Id, items: &[Item], min_w: f32) -> Option<Item> {
        if !self.popup_open(id) {
            self.mem.state.remove(&id);
            return None;
        }
        let row = |i: &Item| if i.sep { 9. } else { 30. };
        let icons = items
            .iter()
            .any(|i| !i.icon.is_empty() || i.checked.is_some());
        let lead = if icons { 34. } else { 14. };
        let mut w = min_w.max(120.);
        for i in items {
            let k = if i.key.is_empty() {
                0.
            } else {
                self.measure(i.key, 12., 400) + 24.
            };
            let s = if i.sub.is_empty() { 0. } else { 22. };
            w = w.max(lead + self.measure(&i.label, 13.5, 400) + k + s + 16.)
        }
        let w = w.min(420.);
        let h = items.iter().map(row).sum::<f32>() + 10.;
        let mut st = self
            .mem
            .state
            .remove(&id)
            .and_then(|b| b.downcast::<MenuState>().ok())
            .map_or(MenuState::default(), |b| *b);
        let top_menu = !st.sub.is_some_and(|i| self.popup_open(mix(id, i)));
        if top_menu {
            st.sub = None
        }
        let pick = self.popup(id, w, h, |ui, r| {
            let mut out: Option<Item> = None;
            let n = items.len();
            let live = |i: usize| !items[i].sep && items[i].enabled;
            if ui.receives_keys() && top_menu {
                let (fwd, back) = if ui.ar {
                    (key::LEFT, key::RIGHT)
                } else {
                    (key::RIGHT, key::LEFT)
                };
                let step = |from: Option<usize>, d: i32| {
                    let mut i = from.unwrap_or(if d > 0 { n - 1 } else { 0 });
                    for _ in 0..n {
                        i = (i as i32 + d).rem_euclid(n as i32) as usize;
                        if live(i) {
                            break;
                        }
                    }
                    Some(i)
                };
                let mut used = true;
                match ui.ev {
                    Event::Key(key::DOWN) => st.sel = step(st.sel, 1),
                    Event::Key(key::UP) => st.sel = step(st.sel, -1),
                    Event::Key(key::HOME) => st.sel = step(Some(n - 1), 1),
                    Event::Key(key::END) => st.sel = step(Some(0), -1),
                    Event::Key(k) if k == key::ENTER || k == key::SPACE || k == fwd => {
                        if let Some(i) = st.sel.filter(|i| live(*i)) {
                            if !items[i].sub.is_empty() {
                                st.sub = Some(i)
                            } else if k != fwd {
                                out = Some(items[i].clone())
                            } else {
                                used = false
                            }
                        } else if k == fwd {
                            used = false
                        }
                    }
                    Event::Key(k) if k == back && ui.z % 100 > 1 => ui.close_popup(id),
                    // A menu bar moves to the next menu with these.
                    Event::Key(key::LEFT | key::RIGHT) => used = false,
                    Event::Key(_) => {}
                    _ => used = false,
                }
                if used {
                    ui.ev = Event::None;
                    ui.again()
                }
            }
            let mut want_sub = st.sub;
            ui.scroll(("menu", id), r.inset(0., 5.), h - 10., |ui, area| {
                let mut y = area.y;
                for (i, it) in items.iter().enumerate() {
                    let c = rect(area.x + 5., y, area.w - 10., row(it));
                    y += c.h;
                    if it.sep {
                        ui.p.fill(
                            rect(c.x + 6., c.center().y, c.w - 12., ui.p.px()),
                            ui.t.line,
                        );
                        continue;
                    }
                    let over = ui.over(c);
                    if over && matches!(ui.ev, Event::Move) {
                        st.sel = Some(i);
                        want_sub = (!it.sub.is_empty() && it.enabled).then_some(i);
                    }
                    let iid = mix(id, ("item", i));
                    let o = ui.interact(iid, c, Role::MenuItem, &it.label, it.enabled);
                    ui.order.pop();
                    ui.describe(it.checked, None);
                    if o.clicked || (o.held && !it.sub.is_empty()) {
                        if it.sub.is_empty() {
                            out = Some(it.clone())
                        } else {
                            want_sub = Some(i)
                        }
                    }
                    let on = st.sel == Some(i) || want_sub == Some(i);
                    if on && it.enabled {
                        ui.p.round(c, 5., ui.t.accent_soft)
                    }
                    let ink = if it.enabled {
                        ui.t.ink
                    } else {
                        ui.t.ink3.alpha(0.6)
                    };
                    let (l, rest) = c.start(lead - 5., ui.ar);
                    if it.checked == Some(true) {
                        ui.p.icon("check", l, 16., ui.t.accent)
                    } else if !it.icon.is_empty() {
                        ui.p.icon(it.icon, l, 17., if it.enabled { ui.t.ink2 } else { ink })
                    }
                    if !it.key.is_empty() {
                        let (k, _) = rest.end(rest.w, ui.ar);
                        let style = Style::ui(12., 400);
                        let l = ui.layout(it.key, &style, &Para::default());
                        let x = if ui.ar {
                            k.x + 8.
                        } else {
                            k.right() - l.width - 8.
                        };
                        ui.p.text(&l, pt(x, c.center().y - l.height / 2.), ui.t.ink3)
                    }
                    if !it.sub.is_empty() {
                        let (k, _) = rest.end(20., ui.ar);
                        ui.p.icon(if ui.ar { "chevL" } else { "chevR" }, k, 13., ui.t.ink2)
                    }
                    ui.label(rest, &it.label, 13.5, 400, ink, Align::Start);
                    if want_sub == Some(i) && !ui.popup_open(mix(id, i)) {
                        // Anchor so the submenu opens beside this row.
                        let sw = 8.;
                        let a = if ui.ar {
                            rect(c.x - 6. - sw, c.y - 9., sw, 0.)
                        } else {
                            rect(c.right() + 4., c.y - 9., sw, 0.)
                        };
                        ui.open_popup(mix(id, i), a);
                        ui.mem.popups.last_mut().unwrap().sub = true;
                    }
                }
            });
            if let (None, Some(i)) = (want_sub, st.sub) {
                ui.close_popup(mix(id, i))
            }
            st.sub = want_sub;
            if let Some(i) = st.sub {
                let sub = &items[i].sub;
                if let Some(x) = ui.menu(mix(id, i), sub, 0.) {
                    out = Some(x)
                }
            }
            out
        });
        let pick = pick.flatten();
        if pick.is_some() {
            self.mem.popups.retain(|p| p.z <= self.z);
            self.mem.again = true;
        } else {
            self.mem.state.insert(id, Box::new(st));
        }
        pick
    }
    /// Right-click menu helper: opens at the pointer.
    pub fn open_menu_at_pointer(&mut self, id: Id) {
        self.open_popup(id, rect(self.mem.pos.x, self.mem.pos.y, 0., 0.))
    }
    /// Colour grid with a hex field. Some(None) means "no colour".
    pub fn color_popup(
        &mut self,
        id: Id,
        value: Option<Color>,
        clearable: bool,
    ) -> Option<Option<Color>> {
        if !self.popup_open(id) {
            self.mem.state.remove(&id);
            return None;
        }
        let h = 6. * 24. + 20. + 42. + if clearable { 36. } else { 0. };
        let r = self.popup(id, 10. * 24. + 20., h, |ui, r| {
            let mut out = None;
            let mut y = r.y + 10.;
            for (j, line) in PALETTE.iter().enumerate() {
                for (i, c) in line.iter().enumerate() {
                    let q = rect(r.x + 10. + i as f32 * 24., y, 24., 24.);
                    let col = rgb(*c);
                    let o = ui.interact(
                        mix(id, (i, j)),
                        q,
                        Role::Button,
                        &format!("#{}", col.hex()),
                        true,
                    );
                    let s = q.inset(2.5, 2.5);
                    ui.p.round(s, 4., col);
                    ui.p.round_stroke(s, 4., ui.t.line_strong.alpha(0.5), 1.);
                    if o.hovered || value.is_some_and(|v| v.to_rgb() == *c) {
                        ui.p.round_stroke(q, 5., ui.t.accent, 2.)
                    }
                    ui.focus_ring(o.id, s, 4.);
                    if o.clicked {
                        out = Some(Some(col))
                    }
                }
                y += 24.
            }
            y += 8.;
            let mut e = ui
                .mem
                .state
                .remove(&id)
                .and_then(|b| b.downcast::<TextEdit>().ok())
                .map_or_else(
                    || TextEdit::new(value.map_or(String::new(), |c| c.hex())),
                    |b| *b,
                );
            let label = ui.tr("Hex color", "اللون بالترميز السداسي");
            let box_r = rect(r.x + 10., y, r.w - 90., 32.);
            let fid = mix(id, "hex");
            let enter = ui.mem.focus == fid && ui.ev == Event::Key(key::ENTER);
            ui.field(fid, box_r, label, "RRGGBB", &mut e, true);
            let ok = ui.tr("Apply", "تطبيق");
            let parsed = Color::parse(&e.text);
            if ui.button(
                rect(r.right() - 74., y, 64., 32.),
                ok,
                "",
                false,
                parsed.is_some(),
            ) || (enter && parsed.is_some())
            {
                out = parsed.map(Some)
            }
            ui.mem.state.insert(id, Box::new(e));
            if clearable {
                let none = ui.tr("No color", "بلا لون");
                if ui.link(rect(r.x + 10., y + 38., r.w - 20., 28.), none) {
                    out = Some(None)
                }
            }
            out
        });
        let v = r.flatten();
        if v.is_some() {
            self.close_popup(id)
        }
        v
    }
    /// Lays out toolbar controls in one row and moves those that do not fit behind a "more" button.
    pub fn toolbar(
        &mut self,
        id: impl Hash,
        r: Rect,
        items: &[ToolItem],
    ) -> Option<(String, String)> {
        let base = self.id(id);
        let widths: Vec<f32> = items.iter().map(|i| i.width(self)).collect();
        let total: f32 = widths.iter().sum();
        let mut fit = items.len();
        if total > r.w {
            let mut x = 0.;
            fit = widths
                .iter()
                .position(|w| {
                    x += w;
                    x > r.w - 38.
                })
                .unwrap_or(items.len())
        }
        let mut out = None;
        self.tool_rows(base, r, &items[..fit], &widths[..fit], 0, &mut out);
        if fit < items.len() {
            let (m, _) = r.end(32., self.ar);
            let m = rect(m.x, r.center().y - 16., 32., 32.);
            let tip = self.tr("More tools", "أدوات أخرى").to_owned();
            let pid = mix(base, "more");
            if self
                .icon_button(pid, m, "more", &tip, self.popup_open(pid), true)
                .clicked
            {
                self.open_popup(pid, m)
            }
            if self.popup_open(pid) {
                let rest = &items[fit..];
                let rw = &widths[fit..];
                let w = 380f32.min(self.size.w - 20.);
                let (mut x, mut rows) = (0., 1.);
                for k in rw {
                    if x + k > w - 16. {
                        x = 0.;
                        rows += 1.
                    }
                    x += k
                }
                self.popup(pid, w, rows * 36. + 12., |ui, q| {
                    ui.tool_rows(base, q.inset(8., 6.), rest, rw, fit, &mut out)
                });
            }
        }
        out
    }
    fn tool_rows(
        &mut self,
        base: Id,
        r: Rect,
        items: &[ToolItem],
        widths: &[f32],
        first: usize,
        out: &mut Option<(String, String)>,
    ) {
        let (mut x, mut y) = (0., r.y);
        let rh = r.h.min(36.);
        for (i, it) in items.iter().enumerate() {
            let w = widths[i];
            if x + w > r.w + 0.5 {
                x = 0.;
                y += rh
            }
            let c = rect(
                if self.ar { r.right() - x - w } else { r.x + x },
                y + (rh - 32.) / 2.,
                w,
                32.,
            );
            x += w;
            let id = mix(base, first + i);
            match it {
                ToolItem::Sep => self.p.fill(
                    rect(self.p.snap(c.center().x), c.y + 6., self.p.px(), 20.),
                    self.t.line_strong.alpha(0.6),
                ),
                ToolItem::Button(b) | ToolItem::Wide(b) => {
                    let wide = matches!(it, ToolItem::Wide(_));
                    let tip = with_key(&b.label, b.key);
                    let on = b.checked == Some(true);
                    let q = c.inset(1., 0.);
                    let clicked = if !b.icon.is_empty() && !wide {
                        self.icon_button(id, q, b.icon, &tip, on, b.enabled).clicked
                    } else {
                        let o = self.interact(id, q, Role::Button, &b.label, b.enabled);
                        self.describe(b.checked, None);
                        self.face(&o, q, on, b.enabled);
                        let ink = if on { self.t.accent } else { self.t.ink };
                        let ink = if b.enabled { ink } else { ink.alpha(0.4) };
                        let mut tr = q;
                        if !b.icon.is_empty() {
                            let (ir, rest) = q.start(30., self.ar);
                            self.p.icon(b.icon, ir, 18., ink);
                            tr = rest
                        }
                        self.label(
                            tr.inset(2., 0.),
                            &b.label,
                            13.,
                            500,
                            ink,
                            if b.icon.is_empty() {
                                Align::Center
                            } else {
                                Align::Start
                            },
                        );
                        if !b.key.is_empty() {
                            self.tip_for(&o, q, &tip)
                        }
                        o.clicked
                    };
                    if clicked {
                        *out = Some((b.cmd.clone(), b.arg.clone()))
                    }
                }
                ToolItem::Menu(b) => {
                    let q = c.inset(1., 0.);
                    let o = self.interact(id, q, Role::Button, &b.label, b.enabled);
                    let open = self.popup_open(id);
                    self.face(&o, q, open, b.enabled);
                    let ink = if b.enabled {
                        self.t.ink
                    } else {
                        self.t.ink.alpha(0.4)
                    };
                    let (ch, rest) = q.end(16., self.ar);
                    self.chevron(ch);
                    if b.icon.is_empty() {
                        self.label(rest.inset(4., 0.), &b.label, 13., 500, ink, Align::Center)
                    } else {
                        self.p.icon(b.icon, rest, 19., ink);
                        self.tip_for(&o, q, &b.label)
                    }
                    if o.clicked {
                        self.open_popup(id, q)
                    }
                    if let Some(p) = self.menu(id, &b.sub, 0.) {
                        *out = Some((p.cmd, p.arg))
                    }
                }
                ToolItem::Combo {
                    cmd,
                    tip,
                    value,
                    options,
                    fonts,
                    ..
                } => {
                    if let Some(v) = self.combo(id, c.inset(2., 1.), tip, value, options, *fonts) {
                        *out = Some((cmd.clone(), v))
                    }
                }
                ToolItem::Color {
                    cmd,
                    tip,
                    icon,
                    value,
                    clearable,
                } => {
                    let q = c.inset(1., 0.);
                    let o = self.interact(id, q, Role::Button, tip, true);
                    let open = self.popup_open(id);
                    self.face(&o, q, open, true);
                    let (ch, rest) = q.end(15., self.ar);
                    self.chevron(ch);
                    self.p.icon(icon, rest.offset(0., -2.), 18., self.t.ink);
                    let bar = rect(rest.center().x - 8.5, rest.bottom() - 7., 17., 3.5);
                    match value {
                        Some(v) => self.p.round(bar, 1., *v),
                        None => self.p.round_stroke(bar, 1., self.t.line_strong, 1.),
                    }
                    self.tip_for(&o, q, tip);
                    if o.clicked {
                        self.open_popup(id, q)
                    }
                    if let Some(v) = self.color_popup(id, *value, *clearable) {
                        *out = Some((cmd.clone(), v.map_or(String::new(), |c| c.hex())))
                    }
                }
            }
        }
    }
    /// Editable list. Typing filters; Enter accepts the typed text or the highlighted option.
    pub fn combo(
        &mut self,
        id: Id,
        r: Rect,
        label: &str,
        value: &str,
        options: &[String],
        fonts: bool,
    ) -> Option<String> {
        let o = self.interact(id, r, Role::ComboBox, label, true);
        self.describe(None, Some(value.into()));
        let open = self.popup_open(id);
        self.p.round(
            r,
            6.,
            if o.hovered || open {
                self.t.paper3.alpha(0.7)
            } else {
                self.t.raised
            },
        );
        self.p
            .round_stroke(r, 6., self.t.line_strong.alpha(0.55), 1.);
        self.focus_ring(id, r, 6.);
        let (ch, rest) = r.end(if r.w < 64. { 14. } else { 20. }, self.ar);
        self.chevron(ch);
        let shown = value.to_owned();
        let pad = if r.w < 64. { 4. } else { 8. };
        self.label(
            rest.inset(pad, 0.),
            &shown,
            13.,
            400,
            self.t.ink,
            Align::Start,
        );
        self.tip_for(&o, r, label);
        let fid = mix(id, "field");
        if o.clicked {
            self.open_popup(id, r);
            self.mem
                .state
                .insert(id, Box::new((TextEdit::all(value), false, 0usize)));
            self.mem.focus = fid;
        }
        if !self.popup_open(id) {
            if open || self.mem.focus == fid {
                self.mem.focus = id
            }
            return None;
        }
        let (mut e, mut typed, mut sel) = self
            .mem
            .state
            .remove(&id)
            .and_then(|b| b.downcast::<(TextEdit, bool, usize)>().ok())
            .map_or_else(|| (TextEdit::all(value), false, 0), |b| *b);
        let q = e.text.to_lowercase();
        let list: Vec<&String> = options
            .iter()
            .filter(|s| !typed || s.to_lowercase().contains(&q))
            .collect();
        if !typed && sel == 0 {
            sel = list.iter().position(|s| s.as_str() == value).unwrap_or(0)
        }
        let w = r.w.max(if fonts { 250. } else { 110. });
        let view = (list.len() as f32 * 30.).clamp(30., 330.);
        let mut out = None;
        self.popup(id, w, view + 54., |ui, p| {
            let n = list.len();
            let mut reveal = !typed && !ui.mem.scroll.contains_key(&ui.id(("combo", id)));
            match ui.ev {
                Event::Key(key::DOWN) if n > 0 => {
                    sel = (sel + 1).min(n - 1);
                    reveal = true;
                    ui.ev = Event::None
                }
                Event::Key(key::UP) => {
                    sel = sel.saturating_sub(1);
                    reveal = true;
                    ui.ev = Event::None
                }
                Event::Key(key::ENTER) => {
                    let exact = options.iter().any(|s| s.eq_ignore_ascii_case(&e.text));
                    out = Some(if n > 0 && (!typed || (fonts && !exact)) {
                        list[sel.min(n - 1)].clone()
                    } else {
                        e.text.clone()
                    });
                    ui.ev = Event::None
                }
                _ => {}
            }
            let f = rect(p.x + 7., p.y + 7., p.w - 14., 32.);
            if ui.field(fid, f, label, value, &mut e, true) {
                typed = true;
                sel = 0;
            }
            let area = rect(p.x + 5., p.y + 45., p.w - 10., view);
            if reveal {
                ui.scroll_to(
                    ("combo", id),
                    sel as f32 * 30.,
                    sel as f32 * 30. + 30.,
                    view,
                )
            }
            ui.scroll(("combo", id), area, n as f32 * 30., |ui, a| {
                let first = ((area.y - a.y) / 30.).max(0.) as usize;
                for (i, s) in list.iter().enumerate().skip(first).take(13) {
                    let c = rect(a.x, a.y + i as f32 * 30., a.w, 30.);
                    let o = ui.interact(mix(id, ("opt", i)), c, Role::ListBoxOption, s, true);
                    ui.order.pop();
                    if o.clicked {
                        out = Some((*s).clone())
                    }
                    if o.hovered || i == sel {
                        ui.p.round(
                            c.inset(1., 1.),
                            5.,
                            if i == sel {
                                ui.t.accent_soft
                            } else {
                                ui.t.paper2
                            },
                        )
                    }
                    let st = if fonts {
                        Style::new(s, 15.)
                    } else {
                        Style::ui(13.5, 400)
                    };
                    ui.styled(c.inset(9., 0.), s, &st, ui.t.ink, Align::Start)
                }
            })
        });
        if out.is_some() {
            self.close_popup(id);
            self.mem.focus = id;
            let sid = self.id(("combo", id));
            self.mem.scroll.remove(&sid);
        } else {
            self.mem.state.insert(id, Box::new((e, typed, sel)));
        }
        out
    }
    /// Thin draggable divider. Returns the pointer delta along its axis while dragging.
    pub fn splitter(&mut self, id: impl Hash, r: Rect, vertical: bool) -> Option<f32> {
        let id = self.id(id);
        let hit = if vertical {
            r.inset(-3., 0.)
        } else {
            r.inset(0., -3.)
        };
        let over = self.over(hit);
        if over || self.mem.active == id {
            self.cursor(if vertical {
                Cursor::SizeWE
            } else {
                Cursor::SizeNS
            });
        }
        let c = if self.mem.active == id {
            self.t.accent
        } else {
            self.t.line
        };
        self.p.fill(r, c);
        match self.ev {
            Event::Down {
                button: Button::Left,
                ..
            } if over && self.mem.active == 0 => {
                self.mem.active = id;
                self.mem.active_button = Some(Button::Left);
                self.ev = Event::None;
                None
            }
            Event::Move if self.mem.active == id => {
                let d = if vertical {
                    self.mem.pos.x - self.mem.press.x
                } else {
                    self.mem.pos.y - self.mem.press.y
                };
                self.mem.press = self.mem.pos;
                self.mem.again = true;
                Some(d)
            }
            _ => None,
        }
    }
    /// Standard zoom cluster for a status bar. Occupies 210 px. `z` is 1.0 for 100%.
    pub fn zoom_control(&mut self, r: Rect, z: &mut f32, range: (f32, f32)) -> bool {
        let old = *z;
        let ar = self.ar;
        let slot = |x: f32, w: f32| rect(if ar { r.right() - x - w } else { r.x + x }, r.y, w, r.h);
        let q = |s: Rect| rect(s.center().x - 12., s.center().y - 12., 24., 24.);
        let (o, i, f) = (
            self.tr("Zoom out", "تصغير").to_owned(),
            self.tr("Zoom in", "تكبير").to_owned(),
            self.tr("Reset zoom", "إعادة ضبط التكبير").to_owned(),
        );
        if self
            .icon_button("zoom-", q(slot(0., 26.)), "minus", &o, false, true)
            .clicked
        {
            *z = (*z * 10. - 0.99).floor() / 10.
        }
        let mut k = z.ln();
        if self.slider(
            "zoom",
            slot(26., 96.),
            &f,
            &mut k,
            (range.0.ln(), range.1.ln()),
            0.01,
        ) {
            *z = k.exp()
        }
        if self
            .icon_button("zoom+", q(slot(122., 26.)), "plus", &i, false, true)
            .clicked
        {
            *z = (*z * 10. + 1.01).floor() / 10.
        }
        let s = slot(150., 56.);
        let id = self.id("zoom-reset");
        let label = digits(format!("{:.0}%", *z * 100.), ar);
        let resp = self.interact(id, s, Role::Button, &f, true);
        self.face(&resp, s.inset(2., 3.), false, true);
        if resp.clicked {
            *z = 1.
        }
        self.tip_for(&resp, s, &f);
        self.label(s, &label, 12.5, 500, self.t.ink2, Align::Center);
        *z = z.clamp(range.0, range.1);
        old != *z
    }
}
fn with_key(label: &str, k: &str) -> String {
    if k.is_empty() {
        label.into()
    } else {
        // Isolate the shortcut so it reads left to right inside Arabic.
        format!("{label}  \u{2066}{k}\u{2069}")
    }
}
/// Standard editing keys for a plain text field. Returns true when the event was used.
pub fn edit_event(e: &mut TextEdit, ev: &Event, m: Mods, l: &TextLayout) -> bool {
    use crate::{clipboard, edit::*};
    match ev {
        Event::Text(s) if !m.ctrl || m.alt => {
            e.compose.clear();
            let s: String = s
                .chars()
                .filter(|c| !c.is_control() || (*c == '\n' && e.multiline))
                .collect();
            if s.is_empty() {
                return false;
            }
            e.insert(&s)
        }
        Event::Compose(s) => {
            if !e.selection().is_empty() && !s.is_empty() {
                e.backspace(false)
            }
            e.compose = s.clone()
        }
        Event::Key(k) => match *k {
            key::LEFT | key::RIGHT => {
                // Move visually: in right-to-left text the left arrow advances.
                let rtl = first_strong(&e.text).unwrap_or(false);
                let fwd = (*k == key::RIGHT) != rtl;
                let r = e.selection();
                let to = if !m.shift && !r.is_empty() {
                    if fwd {
                        r.end
                    } else {
                        r.start
                    }
                } else {
                    match (fwd, m.ctrl) {
                        (true, true) => next_word(&e.text, e.caret),
                        (true, false) => next_char(&e.text, e.caret),
                        (false, true) => prev_word(&e.text, e.caret),
                        (false, false) => prev_char(&e.text, e.caret),
                    }
                };
                e.move_to(to, m.shift)
            }
            key::HOME | key::END => {
                let line = &l.lines()[l.line_of(e.caret)];
                let to = match (*k == key::HOME, m.ctrl || !e.multiline) {
                    (true, true) => 0,
                    (true, false) => line.range.start,
                    (false, true) => e.text.len(),
                    (false, false) => line.range.end - line.newline as usize,
                };
                e.move_to(to, m.shift)
            }
            key::UP | key::DOWN if e.multiline => {
                let c = l.caret(e.caret);
                let y = if *k == key::UP {
                    c.y - 2.
                } else {
                    c.bottom() + 2.
                };
                let to = if y < 0. {
                    0
                } else if y > l.height {
                    e.text.len()
                } else {
                    l.hit(pt(c.x, y)).min(e.text.len())
                };
                e.move_to(to, m.shift)
            }
            key::BACK if !m.alt => e.backspace(m.ctrl),
            key::DELETE if m.shift => {
                clipboard::set_text(e.selected());
                e.delete(e.selection())
            }
            key::DELETE => e.delete_forward(m.ctrl),
            key::ENTER if e.multiline => e.insert("\n"),
            key::INSERT if m.shift => e.insert(&clipboard::text().unwrap_or_default()),
            k if m.ctrl && !m.alt => match (k as u8, m.shift) {
                (b'A', false) => e.select_all(),
                (b'C', false) => {
                    if !e.selection().is_empty() {
                        clipboard::set_text(e.selected())
                    }
                }
                (b'X', false) => {
                    if !e.selection().is_empty() {
                        clipboard::set_text(e.selected());
                        e.delete(e.selection())
                    }
                }
                (b'V', _) => e.insert(&clipboard::text().unwrap_or_default()),
                (b'Z', false) => {
                    e.undo();
                }
                (b'Y', false) | (b'Z', true) => {
                    e.redo();
                }
                _ => return false,
            },
            // Let these reach the caller. Swallow the key half of a character press.
            key::TAB | key::ENTER | key::ESC | key::UP | key::DOWN => return false,
            112..=135 => return false,
            _ => return !m.alt,
        },
        _ => return false,
    }
    true
}
/// Drives an interface without a window. Used by tests and by `tools` renders.
pub struct Harness {
    pub mem: Mem,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub theme: Theme,
    pub ar: bool,
}
impl Harness {
    pub fn new(w: f32, h: f32, tool: Tool, dark: bool, ar: bool) -> Harness {
        Harness {
            mem: Mem {
                reduced_motion: true,
                pos: pt(-1., -1.),
                ..Default::default()
            },
            w,
            h,
            scale: 1.,
            theme: Theme::get(tool, dark),
            ar,
        }
    }
    /// Sends one event, then settles follow-up frames. Returns BGRA pixels of the last frame.
    pub fn send(&mut self, ev: Event, mut f: impl FnMut(&mut Ui)) -> (u32, u32, Vec<u8>) {
        let mut ev = ev;
        let mut n = 0;
        loop {
            let (t, ar, size) = (self.theme, self.ar, rect(0., 0., self.w, self.h));
            let mem = &mut self.mem;
            let out = gfx()
                .render(self.w, self.h, self.scale, |p| {
                    p.clear(t.paper);
                    Ui::frame(
                        p,
                        mem,
                        t,
                        ar,
                        size,
                        std::mem::replace(&mut ev, Event::None),
                        &mut f,
                    )
                })
                .expect("frame");
            n += 1;
            if !self.mem.again || n > 8 {
                return out;
            }
        }
    }
    /// Moves the pointer.
    pub fn hover(&mut self, x: f32, y: f32, f: impl FnMut(&mut Ui)) {
        self.mem.pos = pt(x, y);
        self.send(Event::Move, f);
    }
    pub fn down(&mut self, x: f32, y: f32, clicks: u8, mut f: impl FnMut(&mut Ui)) {
        self.hover(x, y, &mut f);
        self.send(
            Event::Down {
                button: Button::Left,
                clicks,
                touch: false,
            },
            f,
        );
    }
    pub fn up(&mut self, f: impl FnMut(&mut Ui)) {
        self.send(
            Event::Up {
                button: Button::Left,
            },
            f,
        );
    }
    pub fn click(&mut self, x: f32, y: f32, mut f: impl FnMut(&mut Ui)) {
        self.down(x, y, 1, &mut f);
        self.up(f)
    }
    pub fn drag(&mut self, a: Point, b: Point, mut f: impl FnMut(&mut Ui)) {
        self.down(a.x, a.y, 1, &mut f);
        for i in 1..=4 {
            let k = i as f32 / 4.;
            self.hover(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k, &mut f)
        }
        self.up(f)
    }
    /// For example `key("Ctrl+B", ..)`.
    pub fn key(&mut self, s: &str, f: impl FnMut(&mut Ui)) {
        let mut m = Mods {
            ctrl: s.contains("Ctrl+"),
            shift: s.contains("Shift+"),
            alt: s.contains("Alt+"),
        };
        std::mem::swap(&mut self.mem.mods, &mut m);
        let k = (1..256)
            .find(|k| shortcut(s, *k, self.mem.mods))
            .unwrap_or_else(|| panic!("unknown key {s}"));
        self.send(Event::Key(k), f);
        self.mem.mods = m;
    }
    pub fn text(&mut self, s: &str, f: impl FnMut(&mut Ui)) {
        self.send(Event::Text(s.into()), f);
    }
    /// Clicks a widget by its accessible name.
    pub fn press(&mut self, label: &str, mut f: impl FnMut(&mut Ui)) {
        self.send(Event::None, &mut f);
        let a = self
            .mem
            .access
            .iter()
            .rev()
            .find(|a| a.label == label || a.label.starts_with(&format!("{label}  ")))
            .unwrap_or_else(|| {
                panic!(
                    "no widget {label:?} in {:?}",
                    self.mem.access.iter().map(|a| &a.label).collect::<Vec<_>>()
                )
            });
        let c = a.rect.center();
        self.click(c.x, c.y, f)
    }
    pub fn png(&mut self, path: &std::path::Path, f: impl FnMut(&mut Ui)) {
        let (w, h, px) = self.send(Event::None, f);
        std::fs::write(path, gfx().encode(w, h, &px, false).unwrap()).unwrap()
    }
}
