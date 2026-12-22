//! Text editing without any drawing: boundaries, a plain editor with its own undo, and styled paragraphs.
use crate::text::Style;
use std::ops::Range;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

pub fn next_char(s: &str, at: usize) -> usize {
    GraphemeCursor::new(at.min(s.len()), s.len(), true)
        .next_boundary(s, 0)
        .ok()
        .flatten()
        .unwrap_or(s.len())
}
pub fn prev_char(s: &str, at: usize) -> usize {
    GraphemeCursor::new(at.min(s.len()), s.len(), true)
        .prev_boundary(s, 0)
        .ok()
        .flatten()
        .unwrap_or(0)
}
/// Start of the next word, or the end of the text.
pub fn next_word(s: &str, at: usize) -> usize {
    let mut space = false;
    for (i, w) in s[at..].split_word_bound_indices() {
        let blank = w.trim().is_empty();
        if space && !blank {
            return at + i;
        }
        space |= blank;
    }
    s.len()
}
pub fn prev_word(s: &str, at: usize) -> usize {
    s[..at]
        .split_word_bound_indices()
        .rev()
        .find(|(_, w)| !w.trim().is_empty())
        .map_or(0, |(i, _)| i)
}
/// The word, space run or symbol at a position.
pub fn word_at(s: &str, at: usize) -> Range<usize> {
    s.split_word_bound_indices()
        .map(|(i, w)| i..i + w.len())
        .find(|r| at < r.end)
        .or_else(|| {
            s.split_word_bound_indices()
                .next_back()
                .map(|(i, w)| i..i + w.len())
        })
        .unwrap_or(0..0)
}
pub fn word_count(s: &str) -> usize {
    s.unicode_words().count()
}
/// Plain text with a selection, composition text and undo.
#[derive(Clone, Debug, Default)]
pub struct TextEdit {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    /// Uncommitted IME text shown at the caret.
    pub compose: String,
    pub multiline: bool,
    undo: Vec<(String, usize, usize)>,
    redo: Vec<(String, usize, usize)>,
    typing: bool,
}
impl TextEdit {
    pub fn new(text: impl Into<String>) -> TextEdit {
        let text = text.into();
        TextEdit {
            caret: text.len(),
            anchor: text.len(),
            text,
            ..Default::default()
        }
    }
    pub fn multi(text: impl Into<String>) -> TextEdit {
        TextEdit {
            multiline: true,
            ..Self::new(text)
        }
    }
    /// Everything selected, for quick replacement.
    pub fn all(text: impl Into<String>) -> TextEdit {
        TextEdit {
            anchor: 0,
            ..Self::new(text)
        }
    }
    /// Replaces the value from outside. Keeps undo only when unchanged.
    pub fn set(&mut self, text: &str) {
        if self.text != text {
            *self = TextEdit {
                multiline: self.multiline,
                ..Self::new(text)
            }
        }
    }
    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }
    pub fn move_to(&mut self, at: usize, extend: bool) {
        self.caret = at.min(self.text.len());
        if !extend {
            self.anchor = self.caret
        }
        self.typing = false;
    }
    fn checkpoint(&mut self, typing: bool) {
        if !(typing && self.typing) {
            self.undo.push((self.text.clone(), self.caret, self.anchor));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.typing = typing;
    }
    pub fn insert(&mut self, s: &str) {
        let s: String = if self.multiline {
            s.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            s.chars()
                .map(|c| {
                    if matches!(c, '\r' | '\n' | '\t') {
                        ' '
                    } else {
                        c
                    }
                })
                .collect()
        };
        let r = self.selection();
        self.checkpoint(r.is_empty() && s.chars().count() == 1 && !s.trim().is_empty());
        self.text.replace_range(r.clone(), &s);
        self.caret = r.start + s.len();
        self.anchor = self.caret;
    }
    pub fn delete(&mut self, r: Range<usize>) {
        if !r.is_empty() {
            self.checkpoint(false);
            self.caret = r.start;
            self.anchor = r.start;
            self.text.replace_range(r, "");
        }
    }
    pub fn backspace(&mut self, word: bool) {
        let mut r = self.selection();
        if r.is_empty() {
            r.start = if word {
                prev_word(&self.text, r.start)
            } else {
                // One code point, so Arabic marks can be removed separately.
                self.text[..r.start]
                    .char_indices()
                    .next_back()
                    .map_or(0, |c| c.0)
            }
        }
        self.delete(r)
    }
    pub fn delete_forward(&mut self, word: bool) {
        let mut r = self.selection();
        if r.is_empty() {
            r.end = if word {
                next_word(&self.text, r.end)
            } else {
                next_char(&self.text, r.end)
            }
        }
        self.delete(r)
    }
    pub fn undo(&mut self) -> bool {
        self.swap(true)
    }
    pub fn redo(&mut self) -> bool {
        self.swap(false)
    }
    fn swap(&mut self, back: bool) -> bool {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(s) = from.pop() else { return false };
        to.push((
            std::mem::replace(&mut self.text, s.0),
            self.caret,
            self.anchor,
        ));
        (self.caret, self.anchor) = (s.1, s.2);
        self.typing = false;
        true
    }
}
/// A paragraph of styled runs. `F` carries whatever paragraph formatting an editor needs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RichPara<F> {
    pub text: String,
    /// (byte length, style) in order. Never empty: an empty paragraph keeps one zero-length run.
    pub runs: Vec<(usize, Style)>,
    pub fmt: F,
}
impl<F: Clone> RichPara<F> {
    pub fn new(text: &str, style: Style, fmt: F) -> Self {
        RichPara {
            text: text.into(),
            runs: vec![(text.len(), style)],
            fmt,
        }
    }
    pub fn len(&self) -> usize {
        self.text.len()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    /// Adds a run at the end while building.
    pub fn push(&mut self, text: &str, style: Style) {
        if self.text.is_empty() {
            self.runs.clear()
        }
        self.text.push_str(text);
        self.runs.push((text.len(), style));
        self.tidy()
    }
    fn tidy(&mut self) {
        let last = self.runs.last().map(|r| r.1.clone());
        self.runs.retain(|r| r.0 > 0);
        self.runs.dedup_by(|b, a| {
            let same = a.1 == b.1;
            if same {
                a.0 += b.0
            }
            same
        });
        if self.runs.is_empty() {
            self.runs.push((0, last.unwrap_or_default()))
        }
    }
    /// Ensures a run boundary at `at` and returns the index of the run starting there.
    fn cut(&mut self, at: usize) -> usize {
        let mut p = 0;
        for i in 0..self.runs.len() {
            if at == p {
                return i;
            }
            let n = self.runs[i].0;
            if at < p + n {
                let s = self.runs[i].1.clone();
                self.runs[i].0 = at - p;
                self.runs.insert(i + 1, (p + n - at, s));
                return i + 1;
            }
            p += n
        }
        self.runs.len()
    }
    /// Style that typing at `at` continues.
    pub fn style_at(&self, at: usize) -> &Style {
        let mut p = 0;
        for r in &self.runs {
            p += r.0;
            if at <= p {
                return &r.1;
            }
        }
        &self.runs.last().unwrap().1
    }
    pub fn insert(&mut self, at: usize, s: &str, style: &Style) {
        if s.is_empty() {
            return;
        }
        let i = self.cut(at);
        self.text.insert_str(at, s);
        self.runs.insert(i, (s.len(), style.clone()));
        self.tidy()
    }
    pub fn delete(&mut self, r: Range<usize>) {
        if r.is_empty() {
            return;
        }
        let a = self.cut(r.start);
        let b = self.cut(r.end);
        self.text.replace_range(r, "");
        let keep = self.runs[a].1.clone();
        self.runs.drain(a..b);
        if self.runs.is_empty() {
            self.runs.push((0, keep))
        }
        self.tidy()
    }
    pub fn split_off(&mut self, at: usize) -> Self {
        let style = self.style_at(at).clone();
        let i = self.cut(at);
        let mut runs = self.runs.split_off(i);
        if runs.is_empty() {
            runs.push((0, style.clone()))
        }
        if self.runs.is_empty() {
            self.runs.push((0, style))
        }
        RichPara {
            text: self.text.split_off(at),
            runs,
            fmt: self.fmt.clone(),
        }
    }
    pub fn append(&mut self, o: Self) {
        if o.text.is_empty() {
            return;
        }
        self.text.push_str(&o.text);
        self.runs.extend(o.runs);
        self.tidy()
    }
    pub fn slice(&self, r: Range<usize>) -> Self {
        let mut p = self.clone();
        p.delete(r.end..p.len());
        p.delete(0..r.start);
        p
    }
    pub fn apply(&mut self, r: Range<usize>, mut f: impl FnMut(&mut Style)) {
        if r.is_empty() {
            if self.is_empty() {
                f(&mut self.runs[0].1)
            }
            return;
        }
        let a = self.cut(r.start);
        let b = self.cut(r.end);
        for x in &mut self.runs[a..b] {
            f(&mut x.1)
        }
        self.tidy()
    }
    /// Runs intersecting a range as (range, style).
    pub fn runs_in(&self, r: Range<usize>) -> impl Iterator<Item = (Range<usize>, &Style)> {
        let mut p = 0;
        self.runs.iter().filter_map(move |x| {
            let a = p.max(r.start);
            p += x.0;
            let b = p.min(r.end);
            (a < b || (r.is_empty() && x.0 == 0)).then_some((a..b, &x.1))
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub para: usize,
    pub byte: usize,
}
pub fn pos(para: usize, byte: usize) -> Pos {
    Pos { para, byte }
}
/// Several styled paragraphs edited as one text. Used by text boxes, table cells and headers.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Flow<F> {
    pub paras: Vec<RichPara<F>>,
}
impl<F: Clone> Flow<F> {
    pub fn new(p: RichPara<F>) -> Self {
        Flow { paras: vec![p] }
    }
    pub fn text(&self) -> String {
        self.paras
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn is_empty(&self) -> bool {
        self.paras.iter().all(|p| p.is_empty())
    }
    pub fn end(&self) -> Pos {
        let i = self.paras.len() - 1;
        pos(i, self.paras[i].len())
    }
    /// Keeps a position valid after outside changes such as undo.
    pub fn clamp(&self, p: Pos) -> Pos {
        let para = p.para.min(self.paras.len() - 1);
        let t = &self.paras[para].text;
        let mut byte = p.byte.min(t.len());
        while !t.is_char_boundary(byte) {
            byte -= 1
        }
        pos(para, byte)
    }
    pub fn delete(&mut self, a: Pos, b: Pos) -> Pos {
        let (a, b) = (a.min(b), a.max(b));
        if a.para == b.para {
            self.paras[a.para].delete(a.byte..b.byte);
        } else {
            let tail = self.paras[b.para].split_off(b.byte);
            let n = self.paras[a.para].len();
            self.paras[a.para].delete(a.byte..n);
            self.paras[a.para].append(tail);
            self.paras.drain(a.para + 1..=b.para);
        }
        a
    }
    /// Newlines start new paragraphs with the same formatting.
    pub fn insert(&mut self, at: Pos, s: &str, style: &Style) -> Pos {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let mut p = at;
        for (i, part) in s.split('\n').enumerate() {
            if i > 0 {
                p = self.split(p)
            }
            self.paras[p.para].insert(p.byte, part, style);
            p.byte += part.len();
        }
        p
    }
    pub fn split(&mut self, at: Pos) -> Pos {
        let next = self.paras[at.para].split_off(at.byte);
        self.paras.insert(at.para + 1, next);
        pos(at.para + 1, 0)
    }
    pub fn slice(&self, a: Pos, b: Pos) -> Self {
        let (a, b) = (a.min(b), a.max(b));
        Flow {
            paras: (a.para..=b.para)
                .map(|i| {
                    let p = &self.paras[i];
                    let s = if i == a.para { a.byte } else { 0 };
                    let e = if i == b.para { b.byte } else { p.len() };
                    p.slice(s..e)
                })
                .collect(),
        }
    }
    /// Inserts styled paragraphs. The first joins the paragraph at `at`.
    pub fn paste(&mut self, at: Pos, mut f: Flow<F>) -> Pos {
        if f.paras.is_empty() {
            return at;
        }
        let tail = self.paras[at.para].split_off(at.byte);
        if self.paras[at.para].is_empty() && f.paras.len() > 1 {
            self.paras[at.para].fmt = f.paras[0].fmt.clone()
        }
        self.paras[at.para].append(f.paras.remove(0));
        let n = f.paras.len();
        for (i, p) in f.paras.into_iter().enumerate() {
            self.paras.insert(at.para + 1 + i, p)
        }
        let last = at.para + n;
        let end = pos(last, self.paras[last].len());
        self.paras[last].append(tail);
        end
    }
    pub fn apply(&mut self, a: Pos, b: Pos, mut f: impl FnMut(&mut Style)) {
        let (a, b) = (a.min(b), a.max(b));
        for (i, p) in self
            .paras
            .iter_mut()
            .enumerate()
            .take(b.para + 1)
            .skip(a.para)
        {
            let s = if i == a.para { a.byte } else { 0 };
            let e = if i == b.para { b.byte } else { p.len() };
            p.apply(s..e, &mut f)
        }
    }
    pub fn left(&self, p: Pos) -> Pos {
        if p.byte > 0 {
            pos(p.para, prev_char(&self.paras[p.para].text, p.byte))
        } else if p.para > 0 {
            pos(p.para - 1, self.paras[p.para - 1].len())
        } else {
            p
        }
    }
    pub fn right(&self, p: Pos) -> Pos {
        if p.byte < self.paras[p.para].len() {
            pos(p.para, next_char(&self.paras[p.para].text, p.byte))
        } else if p.para + 1 < self.paras.len() {
            pos(p.para + 1, 0)
        } else {
            p
        }
    }
    pub fn word_left(&self, p: Pos) -> Pos {
        if p.byte == 0 {
            self.left(p)
        } else {
            pos(p.para, prev_word(&self.paras[p.para].text, p.byte))
        }
    }
    pub fn word_right(&self, p: Pos) -> Pos {
        if p.byte == self.paras[p.para].len() {
            self.right(p)
        } else {
            pos(p.para, next_word(&self.paras[p.para].text, p.byte))
        }
    }
}
/// Snapshot undo. Keep `S` cheap to clone with `Arc` around large parts.
#[derive(Clone, Debug)]
pub struct History<S> {
    undo: Vec<S>,
    redo: Vec<S>,
    key: u64,
    limit: usize,
}
impl<S> Default for History<S> {
    fn default() -> Self {
        History {
            undo: vec![],
            redo: vec![],
            key: 0,
            limit: 200,
        }
    }
}
impl<S> History<S> {
    /// Call with the state before a change. Consecutive equal non-zero keys join one step.
    pub fn push(&mut self, before: S, key: u64) {
        self.redo.clear();
        if key != 0 && key == self.key && !self.undo.is_empty() {
            return;
        }
        self.key = key;
        self.undo.push(before);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
    }
    /// Ends the current joined step, for example when the caret moves.
    pub fn seal(&mut self) {
        self.key = 0
    }
    pub fn undo(&mut self, current: S) -> Result<S, S> {
        self.key = 0;
        match self.undo.pop() {
            Some(s) => {
                self.redo.push(current);
                Ok(s)
            }
            None => Err(current),
        }
    }
    pub fn redo(&mut self, current: S) -> Result<S, S> {
        self.key = 0;
        match self.redo.pop() {
            Some(s) => {
                self.undo.push(current);
                Ok(s)
            }
            None => Err(current),
        }
    }
    /// Drops the newest step, for a canceled drag.
    pub fn cancel(&mut self) -> Option<S> {
        self.key = 0;
        self.undo.pop()
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
#[test]
fn boundaries_and_undo() {
    let s = "one  وَرَّاق two";
    assert_eq!(next_word(s, 0), 5);
    assert_eq!(prev_word(s, s.len()), s.len() - 3);
    assert_eq!(&s[word_at(s, 6)], "وَرَّاق");
    // A mark stays with its letter when moving, but backspace removes it alone.
    assert_eq!(next_char(s, 5), 9);
    let mut e = TextEdit::new("");
    for c in ["و", "َ", "ر"] {
        e.insert(c)
    }
    e.backspace(false);
    e.backspace(false);
    assert_eq!(e.text, "و");
    e.undo();
    e.undo();
    assert_eq!(e.text, "وَر");
    e.undo();
    assert_eq!(e.text, "");
    e.redo();
    assert_eq!(e.text, "وَر");
    assert_eq!(word_count("مرحبا بك in Warraq"), 4);
}
#[test]
fn rich_runs_stay_consistent() {
    let (a, b) = (Style::ui(10., 400), Style::ui(10., 700));
    let mut f = Flow::new(RichPara::new("Hello world", a.clone(), ()));
    f.apply(pos(0, 6), pos(0, 11), |s| s.weight = 700);
    assert_eq!(f.paras[0].runs, vec![(6, a.clone()), (5, b.clone())]);
    let e = f.insert(pos(0, 5), "\nنص\n", &b);
    assert_eq!(e, pos(2, 0));
    assert_eq!(f.text(), "Hello\nنص\n world");
    let cut = f.slice(pos(0, 2), pos(1, 2));
    assert_eq!(cut.text(), "llo\nن");
    f.delete(pos(0, 2), pos(2, 1));
    assert_eq!(f.text(), "Heworld");
    let e = f.paste(pos(0, 2), cut);
    assert_eq!((f.text().as_str(), e), ("Hello\nنworld", pos(1, 2)));
    for p in &f.paras {
        assert_eq!(p.runs.iter().map(|r| r.0).sum::<usize>(), p.len())
    }
    f.delete(pos(0, 0), f.end());
    assert_eq!(f.paras[0].runs.len(), 1);
}
