//! Spelling through the Windows spell checker. Words are checked on a worker and results are kept per paragraph.
use crate::model::*;
use std::{collections::HashMap, ops::Range, sync::Arc};
use warraq_ui::editor::{Cx, Request};
use windows::{
    core::HSTRING,
    Win32::{Globalization::*, System::Com::*},
};
pub const TAG: &str = "midad-spell";
pub const SUGGEST: &str = "midad-suggest";
#[derive(Default)]
pub struct Spell {
    pub off: bool,
    busy: bool,
    /// Paragraphs are held, so their address stays a valid key.
    done: HashMap<usize, (Arc<Para>, Arc<Vec<Range<usize>>>)>,
    ignored: std::collections::HashSet<String>,
    /// Word and suggestions for the open menu. `None` while they load.
    pub hints: Option<(String, Option<Vec<String>>)>,
}
pub struct Checked(Vec<(Arc<Para>, Vec<Range<usize>>)>);
pub struct Hints(String, Vec<String>);
struct Checkers {
    f: Option<ISpellCheckerFactory>,
    open: HashMap<bool, Option<ISpellChecker>>,
    init: bool,
}
impl Checkers {
    fn new() -> Checkers {
        // SAFETY: balanced by `Drop` on the same thread.
        unsafe {
            let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            Checkers {
                f: CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).ok(),
                open: HashMap::new(),
                init,
            }
        }
    }
    fn get(&mut self, ar: bool) -> Option<ISpellChecker> {
        let f = self.f.clone()?;
        self.open
            .entry(ar)
            .or_insert_with(|| {
                let v: &[&str] = if ar {
                    &["ar-SA", "ar-EG", "ar"]
                } else {
                    &["en-US", "en-GB", "en"]
                };
                // SAFETY: plain calls on a live interface.
                v.iter().find_map(|l| unsafe {
                    let l = HSTRING::from(*l);
                    f.IsSupported(&l)
                        .is_ok_and(|b| b.as_bool())
                        .then(|| f.CreateSpellChecker(&l).ok())?
                })
            })
            .clone()
    }
}
impl Drop for Checkers {
    fn drop(&mut self) {
        self.open.clear();
        self.f = None;
        if self.init {
            // SAFETY: every interface of this apartment was released above.
            unsafe { CoUninitialize() }
        }
    }
}
fn check(c: &mut Checkers, text: &str) -> Vec<Range<usize>> {
    let mut out = vec![];
    for ar in [false, true] {
        if !text.chars().any(|c| c.is_alphabetic() && is_cs(c) == ar) {
            continue;
        }
        let Some(k) = c.get(ar) else { continue };
        // Words of the other script become spaces, which keeps every offset.
        let mut units: Vec<u16> = vec![];
        let mut at: Vec<usize> = vec![];
        for (i, ch) in text.char_indices() {
            let keep = !ch.is_control() && ch != OBJ && (!ch.is_alphanumeric() || is_cs(ch) == ar);
            let mut b = [0u16; 2];
            let n = ch.encode_utf16(&mut b).len();
            for u in &b[..n] {
                units.push(if keep { *u } else { 32 });
                at.push(i)
            }
        }
        at.push(text.len());
        let s = HSTRING::from_wide(&units);
        // SAFETY: the enumerator only lives inside this loop.
        unsafe {
            let Ok(e) = k.Check(&s) else { continue };
            let mut err: Option<ISpellingError> = None;
            while out.len() < 2000 && e.Next(&mut err).is_ok() {
                let Some(x) = err.take() else { break };
                if let (Ok(a), Ok(n)) = (x.StartIndex(), x.Length()) {
                    if let (Some(a), Some(b)) = (at.get(a as usize), at.get((a + n) as usize)) {
                        out.push(*a..*b)
                    }
                }
            }
        }
    }
    out.sort_by_key(|r| r.start);
    out
}
impl Spell {
    /// Queues visible paragraphs that were not checked yet.
    pub fn request(&mut self, v: Vec<Arc<Para>>, cx: &mut Cx) {
        if self.off || self.busy {
            return;
        }
        let v: Vec<_> = v
            .into_iter()
            .filter(|p| !p.is_empty() && !self.done.contains_key(&(Arc::as_ptr(p) as usize)))
            .take(60)
            .collect();
        if v.is_empty() {
            return;
        }
        if self.done.len() > 4000 {
            self.done.clear()
        }
        self.busy = true;
        cx.requests.push(Request::Work {
            tag: TAG,
            job: Box::new(move || {
                let mut c = Checkers::new();
                Box::new(Checked(
                    v.into_iter()
                        .map(|p| {
                            let r = check(&mut c, &p.text);
                            (p, r)
                        })
                        .collect(),
                ))
            }),
        })
    }
    pub fn finished(&mut self, r: Box<dyn std::any::Any + Send>) {
        match r.downcast::<Checked>() {
            Ok(c) => {
                self.busy = false;
                for (p, r) in c.0 {
                    self.done.insert(Arc::as_ptr(&p) as usize, (p, Arc::new(r)));
                }
            }
            Err(r) => {
                if let Ok(h) = r.downcast::<Hints>() {
                    if self.hints.as_ref().is_some_and(|x| x.0 == h.0) {
                        self.hints = Some((h.0, Some(h.1)))
                    }
                }
            }
        }
    }
    /// Misspelled ranges of a paragraph, if it was checked.
    pub fn errors(&self, p: &Arc<Para>) -> Vec<Range<usize>> {
        if self.off {
            return vec![];
        }
        self.done
            .get(&(Arc::as_ptr(p) as usize))
            .map(|d| {
                d.1.iter()
                    .filter(|r| !self.ignored.contains(&p.text[(*r).clone()]))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn suggest(&mut self, word: &str, cx: &mut Cx) {
        self.hints = Some((word.into(), None));
        let w = word.to_owned();
        cx.requests.push(Request::Work {
            tag: SUGGEST,
            job: Box::new(move || {
                let mut c = Checkers::new();
                let mut v = vec![];
                if let Some(k) = c.get(w.chars().any(is_cs)) {
                    // SAFETY: each string is freed after it is copied.
                    unsafe {
                        if let Ok(e) = k.Suggest(&HSTRING::from(&*w)) {
                            let mut s = [windows::core::PWSTR::null()];
                            while v.len() < 6 && e.Next(&mut s, None).is_ok() && !s[0].is_null() {
                                if let Ok(t) = s[0].to_string() {
                                    v.push(t)
                                }
                                CoTaskMemFree(Some(s[0].0 as _));
                                s[0] = windows::core::PWSTR::null()
                            }
                        }
                    }
                }
                Box::new(Hints(w, v))
            }),
        })
    }
    pub fn ignore(&mut self, w: &str) {
        self.ignored.insert(w.into());
    }
    /// Adds a word to the user's Windows dictionary.
    pub fn learn(&mut self, w: &str, cx: &mut Cx) {
        self.ignore(w);
        let w = w.to_owned();
        cx.requests.push(Request::Work {
            tag: TAG,
            job: Box::new(move || {
                let mut c = Checkers::new();
                if let Some(k) = c.get(w.chars().any(is_cs)) {
                    // SAFETY: plain call on a live interface.
                    let _ = unsafe { k.Add(&HSTRING::from(&*w)) };
                }
                Box::new(Checked(vec![]))
            }),
        })
    }
}
#[test]
fn finds_misspelled_words() {
    let mut c = Checkers::new();
    if c.get(false).is_none() {
        return;
    }
    let t = "This is corect نص and wrongg \u{fffc}.";
    let v: Vec<_> = check(&mut c, t).into_iter().map(|r| &t[r]).collect();
    assert!(
        v.contains(&"corect") && v.contains(&"wrongg") && !v.contains(&"This"),
        "{v:?}"
    );
}
