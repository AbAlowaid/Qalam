//! Typing into cells: the box over the cell, the formula bar, references, suggestions and function help.
use super::view::*;
use super::*;
use crate::engine::cf;
use crate::engine::func;
use crate::engine::input::edit_text;
use crate::engine::parse::{tokenize, Tok};
use warraq_ui::edit::TextEdit;
use warraq_ui::text::{self, first_strong, Align, Para, TextLayout};

pub struct Edit {
    pub text: TextEdit,
    pub sheet: u32,
    pub at: Cell,
    pub orig: String,
    /// Started by typing, so arrows finish it instead of moving the caret.
    pub typed: bool,
    /// The caret is in the formula bar.
    pub bar: bool,
    point: Option<Pointing>,
    pick: usize,
    /// Suggestions were dismissed until more is typed.
    quiet: bool,
}
struct Pointing {
    span: std::ops::Range<usize>,
    anchor: Cell,
    head: Cell,
    sheet: usize,
}
pub fn ref_color(k: usize, dark: bool) -> Color {
    const LIGHT: [u32; 6] = [0x2D5FA8, 0xB8620A, 0x7A3E9D, 0xBF3B24, 0x0B7F78, 0x9A6B00];
    const DARK: [u32; 6] = [0x7FAEF0, 0xF0A24A, 0xC79BE6, 0xF07456, 0x4FC7BE, 0xE0BC55];
    rgb(if dark { DARK } else { LIGHT }[k % 6])
}
impl Edit {
    pub fn is_formula(&self) -> bool {
        self.text.text.starts_with('=') && self.text.text.len() > 1
    }
    /// The ranges a formula mentions: place in the text, sheet and cells.
    pub fn refs(&self, b: &Book) -> Vec<(std::ops::Range<usize>, u32, Range)> {
        let Some(f) = self.text.text.strip_prefix('=') else {
            return vec![];
        };
        // While a formula is unfinished, what comes before the problem still counts.
        let tokens = tokenize(f)
            .or_else(|e| tokenize(f.get(..e.at).unwrap_or("")))
            .unwrap_or_default();
        tokens
            .into_iter()
            .filter_map(|t| match t.tok {
                Tok::Ref(r) => {
                    let sheet = r
                        .sheet
                        .as_ref()
                        .map_or(Some(self.sheet), |n| b.find(n).map(|i| b.sheets[i].id))?;
                    Some((t.start + 1..t.end + 1, sheet, r.range()))
                }
                _ => None,
            })
            .collect()
    }
    fn layout(&self, b: &Book, st: &text::Style, para: &Para, t: &Theme) -> TextLayout {
        let mut runs = vec![];
        let mut last = 0;
        for (k, (span, _, _)) in self.refs(b).into_iter().enumerate() {
            runs.push((span.start - last, st.clone()));
            runs.push((
                span.len(),
                text::Style {
                    color: Some(ref_color(k, t.dark)),
                    ..st.clone()
                },
            ));
            last = span.end;
        }
        runs.push((self.text.text.len() - last, st.clone()));
        let mut s = self.text.text.clone();
        if !self.text.compose.is_empty() {
            s.insert_str(self.text.caret, &self.text.compose);
            runs = vec![(s.len(), st.clone())];
        }
        TextLayout::new(&s, &runs, para)
    }
    /// The function around the caret and the number of the argument it is in.
    fn call(&self) -> Option<(String, usize)> {
        let f = self.text.text.strip_prefix('=')?;
        let upto = f.get(..self.text.caret.checked_sub(1)?)?;
        let mut open: Vec<(String, usize)> = vec![];
        let (mut word, mut quoted) = (String::new(), false);
        for c in upto.chars() {
            match c {
                '"' => quoted = !quoted,
                _ if quoted => {}
                '(' => open.push((std::mem::take(&mut word), 0)),
                ')' => {
                    open.pop();
                    word.clear();
                }
                ',' | ';' | '،' | '؛' => {
                    if let Some(l) = open.last_mut() {
                        l.1 += 1;
                    }
                    word.clear();
                }
                c if c.is_alphanumeric() || c == '.' || c == '_' => word.push(c),
                _ => word.clear(),
            }
        }
        open.into_iter().rev().find(|o| !o.0.is_empty())
    }
    /// The word being typed, when a function or name could complete it.
    fn word(&self) -> Option<std::ops::Range<usize>> {
        let (t, at) = (&self.text.text, self.text.caret);
        if !t.starts_with('=')
            || at < 2
            || self.quiet
            || self.point.is_some()
            || !self.text.selection().is_empty()
        {
            return None;
        }
        if t[at..].starts_with(|c: char| c.is_alphanumeric() || c == '(' || c == '_')
            || t[1..at].matches('"').count() % 2 == 1
        {
            return None;
        }
        let start = t[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_alphanumeric() || matches!(c, '.' | '_'))
            .last()?
            .0;
        let first = t[start..].chars().next()?;
        let before = t[..start].chars().next_back()?;
        (first.is_alphabetic() && !matches!(before, '$' | '!' | '\'' | '[')).then_some(start..at)
    }
}
fn can_point(text: &str, caret: usize) -> bool {
    text.starts_with('=')
        && text
            .get(..caret)
            .and_then(|t| t.trim_end().chars().next_back())
            .is_some_and(|c| "=(,;+-*/^&<>:{،؛".contains(c))
        && !text[caret..].starts_with(|c: char| c.is_alphanumeric())
}

impl Daftar {
    /// Opens the active cell for typing. `text` replaces its content.
    pub fn begin(&mut self, text: Option<&str>, typed: bool) {
        let at = self.at();
        let at = self.sheet().block(at.r, at.c).start();
        // A spilled result is edited where its formula is.
        let at = self
            .sheet()
            .spill_owner(at.r, at.c)
            .filter(|_| text.is_none())
            .unwrap_or(at);
        if at != self.at() {
            self.select(at);
        }
        let orig = edit_text(self.book(), self.i(), at.r, at.c);
        self.object = None;
        self.reveal(at);
        self.edit = Some(Edit {
            text: TextEdit::multi(text.unwrap_or(&orig)),
            sheet: self.sheet().id,
            at,
            orig,
            typed,
            bar: false,
            point: None,
            pick: 0,
            quiet: false,
        });
        self.refocus = true;
    }
    pub fn cancel_edit(&mut self) {
        if let Some(e) = self.edit.take() {
            if let Some(i) = self.book().by_id(e.sheet) {
                self.go_sheet(i);
            }
            self.refocus = true;
        }
    }
    /// Stores what was typed. Returns false when it cannot be accepted and typing goes on.
    pub fn commit(&mut self, cx: &mut Cx) -> bool {
        let Some(e) = &self.edit else { return true };
        let Some(i) = self.book().by_id(e.sheet) else {
            self.edit = None;
            return true;
        };
        let (at, mut text) = (e.at, e.text.text.clone());
        if text == e.orig {
            self.cancel_edit();
            return true;
        }
        if text.starts_with('=') {
            text = close_brackets(&text);
        }
        if let Some((msg, refused)) = cf::check(self.book(), i, at.r, at.c, &text, cx.ar) {
            if refused {
                cx.error(msg);
                return false;
            }
            cx.toast(msg);
        }
        let ranges = [Range::from(at)];
        match self.doc.attempt(|b| {
            b.put(i, at.r, at.c, &text)?;
            Ok::<_, crate::engine::parse::SyntaxError>(())
        }) {
            Ok(()) => {
                self.edit = None;
                self.go_sheet(i);
                self.refocus = true;
                self.doc.seal();
                self.fit_changed(&ranges);
                if self.sheet().spills.anchors.get(&at).is_some_and(|s| s.2) {
                    cx.toast(cx.tr(
                        "There is something in the way of this result.",
                        "يوجد ما يمنع عرض هذه النتيجة.",
                    ));
                }
                true
            }
            Err(err) => {
                if let Some(e) = &mut self.edit {
                    let to = (err.at + 1).min(e.text.text.len());
                    let to = (0..=to)
                        .rev()
                        .find(|k| e.text.text.is_char_boundary(*k))
                        .unwrap_or(0);
                    e.text.move_to(to, false);
                    e.typed = false;
                }
                cx.toast(err.text(cx.ar));
                false
            }
        }
    }
    /// Puts text in every selected cell, as Ctrl+Enter does.
    fn commit_all(&mut self, cx: &mut Cx) {
        let Some(text) = self.edit.as_ref().map(|e| e.text.text.clone()) else {
            return;
        };
        let ranges = self.used();
        let at = self.at();
        if ranges.iter().map(|g| g.area()).sum::<u64>() < 2 {
            self.commit(cx);
            return;
        }
        if ranges.iter().map(|g| g.area()).sum::<u64>() > 500_000 {
            return cx.toast(cx.tr("Select fewer cells.", "حدّد خلايا أقل."));
        }
        let i = self.i();
        let done = self.doc.attempt(|b| {
            for (r, c) in ranges.iter().flat_map(|g| g.cells()) {
                let t = if let Some(f) = text.strip_prefix('=') {
                    format!(
                        "={}",
                        crate::engine::parse::offset_text(
                            f,
                            r as i64 - at.r as i64,
                            c as i64 - at.c as i64
                        )
                    )
                } else {
                    text.clone()
                };
                b.put(i, r, c, &t)?;
            }
            Ok::<_, crate::engine::parse::SyntaxError>(())
        });
        match done {
            Ok(()) => {
                self.edit = None;
                self.refocus = true;
            }
            Err(e) => cx.toast(e.text(cx.ar)),
        }
    }
    /// Uses a clicked or reached cell as a reference in the open formula. Returns false when none fits here.
    pub fn point_at(&mut self, at: Cell, extend: bool) -> bool {
        let (i, id) = (self.i(), self.sheet().id);
        let block = self.sheet().block(at.r, at.c);
        let name = quote_sheet(&self.sheet().name);
        let Some(e) = &mut self.edit else {
            return false;
        };
        let (span, anchor) = match &e.point {
            Some(p) if e.text.caret == p.span.end && e.text.selection().is_empty() => (
                p.span.clone(),
                if extend && p.sheet == i { p.anchor } else { at },
            ),
            _ if can_point(&e.text.text, e.text.caret) => (e.text.caret..e.text.caret, at),
            _ => return false,
        };
        let g = if anchor == at {
            block
        } else {
            Range::between(anchor, at)
        };
        let g = if g == block { Range::from(at) } else { g };
        let s = if id == e.sheet {
            g.name()
        } else {
            format!("{name}!{}", g.name())
        };
        e.text.anchor = span.start;
        e.text.caret = span.end;
        e.text.insert(&s);
        e.point = Some(Pointing {
            span: span.start..span.start + s.len(),
            anchor,
            head: at,
            sheet: i,
        });
        true
    }
    pub fn edit_key(&mut self, ui: &mut Ui, ev: &Event, cx: &mut Cx) -> bool {
        let m = ui.mods();
        let names = self.suggestions();
        let rtl = self.sheet().rtl;
        let formulas = {
            let Some(e) = &mut self.edit else {
                return false;
            };
            if let Event::Key(k) = ev {
                if !names.is_empty() {
                    match *k {
                        key::UP | key::DOWN => {
                            let n = names.len();
                            e.pick = (e.pick + if *k == key::DOWN { 1 } else { n - 1 }) % n;
                            return true;
                        }
                        key::TAB => {
                            let w = names[e.pick.min(names.len() - 1)].0.clone();
                            self.accept(&w);
                            return true;
                        }
                        key::ESC => {
                            e.quiet = true;
                            return true;
                        }
                        _ => {}
                    }
                }
            }
            e.is_formula() || e.text.text == "="
        };
        if let Event::Key(k) = ev {
            match *k {
                key::ESC => {
                    self.cancel_edit();
                    return true;
                }
                key::ENTER if m.alt => {
                    if let Some(e) = &mut self.edit {
                        e.text.insert("\n");
                        e.typed = false;
                    }
                    return true;
                }
                key::ENTER if m.ctrl => {
                    self.commit_all(cx);
                    return true;
                }
                key::ENTER | key::TAB => {
                    if self.commit(cx) {
                        self.advance_from(*k == key::ENTER, m.shift);
                    }
                    return true;
                }
                key::F2 => {
                    if let Some(e) = &mut self.edit {
                        e.typed = !e.typed;
                    }
                    return true;
                }
                key::F4 => {
                    self.cycle_fixed();
                    return true;
                }
                key::LEFT | key::RIGHT | key::UP | key::DOWN if !m.alt => {
                    let end = if rtl { -1 } else { 1 };
                    let (dr, dc) = match *k {
                        key::LEFT => (0, -end),
                        key::RIGHT => (0, end),
                        key::UP => (-1, 0),
                        _ => (1, 0),
                    };
                    let from = self.edit.as_ref().and_then(|e| {
                        let live = e.point.as_ref().filter(|p| p.span.end == e.text.caret);
                        match live {
                            Some(p) => Some(p.head),
                            None if e.typed && can_point(&e.text.text, e.text.caret) => Some(e.at),
                            None => None,
                        }
                    });
                    if let Some(from) = from.filter(|_| formulas) {
                        let to = if m.ctrl {
                            self.jump(from, dr, dc)
                        } else {
                            self.step(from, dr, dc)
                        };
                        if self.point_at(to, m.shift) {
                            self.reveal(to);
                            return true;
                        }
                    }
                    if self.edit.as_ref().is_some_and(|e| e.typed && !formulas) {
                        if self.commit(cx) {
                            let to = self.step(self.at(), dr, dc);
                            self.go(to, false);
                        }
                        return true;
                    }
                }
                _ => {}
            }
        }
        let l = self.edit_layout(ui);
        let Some(e) = &mut self.edit else {
            return false;
        };
        let before = e.text.text.len();
        let used = edit_event(&mut e.text, ev, m, &l);
        if used {
            if !matches!(ev, Event::Compose(_)) {
                e.point = None;
            }
            if e.text.text.len() != before {
                e.quiet = false;
                e.pick = 0;
            }
        }
        used
    }
    /// Changes the reference at the caret between A1, $A$1, A$1 and $A1.
    fn cycle_fixed(&mut self) {
        let b = self.doc.book.clone();
        let Some(e) = &mut self.edit else { return };
        let at = e.text.caret;
        let Some((span, _, _)) = e
            .refs(&b)
            .into_iter()
            .find(|r| r.0.start <= at && at <= r.0.end)
        else {
            return;
        };
        let old = e.text.text[span.clone()].to_string();
        let (sheet, body) = old
            .rsplit_once('!')
            .map_or((String::new(), &*old), |(s, b)| (format!("{s}!"), b));
        let next: Vec<String> = body
            .split(':')
            .map(|p| {
                let bare = p.replace('$', "");
                let split = bare
                    .find(|c: char| c.is_ascii_digit())
                    .unwrap_or(bare.len());
                let (c, r) = bare.split_at(split);
                let row_fixed = !r.is_empty() && p.trim_start_matches('$').contains('$')
                    || (c.is_empty() && p.starts_with('$'));
                let (fc, fr) = match (p.starts_with('$') && !c.is_empty(), row_fixed) {
                    (false, false) => (true, true),
                    (true, true) => (false, true),
                    (false, true) => (true, false),
                    (true, false) => (false, false),
                };
                let mark = |on: bool, s: &str| {
                    if s.is_empty() {
                        String::new()
                    } else {
                        format!("{}{s}", if on { "$" } else { "" })
                    }
                };
                format!("{}{}", mark(fc, c), mark(fr, r))
            })
            .collect();
        let s = format!("{sheet}{}", next.join(":"));
        e.text.anchor = span.start;
        e.text.caret = span.end;
        e.text.insert(&s);
        e.point = None;
    }
    /// Functions, names and tables that start with the typed word: text, description and whether it is a function.
    fn suggestions(&self) -> Vec<(String, String, bool)> {
        let Some(e) = &self.edit else { return vec![] };
        let Some(w) = e.word() else { return vec![] };
        let w = e.text.text[w].to_uppercase();
        let b = self.book();
        let mut out: Vec<(String, String, bool)> = vec![];
        out.extend(
            b.names
                .values()
                .filter(|n| n.name.to_uppercase().starts_with(&w))
                .map(|n| (n.name.to_string(), n.text.to_string(), false)),
        );
        out.extend(
            b.tables
                .iter()
                .filter(|n| n.name.to_uppercase().starts_with(&w))
                .map(|n| (n.name.to_string(), n.range.name(), false)),
        );
        let mut f: Vec<&func::Doc> = func::docs()
            .iter()
            .filter(|d| d.name.starts_with(&w))
            .collect();
        f.sort_by_key(|d| (d.name.len() != w.len(), d.name));
        out.extend(
            f.into_iter()
                .map(|d| (d.name.to_string(), d.about(self.ar).to_string(), true)),
        );
        out.truncate(8);
        out
    }
    fn accept(&mut self, name: &str) {
        let Some(e) = &mut self.edit else { return };
        let Some(w) = e.word() else { return };
        let call = func::doc(name).is_some();
        e.text.anchor = w.start;
        e.text.caret = w.end;
        e.text.insert(&if call {
            format!("{name}(")
        } else {
            name.to_string()
        });
        e.pick = 0;
    }

    fn cell_style(&self) -> (text::Style, Align, bool) {
        let e = self.edit.as_ref();
        let (i, at) = e
            .and_then(|e| Some((self.book().by_id(e.sheet)?, e.at)))
            .unwrap_or((self.i(), self.at()));
        let s = &self.book().sheets[i];
        let st = self.book().style_at(s, at.r, at.c);
        let formula = e.is_some_and(|e| e.text.text.starts_with('='));
        let z = self.zoom();
        let ts = if formula {
            text::Style::ui(font_px(self.book(), &st).min(20.) * z, 400)
        } else {
            text::Style {
                underline: false,
                strike: false,
                ..text_style(self.book(), &st, z)
            }
        };
        let rtl = !formula && e.and_then(|e| first_strong(&e.text.text)).unwrap_or(s.rtl);
        (ts, if rtl { Align::Right } else { Align::Left }, rtl)
    }
    /// The layout of the text where the caret is: the box over the cell or the formula bar.
    fn edit_layout(&self, ui: &Ui) -> TextLayout {
        let Some(e) = &self.edit else {
            return TextLayout::plain("", &text::Style::ui(13., 400), &Para::default());
        };
        if e.bar {
            return e.layout(self.book(), &bar_style(), &self.bar_para(), &ui.t);
        }
        let (st, _, rtl) = self.cell_style();
        let w = self.box_size(ui).map_or(200., |r| r.w - 10.);
        e.layout(
            self.book(),
            &st,
            &Para {
                width: w,
                wrap: true,
                rtl,
                ..Default::default()
            },
            &ui.t,
        )
    }
    pub fn bar_para(&self) -> Para {
        let rtl = self
            .edit
            .as_ref()
            .and_then(|e| {
                if e.text.text.starts_with('=') {
                    Some(false)
                } else {
                    first_strong(&e.text.text)
                }
            })
            .unwrap_or(self.ar);
        Para {
            width: self.area.w.max(300.) - 190.,
            wrap: true,
            rtl,
            ..Default::default()
        }
    }
    /// The box over the cell grows with its text, towards the end of the sheet and then downwards.
    fn box_size(&self, ui: &Ui) -> Option<Rect> {
        let e = self.edit.as_ref()?;
        if e.sheet != self.sheet().id {
            return None;
        }
        let g = self.geo();
        let c = g.rect(self.sheet(), self.sheet().block(e.at.r, e.at.c));
        let (st, _, rtl) = self.cell_style();
        let one = e.layout(
            self.book(),
            &st,
            &Para {
                rtl,
                ..Default::default()
            },
            &ui.t,
        );
        let cells = g.cells();
        let room = if g.rtl {
            c.right() - cells.x
        } else {
            cells.right() - c.x
        };
        let w = (one.width + 24.).max(c.w).min(room.max(c.w)).max(40.);
        Some(rect(if g.rtl { c.right() - w } else { c.x }, c.y, w, c.h))
    }
    pub fn edit_rect(&self, ui: &Ui) -> Option<Rect> {
        let r = self.box_size(ui)?;
        let e = self.edit.as_ref()?;
        let (st, _, rtl) = self.cell_style();
        let l = e.layout(
            self.book(),
            &st,
            &Para {
                width: r.w - 10.,
                wrap: true,
                rtl,
                ..Default::default()
            },
            &ui.t,
        );
        Some(rect(r.x, r.y, r.w, r.h.max(l.height + 6.)))
    }
    pub fn press_text(&mut self, ui: &mut Ui, r: Rect, clicks: u8) {
        let mut l = self.edit_layout(ui);
        let p = ui.pos();
        let Some(e) = &mut self.edit else { return };
        if e.bar {
            e.bar = false;
            l = self.edit_layout(ui);
        }
        let shift = ui.mods().shift;
        let Some(e) = &mut self.edit else { return };
        e.typed = false;
        e.point = None;
        let at = l
            .hit(pt(p.x - r.x - 5., p.y - r.y - 3.))
            .min(e.text.text.len());
        pick_text(&mut e.text, at, clicks, shift);
        self.drag = Drag::Text;
    }
    pub fn drag_text(&mut self, ui: &mut Ui) {
        let Some(r) = self.edit_rect(ui) else { return };
        let l = self.edit_layout(ui);
        let p = ui.pos();
        if let Some(e) = &mut self.edit {
            e.text.move_to(
                l.hit(pt(p.x - r.x - 5., p.y - r.y - 3.))
                    .min(e.text.text.len()),
                true,
            );
        }
    }
    pub fn cell_box(&mut self, ui: &mut Ui, _id: Id) {
        let Some(r) = self.edit_rect(ui) else { return };
        let (st, _, rtl) = self.cell_style();
        let Some(e) = &self.edit else { return };
        let (p, t) = (ui.p, ui.t);
        let s = self.sheet();
        let style = self.book().style_at(s, e.at.r, e.at.c);
        let paper = if t.dark { t.desk } else { Color::WHITE };
        let back = style.fill.map_or(paper, to_color);
        let ink = match (style.color, style.fill) {
            _ if e.text.text.starts_with('=') && style.fill.is_none() => t.ink,
            (Some(c), Some(_)) => to_color(c),
            (_, Some(_)) => {
                if back.luminance() > 0.35 {
                    rgb(0x17262E)
                } else {
                    Color::WHITE
                }
            }
            _ => t.ink,
        };
        p.push_clip(self.area);
        p.shadow(r, 3., 8., Color::BLACK.alpha(0.18));
        p.fill(r, back);
        let l = e.layout(
            self.book(),
            &st,
            &Para {
                width: r.w - 10.,
                wrap: true,
                rtl,
                ..Default::default()
            },
            &t,
        );
        let at = pt(r.x + 5., r.y + 3.);
        text_with_caret(ui, &l, &e.text, at, ink, !e.bar);
        p.stroke(r.inset(-0.5, -0.5), t.accent, 2.);
        p.pop_clip();
        if !e.bar {
            self.assist(ui, r);
        }
    }
    /// The list of suggestions or the help for the function being typed.
    pub fn assist(&mut self, ui: &mut Ui, under: Rect) {
        let names = self.suggestions();
        let (t, size, ar) = (ui.t, ui.size, ui.ar);
        let place = |w: f32, h: f32| {
            let x =
                if ar { under.right() - w } else { under.x }.clamp(4., (size.w - w - 4.).max(4.));
            let y = if under.bottom() + h + 8. > size.bottom() {
                under.y - h - 4.
            } else {
                under.bottom() + 4.
            };
            rect(x, y, w, h)
        };
        if !names.is_empty() {
            let r = place(380., names.len() as f32 * 30. + 8.);
            let pick = self
                .edit
                .as_ref()
                .map_or(0, |e| e.pick.min(names.len() - 1));
            let chosen = ui.float(6, r, |ui| {
                ui.p.shadow(r, 8., 14., Color::BLACK.alpha(0.2));
                ui.p.round(r, 8., t.raised);
                ui.p.round_stroke(r, 8., t.line, 1.);
                let mut out = None;
                for (k, (n, about, call)) in names.iter().enumerate() {
                    let q = rect(r.x + 4., r.y + 4. + k as f32 * 30., r.w - 8., 30.);
                    // The press must not take the keyboard away from the cell.
                    let over = ui.over(q);
                    if k == pick || over {
                        ui.p.round(q, 5., if k == pick { t.accent_soft } else { t.paper2 });
                    }
                    if over {
                        ui.cursor(Cursor::Hand);
                        if matches!(
                            ui.ev,
                            Event::Down {
                                button: Button::Left,
                                ..
                            }
                        ) {
                            ui.ev = Event::None;
                            out = Some(n.clone());
                        }
                    }
                    let (i, rest) = q.start(28., ui.ar);
                    ui.p.icon(if *call { "fx" } else { "tag" }, i, 14., t.accent);
                    let w = ui.measure(n, 13., 600) + 10.;
                    let (a, b) = rest.start(w, ui.ar);
                    ui.label(a, n, 13., 600, t.ink, Align::Start);
                    ui.label(b.inset(4., 0.), about, 12., 400, t.ink3, Align::Start);
                }
                out
            });
            if let Some(n) = chosen {
                self.accept(&n);
                ui.again();
            }
            return;
        }
        let Some((name, arg)) = self
            .edit
            .as_ref()
            .filter(|e| e.is_formula() && self.drag == Drag::None)
            .and_then(Edit::call)
        else {
            return;
        };
        let Some(d) = func::doc(&name) else { return };
        // The signature reads left to right, with the current argument in bold.
        let (head, args) = d.signature.split_once('(').unwrap_or((d.signature, ")"));
        let list: Vec<&str> = args.trim_end_matches(')').split(", ").collect();
        let bold = arg.min(list.len() - 1);
        let mut text = format!("{head}(");
        let plain = text::Style::ui(13., 400);
        let mut runs = vec![(
            text.len(),
            text::Style {
                weight: 600,
                ..plain.clone()
            },
        )];
        for (k, a) in list.iter().enumerate() {
            let sep = if k + 1 < list.len() { ", " } else { ")" };
            text.push_str(a);
            text.push_str(sep);
            runs.push((
                a.len(),
                if k == bold {
                    text::Style {
                        weight: 700,
                        color: Some(t.accent),
                        ..plain.clone()
                    }
                } else {
                    plain.clone()
                },
            ));
            runs.push((sep.len(), plain.clone()));
        }
        let w = 400_f32.min(size.w - 16.);
        let sig = TextLayout::new(
            &text,
            &runs,
            &Para {
                width: w - 24.,
                wrap: true,
                ..Default::default()
            },
        );
        let about = ui.layout(
            d.about(ui.ar),
            &text::Style::ui(12.5, 400),
            &Para {
                width: w - 24.,
                wrap: true,
                rtl: ui.ar,
                ..Default::default()
            },
        );
        let r = place(w, sig.height + about.height + 22.);
        ui.float(6, r, |ui| {
            ui.p.shadow(r, 8., 14., Color::BLACK.alpha(0.2));
            ui.p.round(r, 8., t.raised);
            ui.p.round_stroke(r, 8., t.line, 1.);
            ui.p.text(&sig, pt(r.x + 12., r.y + 8.), t.ink);
            ui.p.text(&about, pt(r.x + 12., r.y + 12. + sig.height), t.ink2);
        });
    }
    /// The formula bar: where the active cell is, and what it holds.
    pub fn formula_bar(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let (p, t) = (ui.p, ui.t);
        p.fill(rect(r.x, r.bottom() - p.px(), r.w, p.px()), t.line);
        let top = rect(r.x + 8., r.y + 4., r.w - 16., 30.);
        let (name, rest) = top.start(108., ui.ar);
        self.name_field(ui, name, cx);
        let (fx, rest) = rest.start(36., ui.ar);
        let tip = ui.tr("Insert function", "إدراج دالة").to_string();
        if ui
            .icon_button("fx", fx.inset(2., 0.), "fx", &tip, false, true)
            .clicked
        {
            self.run("insertFunction", "", cx);
        }
        let (more, field) = rest.end(32., ui.ar);
        let tip = if self.bar_tall {
            ui.tr("Smaller formula bar", "شريط صيغة أصغر")
        } else {
            ui.tr("Larger formula bar", "شريط صيغة أكبر")
        }
        .to_string();
        if ui
            .icon_button(
                "taller",
                more,
                if self.bar_tall { "chevU" } else { "chevD" },
                &tip,
                false,
                true,
            )
            .clicked
        {
            self.bar_tall = !self.bar_tall;
        }
        let field = rect(field.x, field.y, field.w, r.bottom() - field.y - 4.);
        let id = ui.id("formula");
        let label = ui.tr("Formula", "الصيغة").to_string();
        let shown = self
            .edit
            .as_ref()
            .map(|e| e.text.text.clone())
            .unwrap_or_else(|| {
                let at = self.at();
                let at = self.sheet().spill_owner(at.r, at.c).unwrap_or(at);
                edit_text(self.book(), self.i(), at.r, at.c)
            });
        let ev = ui.canvas(id, field, &label, Some(shown.clone()));
        let body = field.inset(8., 0.);
        let formula = shown.starts_with('=');
        let rtl = !formula && first_strong(&shown).unwrap_or(ui.ar);
        let para = Para {
            width: body.w,
            wrap: self.bar_tall,
            rtl,
            ..Default::default()
        };
        let tall = self.bar_tall;
        let y = move |h: f32| {
            if tall {
                field.y + 5.
            } else {
                field.y + ((field.h - h) / 2.).max(2.)
            }
        };
        match ev {
            Event::Down {
                button: Button::Left,
                clicks,
                ..
            } => {
                if self.edit.is_none() {
                    self.begin(None, false);
                    self.refocus = false;
                }
                let shift = ui.mods().shift;
                if let Some(e) = &mut self.edit {
                    e.bar = true;
                    e.typed = false;
                    e.point = None;
                    let l = e.layout(&self.doc.book, &bar_style(), &para, &t);
                    let q = ui.mem.pos;
                    let at = l
                        .hit(pt(q.x - body.x, q.y - y(l.height)))
                        .min(e.text.text.len());
                    pick_text(&mut e.text, at, clicks, shift);
                }
            }
            Event::Move => {
                ui.cursor(Cursor::Text);
                if ui.is_active(id) {
                    if let Some(e) = &mut self.edit {
                        let l = e.layout(&self.doc.book, &bar_style(), &para, &t);
                        let q = ui.mem.pos;
                        e.text.move_to(
                            l.hit(pt(q.x - body.x, q.y - y(l.height)))
                                .min(e.text.text.len()),
                            true,
                        );
                    }
                }
            }
            Event::Key(_) | Event::Text(_) | Event::Compose(_) => {
                if self.edit.is_none() {
                    self.begin(None, false);
                    self.refocus = false;
                    if let Some(e) = &mut self.edit {
                        e.bar = true;
                    }
                }
                if !self.edit_key(ui, &ev, cx) {
                    ui.give_back(ev);
                }
            }
            _ => {}
        }
        let on = self.edit.as_ref().is_some_and(|e| e.bar) && ui.focused(id);
        p.round(field, 6., t.raised);
        p.round_stroke(
            field,
            6.,
            if on { t.accent } else { t.line_strong },
            if on { 1.5 } else { 1. },
        );
        p.push_clip(field.inset(2., 1.));
        match &self.edit {
            Some(e) => {
                let l = e.layout(&self.doc.book, &bar_style(), &para, &t);
                let at = pt(
                    body.x
                        + if !self.bar_tall && l.width > body.w {
                            body.w - l.width
                        } else {
                            0.
                        } * 0.,
                    y(l.height),
                );
                text_with_caret(ui, &l, &e.text, at, t.ink, e.bar);
            }
            None => {
                let l = ui.layout(&shown, &bar_style(), &para);
                p.text(&l, pt(body.x, y(l.height)), t.ink);
            }
        }
        p.pop_clip();
        if self.edit.as_ref().is_some_and(|e| e.bar) {
            self.assist(ui, field);
        }
    }
    fn name_field(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let id = ui.id("name-box");
        let sel = self.sel();
        let g = sel.last();
        let b = self.book();
        let own = quote_sheet(&self.sheet().name);
        let full = format!("{own}!{}", g.abs_name());
        let text = match b.names.values().find(|n| *n.text == *full) {
            Some(n) => n.name.to_string(),
            None if g.is_cell() || g == self.sheet().block(g.r1, g.c1) => {
                cell_name(sel.at.r, sel.at.c)
            }
            None => g.name(),
        };
        let (drop, body) = r.end(26., ui.ar);
        let focused = ui.focused(id);
        if !focused {
            self.name_box = None;
        }
        let mut e = self.name_box.take().unwrap_or_else(|| TextEdit::all(text));
        let label = ui.tr("Cell or name", "الخلية أو الاسم").to_string();
        ui.p.round(r, 6., ui.t.raised);
        ui.p.round_stroke(
            r,
            6.,
            if focused {
                ui.t.accent
            } else {
                ui.t.line_strong
            },
            1.,
        );
        ui.field(id, body, &label, "", &mut e, false);
        if ui.focused(id) {
            if ui.pressed(key::ENTER, Mods::default()) {
                self.go_to(&e.text, cx);
                self.refocus = true;
                return;
            }
            if ui.pressed(key::ESC, Mods::default()) {
                self.refocus = true;
                return;
            }
            self.name_box = Some(e);
        }
        let tip = ui.tr("Named ranges", "النطاقات المسماة").to_string();
        if ui
            .icon_button("names", drop.inset(1., 3.), "chevD", &tip, false, true)
            .clicked
        {
            self.menu = Some(Menu::Names);
            let id = ui.id("grid-menu");
            ui.open_popup(id, r);
        }
    }
    /// Goes to a typed cell, range or name. A new word names the selection.
    pub fn go_to(&mut self, text: &str, cx: &mut Cx) -> bool {
        let text = text.trim().trim_start_matches('=');
        let i = self.i();
        let text = latin_digits(text);
        if let Some((s, g)) = crate::engine::link::areas(self.book(), i, &text)
            .first()
            .copied()
        {
            if self.book().sheets[s].hidden {
                self.change(|b, _| b.sheet_mut(s).hidden = false);
            }
            self.go_sheet(s);
            self.select_range(g);
            self.reveal(g.start());
            return true;
        }
        let full = format!(
            "{}!{}",
            quote_sheet(&self.sheet().name),
            self.sel().last().abs_name()
        );
        let fine = text
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
            && text.chars().all(is_word);
        if fine && self.change(|b, _| b.set_name(&text, &full, None)) {
            cx.toast(if cx.ar {
                format!("سُمّي النطاق «{text}»")
            } else {
                format!("Named the range “{text}”")
            });
            return true;
        }
        cx.toast(cx.tr(
            "There is no such cell or name.",
            "لا توجد خلية أو اسم بهذا الشكل.",
        ));
        false
    }
}
fn bar_style() -> text::Style {
    text::Style::ui(13.5, 400)
}
/// Adds the closing brackets a person left out.
fn close_brackets(t: &str) -> String {
    let (mut open, mut quoted) = (0i32, false);
    for c in t.chars() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => open += 1,
            ')' if !quoted => open -= 1,
            _ => {}
        }
    }
    if quoted
        || open <= 0
        || t.trim_end()
            .ends_with(['(', ',', '+', '-', '*', '/', '&', '='])
    {
        t.into()
    } else {
        format!("{t}{}", ")".repeat(open as usize))
    }
}
fn pick_text(e: &mut TextEdit, at: usize, clicks: u8, shift: bool) {
    match clicks {
        1 => e.move_to(at, shift),
        2 => {
            let w = warraq_ui::edit::word_at(&e.text, at);
            (e.anchor, e.caret) = (w.start, w.end);
        }
        _ => e.select_all(),
    }
}
pub fn text_with_caret(
    ui: &mut Ui,
    l: &TextLayout,
    e: &TextEdit,
    at: Point,
    ink: Color,
    live: bool,
) {
    let p = ui.p;
    if live && e.compose.is_empty() {
        for r in l.range_rects(e.selection()) {
            p.fill(
                rect(at.x + r.x, at.y + r.y, r.w.max(3.), r.h),
                ui.t.accent.alpha(0.25),
            );
        }
    }
    p.text(l, at, ink);
    if live {
        let c = l.caret(e.caret + e.compose.len());
        let c = rect(at.x + c.x, at.y + c.y, 1.5, c.h);
        p.fill(c, ink);
        ui.mem.ime = Some(c);
    }
}
