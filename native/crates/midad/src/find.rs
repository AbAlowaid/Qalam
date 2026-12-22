//! Find and replace. Arabic letters match with or without diacritics, hamza forms and tatweel.
use crate::{editor::Midad, model::*, ops};
use std::ops::Range;
use warraq_ui::{edit::*, editor::Cx, text::Align, theme::*, ui::*};
pub struct Find {
    pub q: TextEdit,
    pub to: TextEdit,
    pub replace: bool,
    pub case: bool,
    pub word: bool,
    pub exact: bool,
    pub hits: Vec<(Story, Path, Range<usize>)>,
    pub now: usize,
    key: Option<(u64, String, [bool; 3])>,
    pub focus: bool,
}
impl Find {
    pub fn new(text: &str, replace: bool) -> Find {
        Find {
            q: TextEdit::all(text),
            to: TextEdit::new(""),
            replace,
            case: false,
            word: false,
            exact: false,
            hits: vec![],
            now: 0,
            key: None,
            focus: true,
        }
    }
}
/// Folded characters, each with the byte range it came from.
fn fold(s: &str, case: bool, exact: bool, out: &mut Vec<(char, usize, usize)>) {
    out.clear();
    for (i, c) in s.char_indices() {
        let e = i + c.len_utf8();
        if !exact {
            let c = match c {
                '\u{64b}'..='\u{65f}'
                | '\u{670}'
                | '\u{640}'
                | '\u{6d6}'..='\u{6ed}'
                | '\u{200b}'..='\u{200f}'
                | '\u{ad}'
                | OBJ => {
                    // Ignored marks belong to the letter before them.
                    if let Some(l) = out.last_mut().filter(|_| c != OBJ) {
                        l.2 = e
                    }
                    continue;
                }
                'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
                'ى' => 'ي',
                'ة' => 'ه',
                'ؤ' => 'و',
                'ئ' => 'ي',
                '٠'..='٩' => (b'0' + (c as u32 - 0x660) as u8) as char,
                '\u{a0}' | LINE_BREAK => ' ',
                c => c,
            };
            push(c, i, e, case, out)
        } else {
            push(c, i, e, case, out)
        }
    }
}
fn push(c: char, i: usize, e: usize, case: bool, out: &mut Vec<(char, usize, usize)>) {
    if case {
        out.push((c, i, e))
    } else {
        for l in c.to_lowercase() {
            out.push((l, i, e))
        }
    }
}
pub fn matches(text: &str, q: &str, case: bool, word: bool, exact: bool) -> Vec<Range<usize>> {
    let (mut t, mut k) = (vec![], vec![]);
    fold(q, case, exact, &mut k);
    let mut v = vec![];
    if k.is_empty() {
        return v;
    }
    fold(text, case, exact, &mut t);
    let mut i = 0;
    while i + k.len() <= t.len() {
        if t[i..i + k.len()].iter().zip(&k).all(|(a, b)| a.0 == b.0) {
            let r = t[i].1..t[i + k.len() - 1].2;
            let edge = !word
                || (!text[..r.start].ends_with(char::is_alphanumeric)
                    && !text[r.end..].starts_with(char::is_alphanumeric));
            if edge {
                v.push(r);
                i += k.len();
                continue;
            }
        }
        i += 1
    }
    v
}
impl Midad {
    pub fn open_find(&mut self, replace: bool) {
        let (a, b) = self.sel();
        let text = if a.path == b.path {
            self.para_at(&a.path)
                .and_then(|p| p.text.get(a.byte..b.byte))
                .filter(|t| t.len() < 200 && !t.contains(OBJ))
                .unwrap_or("")
                .to_owned()
        } else {
            String::new()
        };
        match &mut self.find {
            Some(f) => {
                f.replace |= replace;
                f.focus = true;
                if !text.is_empty() {
                    f.q = TextEdit::all(text)
                } else {
                    f.q.select_all()
                }
            }
            None => self.find = Some(Find::new(&text, replace)),
        }
    }
    pub fn search(&mut self) {
        let Some(f) = &mut self.find else { return };
        let key = (self.rev, f.q.text.clone(), [f.case, f.word, f.exact]);
        if f.key.as_ref() == Some(&key) {
            return;
        }
        let moved = f.key.as_ref().is_some_and(|k| k.0 == key.0);
        f.hits.clear();
        let (q, case, word, exact) = (f.q.text.clone(), f.case, f.word, f.exact);
        let hits = &mut f.hits;
        let mut walk = |s: Story, b: &[Block]| {
            each_para(b, &mut vec![], &mut |path, p| {
                if hits.len() < 20000 {
                    hits.extend(
                        matches(&p.text, &q, case, word, exact)
                            .into_iter()
                            .map(|r| (s, path.clone(), r)),
                    )
                }
            })
        };
        walk(Story::Body, &self.doc.body);
        for n in self.doc.notes.iter() {
            walk(Story::Note(n.id), &n.blocks)
        }
        let first = f.key.is_none();
        f.key = Some(key);
        // Typing in the box moves to the next match from the caret.
        if (moved || first) && !f.hits.is_empty() {
            let (story, a) = (self.story, self.anchor.clone().min(self.head.clone()));
            let i = f
                .hits
                .iter()
                .position(|h| h.0 == story && (&h.1, h.2.start) >= (&a.path, a.byte))
                .unwrap_or(0);
            self.show_hit(i)
        }
    }
    pub fn show_hit(&mut self, i: usize) {
        let Some(f) = &mut self.find else { return };
        let Some((s, path, r)) = f.hits.get(i).cloned() else {
            return;
        };
        f.now = i;
        self.story = s;
        let at = |byte| At {
            path: path.clone(),
            byte,
        };
        self.go(at(r.start), false);
        self.go(at(r.end), true)
    }
    pub fn next_hit(&mut self, fwd: bool) {
        self.search();
        let Some(f) = &self.find else { return };
        let n = f.hits.len();
        if n == 0 {
            return;
        }
        let (a, b) = self.sel();
        let on = |h: &(Story, Path, Range<usize>)| {
            h.0 == self.story && h.1 == a.path && h.2.start == a.byte && h.2.end == b.byte
        };
        let i = match (f.hits.iter().position(on), fwd) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, _) => {
                let i = f
                    .hits
                    .iter()
                    .position(|h| h.0 == self.story && (&h.1, h.2.start) >= (&a.path, a.byte));
                match (i, fwd) {
                    (Some(i), true) => i,
                    (Some(i), false) => (i + n - 1) % n,
                    (None, true) => 0,
                    (None, false) => n - 1,
                }
            }
        };
        self.show_hit(i)
    }
    /// Replaces the selected match, or all of them, as one step.
    pub fn replace_hits(&mut self, all: bool, cx: &mut Cx) {
        self.search();
        let Some(f) = &self.find else { return };
        let to = f.to.text.clone();
        let (a, b) = self.sel();
        let hits: Vec<_> = f
            .hits
            .iter()
            .filter(|h| {
                all || (h.0 == self.story
                    && h.1 == a.path
                    && h.2.start == a.byte
                    && h.2.end == b.byte)
            })
            .cloned()
            .collect();
        if hits.is_empty() {
            return self.next_hit(true);
        }
        let n = hits.len();
        self.edit(0, |e| {
            // From the end, so earlier ranges stay valid.
            for (s, path, r) in hits.iter().rev() {
                if let Some(p) = para_mut(e.doc.story_mut(*s), path) {
                    let mut st = p.style_at(next_char(&p.text, r.start)).clone();
                    if p.text[r.start..].starts_with(OBJ) {
                        st = ops::clean(&st)
                    }
                    p.delete(r.clone());
                    p.insert(r.start, &to, &st);
                    e.story = *s;
                    e.head = At {
                        path: path.clone(),
                        byte: r.start + to.len(),
                    };
                    e.anchor = e.head.clone()
                }
            }
        });
        if all {
            let s = if cx.ar {
                format!("استُبدل {} من المطابقات.", digits(n, true))
            } else if n == 1 {
                "Replaced 1 match.".into()
            } else {
                format!("Replaced {n} matches.")
            };
            cx.toast(s)
        } else {
            self.next_hit(true)
        }
    }
    pub const FIND_H: f32 = 44.;
    pub fn find_bar(&mut self, ui: &mut Ui, r: Rect, cx: &mut Cx) {
        let Some(mut f) = self.find.take() else {
            return;
        };
        let ar = ui.ar;
        ui.p.fill(r, ui.t.paper);
        ui.p.fill(rect(r.x, r.bottom() - 1., r.w, 1.), ui.t.line);
        let l = |en: &'static str, a: &'static str| if ar { a } else { en };
        let mut rest = r.inset(12., 6.);
        if f.replace {
            rest.h = 32.
        }
        let mut row = rest;
        let mut take = |w: f32| {
            let (a, b) = row.start(w, ar);
            row = b.start(6., ar).1;
            a
        };
        let field = ((r.w - 360.) * if f.replace { 0.36 } else { 0.6 }).clamp(90., 300.);
        let q = take(field);
        if f.focus {
            let id = ui.id("find-q");
            ui.focus(id);
            f.focus = false
        }
        let ask = l("Find in document", "ابحث في المستند");
        let (enter, esc) = (
            matches!(ui.ev, Event::Key(key::ENTER)),
            matches!(ui.ev, Event::Key(key::ESC)),
        );
        let back = ui.mods().shift;
        let (on_q, on_to) = (ui.box_focused("find-q"), ui.box_focused("find-to"));
        ui.text_box("find-q", q, ask, ask, &mut f.q);
        let mut act = 0;
        if enter && on_q {
            act = if back { 2 } else { 1 }
        }
        let sq = |r: Rect| rect(r.x, r.y + 2., 28., 28.);
        let has = !f.hits.is_empty();
        let count = if f.q.text.is_empty() {
            String::new()
        } else if has {
            digits(format!("{} / {}", f.now + 1, f.hits.len()), ar)
        } else {
            l("No matches", "لا توجد نتائج").to_owned()
        };
        ui.label(take(74.), &count, 12., 400, ui.t.ink2, Align::Center);
        if ui
            .icon_button(
                "find-prev",
                sq(take(28.)),
                "chevU",
                l("Previous match", "المطابقة السابقة"),
                false,
                has,
            )
            .clicked
        {
            act = 2
        }
        if ui
            .icon_button(
                "find-next",
                sq(take(28.)),
                "chevD",
                l("Next match", "المطابقة التالية"),
                false,
                has,
            )
            .clicked
        {
            act = 1
        }
        if f.replace {
            let with = l("Replace with", "استبدل بـ");
            ui.text_box("find-to", take(field), with, with, &mut f.to);
            if enter && on_to {
                act = 3
            }
            let (one, all) = (l("Replace", "استبدال"), l("All", "الكل"));
            let w = ui.button_width(one, "");
            if ui.button(take(w), one, "", false, has) {
                act = 3
            }
            let w = ui.button_width(all, "");
            if ui.button(take(w), all, "", false, has) {
                act = 4
            }
        }
        for (id, icon, tip, on) in [
            (
                "find-case",
                "caseIcon",
                l("Match case", "مطابقة حالة الأحرف"),
                &mut f.case,
            ),
            (
                "find-word",
                "textT",
                l("Whole words", "كلمات كاملة"),
                &mut f.word,
            ),
            (
                "find-exact",
                "lang",
                l(
                    "Match Arabic diacritics and letter forms",
                    "مطابقة التشكيل وأشكال الحروف",
                ),
                &mut f.exact,
            ),
        ] {
            let b = take(28.);
            if r.w > 560. && ui.icon_button(id, sq(b), icon, tip, *on, true).clicked {
                *on = !*on
            }
        }
        let c = rest.end(28., ar).0;
        let shut = ui
            .icon_button(
                "find-close",
                sq(c),
                "close",
                l("Close", "إغلاق"),
                false,
                true,
            )
            .clicked
            || (esc && (on_q || on_to));
        if shut {
            self.focus = true;
            return;
        }
        self.find = Some(f);
        match act {
            1 => self.next_hit(true),
            2 => self.next_hit(false),
            3 => self.replace_hits(false, cx),
            4 => self.replace_hits(true, cx),
            _ => self.search(),
        }
    }
}
/// Marks for the paragraph, the current match stronger.
pub fn marks(f: &Find, s: Story, path: &Path) -> Vec<(Range<usize>, Color)> {
    // Matches are in document order within a story.
    let a = f
        .hits
        .partition_point(|h| (rank(h.0), &h.1) < (rank(s), path));
    f.hits[a..]
        .iter()
        .enumerate()
        .take_while(|(_, h)| h.0 == s && h.1 == *path)
        .map(|(i, h)| {
            let on = a + i == f.now;
            (h.2.clone(), rgb(if on { 0xffb74d } else { 0xffe9a8 }))
        })
        .collect()
}
fn rank(s: Story) -> i64 {
    match s {
        Story::Body => i64::MIN,
        Story::Note(n) => n,
        Story::Hf(_) => i64::MAX,
    }
}
#[test]
fn arabic_folding() {
    let m = |t: &str, q: &str| {
        matches(t, q, false, false, false)
            .into_iter()
            .map(|r| t[r].to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(m("كَتَبَ الكاتب", "كتب"), ["كَتَبَ"]);
    assert_eq!(m("إلى الأمام", "الي"), ["إلى"]);
    assert_eq!(m("Word WORD", "word"), ["Word", "WORD"]);
    assert_eq!(
        matches("Word word", "word", true, true, true).first(),
        Some(&(5..9))
    );
    assert!(matches("words", "word", false, true, false).is_empty());
    assert!(matches("abc", "ًٌ", false, false, false).is_empty());
}
