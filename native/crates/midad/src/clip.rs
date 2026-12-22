//! Clipboard: Midad's own blocks between tabs, RTF and HTML with other programs, then pictures and text.
use crate::{files, html, model::*, rtf};
use std::{cell::RefCell, sync::Arc};
use warraq_ui::clipboard::{self, Data};
const NAME: &str = "Warraq Midad Blocks";
thread_local!(static LAST: RefCell<(u64, Option<(Doc, Vec<Block>)>)> = const { RefCell::new((0, None)) });
pub enum Pasted {
    /// The document with the lists, styles and objects the blocks need.
    Blocks(Box<Doc>, Vec<Block>),
    Picture(Vec<u8>),
}
pub fn copy(d: &Doc, v: Vec<Block>) {
    let token = LAST.with(|l| {
        let mut l = l.borrow_mut();
        let n = (std::process::id() as u64) << 32 | ((l.0 & 0xffff_ffff) + 1);
        *l = (n, Some((d.clone(), v.clone())));
        n
    });
    // A single picture is also useful as an image.
    let mut png = None;
    if let [Block::Para(p)] = &v[..] {
        if p.text == "\u{fffc}" {
            png = d
                .picture(p.runs[0].1.object)
                .filter(|p| p.ext == "png")
                .map(|p| p.data.to_vec())
        }
    }
    clipboard::set(Data {
        text: Some(files::text(&v).replace('\n', "\r\n")),
        html: Some(html::body(d, &v, false)),
        rtf: Some(rtf::write(d, &v, false).into_bytes()),
        png,
        custom: Some((NAME, token.to_le_bytes().to_vec())),
    })
}
pub fn blocks(into: &mut Doc, ar: bool) -> Option<Pasted> {
    let own = clipboard::custom(NAME)
        .and_then(|b| Some(u64::from_le_bytes(b.get(..8)?.try_into().ok()?)))
        .and_then(|t| LAST.with(|l| l.borrow().1.clone().filter(|_| l.borrow().0 == t)));
    if let Some((from, v)) = own {
        let mut d = into.clone();
        let v = transplant(&from, &mut d, v);
        return Some(Pasted::Blocks(Box::new(d), v));
    }
    let web = clipboard::html();
    let office = web
        .as_ref()
        .is_none_or(|h| h.contains("schemas-microsoft-com:office:word"));
    if office {
        if let Some(b) = clipboard::custom("Rich Text Format") {
            if let Ok((from, _)) = rtf::read(&b, ar) {
                let mut v = from.body.to_vec();
                // The last paragraph mark of the source is not part of the text.
                if v.len() > 1 && matches!(v.last(), Some(Block::Para(p)) if p.is_empty()) {
                    v.pop();
                }
                let mut d = into.clone();
                let v = transplant(&from, &mut d, v);
                if !v.is_empty() && !plain_of(&v).trim().is_empty() {
                    return Some(Pasted::Blocks(Box::new(d), v));
                }
            }
        }
    }
    if let Some(h) = web {
        let mut d = into.clone();
        let v = html::read(&mut d, &h);
        if !v.is_empty() {
            return Some(Pasted::Blocks(Box::new(d), v));
        }
    }
    if clipboard::text().is_none_or(|t| t.is_empty()) {
        if let Some(p) = clipboard::png() {
            return Some(Pasted::Picture(p));
        }
        for f in clipboard::files() {
            if let Ok(b) = std::fs::read(&f) {
                if sniff(&b).is_some() {
                    return Some(Pasted::Picture(b));
                }
            }
        }
    }
    None
}
fn plain_of(v: &[Block]) -> String {
    let mut s = String::new();
    each_para(v, &mut vec![], &mut |_, p| s.push_str(&p.text));
    s
}
/// Moves blocks to another document: lists, styles and objects get ids that are valid there.
pub fn transplant(from: &Doc, to: &mut Doc, mut v: Vec<Block>) -> Vec<Block> {
    let same = match (&from.pkg, &to.pkg) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !same {
        strip(&mut v)
    }
    let mut objs: std::collections::HashMap<u32, Option<u32>> = Default::default();
    let mut nums: std::collections::HashMap<u32, u32> = Default::default();
    let cell = RefCell::new(to);
    map_paras(&mut v, &mut |p| {
        let mut to = cell.borrow_mut();
        let mut q = p.clone();
        q.fmt.section = None;
        q.fmt.src = None;
        q.fmt.wrap = None;
        if let Some(l) = &mut q.fmt.list {
            if l.num != 0 {
                l.num = *nums.entry(l.num).or_insert_with(|| match from.num(l.num) {
                    Some(n) if to.num(l.num) == Some(n) => l.num,
                    Some(n) => {
                        let id = to.nums.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                        let group = to.nums.iter().map(|n| n.group).max().unwrap_or(0) + 1;
                        Arc::make_mut(&mut to.nums).push(Num {
                            id,
                            levels: n.levels.clone(),
                            saved: false,
                            group,
                        });
                        id
                    }
                    None => 0,
                })
            }
        }
        let id = q.fmt.style_id().to_owned();
        if !to.styles.has(&id) {
            let s = Arc::make_mut(&mut to.styles);
            s.ensure(&id);
            if let (false, Some(d)) = (s.has(&id), from.styles.def(&id)) {
                let mut d = d.clone();
                // Its base may mean something else here, so it carries what it inherited.
                let r = from.styles.get(&id);
                (d.p, d.r, d.based) = (r.p.clone(), r.r.clone(), None);
                d.p.list = None;
                s.defs.push(d);
                s.rebuild()
            }
        }
        if !p.runs.iter().any(|r| r.1.object != 0) {
            return Some(q);
        }
        let mut out = Para::new("", p.runs[0].1.clone(), q.fmt.clone());
        out.runs[0].1.object = 0;
        for (r, s) in p.runs_in(0..p.len()) {
            let mut s = s.clone();
            if s.object != 0 {
                let id = s.object;
                let n = *objs.entry(id).or_insert_with(|| {
                    let o = from.obj(id)?;
                    match &**o {
                        Obj::Mark { .. } => None,
                        Obj::Footnote(n) => {
                            let note = from.notes.iter().find(|x| x.id == *n)?;
                            let new = to.notes.iter().map(|n| n.id).max().unwrap_or(0).max(0) + 1;
                            let me = to.intern(Obj::Footnote(new));
                            let mut blocks = note.blocks.clone();
                            map_paras(&mut blocks, &mut |p| {
                                let mut q = p.clone();
                                q.fmt.src = None;
                                for r in &mut q.runs {
                                    if r.1.object == id {
                                        r.1.object = me
                                    } else if r.1.object != 0 {
                                        r.1.object = 0
                                    }
                                }
                                Some(q)
                            });
                            Arc::make_mut(&mut to.notes).push(Arc::new(Note { id: new, blocks }));
                            to.notes_edited = true;
                            Some(me)
                        }
                        Obj::Picture(p) if !same => Some(to.intern(Obj::Picture(Picture {
                            xml: None,
                            ..p.clone()
                        }))),
                        Obj::Raw { w, h, text, .. } if !same => Some(to.intern(Obj::Raw {
                            xml: String::new(),
                            part: "".into(),
                            w: *w,
                            h: *h,
                            text: text.clone(),
                        })),
                        // The same object of the same document keeps its id.
                        o if to.obj(id).is_some_and(|x| **x == *o) => Some(id),
                        o => Some(to.intern(o.clone())),
                    }
                });
                let t = &p.text[r.clone()];
                match n {
                    Some(n) => s.object = n,
                    None if t.starts_with(OBJ) => continue,
                    None => s.object = 0,
                }
            }
            out.push(&p.text[r], s)
        }
        Some(out)
    });
    v
}
/// Drops markup that only means something in the file it came from.
fn strip(v: &mut Vec<Block>) {
    v.retain(|b| !matches!(b, Block::Raw(_)));
    for b in v {
        if let Block::Table(t) = b {
            let t = Arc::make_mut(t);
            t.src = None;
            t.wrap = None;
            for r in &mut t.rows {
                r.src = None;
                for c in &mut r.cells {
                    if c.src.as_deref() != Some("before") {
                        c.src = None
                    }
                    strip(&mut c.blocks)
                }
            }
        }
    }
}
