//! Paragraph measuring and pagination. Measurements are cached by block pointer, so an edit measures one
//! paragraph again and then only does arithmetic for the rest of the document.
use crate::{fonts, model::*};
use std::{
    cell::{Cell as Slot, RefCell},
    collections::HashMap,
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::Instant,
};
use warraq_ui::{
    edit::prev_char,
    text::{self, Align, Inline, LineSpace, Style, TextLayout},
    theme::*,
};
pub const DEFAULT_TAB: f32 = 48.;
pub const INSERTED: Color = rgb(0x1E7A55);
pub const DELETED: Color = rgb(0xB3261E);

/// Page number and page count as text.
pub type Fields = (String, String);
#[derive(Clone, Debug)]
pub struct LineM {
    pub range: Range<usize>,
    pub y: f32,
    pub h: f32,
    pub base: f32,
    pub chunk: usize,
    pub page_break: bool,
    pub newline: bool,
}
/// Text from `start` laid out at one width. Only some of its lines may be used.
pub struct Chunk {
    pub start: usize,
    pub x: f32,
    /// Paragraph y of the layout's origin.
    pub y: f32,
    pub w: f32,
    inline: Vec<Inline>,
    layout: RefCell<Option<TextLayout>>,
    /// Lines of the layout that are used; the rest belongs to later chunks.
    pub partial: bool,
}
pub struct ParaM {
    pub para: Arc<Para>,
    pub res: PRes,
    pub lines: Vec<LineM>,
    pub chunks: Vec<Chunk>,
    pub height: f32,
    pub width: f32,
    pub floats: Vec<(usize, u32)>,
    pub notes: Vec<(usize, i64)>,
    pub label: Option<String>,
    pub fields: Option<Fields>,
    used: Slot<u32>,
}
impl ParaM {
    pub fn layout(&self, d: &Doc, chunk: usize) -> TextLayout {
        let c = &self.chunks[chunk];
        c.layout
            .borrow_mut()
            .get_or_insert_with(|| {
                make(
                    d,
                    &self.para,
                    &self.res,
                    c.start,
                    c.w,
                    self.res.align,
                    &c.inline,
                )
            })
            .clone()
    }
    pub fn line_of(&self, byte: usize) -> usize {
        self.lines
            .iter()
            .position(|l| byte < l.range.end)
            .unwrap_or(self.lines.len().saturating_sub(1))
    }
    /// Caret box relative to the paragraph origin.
    pub fn caret(&self, d: &Doc, byte: usize) -> Rect {
        let l = &self.lines[self.line_of(byte)];
        let c = &self.chunks[l.chunk];
        let mut b = byte.max(c.start);
        // After a trailing page break the caret stays on the broken line.
        if l.page_break && b >= l.range.end {
            b = l.range.end - 1
        }
        let r = self.layout(d, l.chunk).caret(b - c.start);
        // As tall as the text, so wide line spacing does not stretch it.
        let s = self.para.style_at(byte);
        let (mut y, mut h) = (l.y, l.h);
        if s.object == 0 && h > s.size * 1.3 {
            y = (l.base - s.size).max(l.y);
            h = (s.size * 1.25).min(l.y + l.h - y)
        }
        rect(c.x + r.x, y, 0., h)
    }
    pub fn hit(&self, d: &Doc, line: usize, x: f32) -> usize {
        let l = &self.lines[line];
        let c = &self.chunks[l.chunk];
        let b = c.start
            + self
                .layout(d, l.chunk)
                .hit(pt(x - c.x, l.y - c.y + l.h / 2.));
        let mut end = l.range.end;
        if (l.newline || line + 1 < self.lines.len()) && end > l.range.start {
            end = prev_char(&self.para.text, end)
        }
        b.clamp(l.range.start, end.max(l.range.start))
    }
    /// Rectangles for a byte range within some lines, relative to the paragraph origin.
    pub fn rects(&self, d: &Doc, r: Range<usize>, lines: Range<usize>) -> Vec<Rect> {
        let mut v = vec![];
        for l in &self.lines[lines] {
            let (a, b) = (r.start.max(l.range.start), r.end.min(l.range.end));
            if a < b {
                let c = &self.chunks[l.chunk];
                let q = self
                    .layout(d, l.chunk)
                    .range_rects(a - c.start..b - c.start);
                v.extend(q.into_iter().map(|q| rect(q.x + c.x, l.y, q.w, l.h)))
            }
        }
        v
    }
}
fn object_text(d: &Doc, id: u32, f: &Option<Fields>, notes: &HashMap<i64, u32>) -> Option<String> {
    Some(match &**d.obj(id)? {
        Obj::PageNumber => f.as_ref().map_or("1".into(), |f| f.0.clone()),
        Obj::PageCount => f.as_ref().map_or("1".into(), |f| f.1.clone()),
        Obj::Footnote(n) => notes.get(n).copied().unwrap_or(1).to_string(),
        _ => return None,
    })
}
/// Style used on screen: stand-in family, revision marks, hidden text.
pub fn shown(d: &Doc, s: &Style) -> Style {
    let mut s = Style {
        family: fonts::shown(&s.family),
        ..s.clone()
    };
    if s.object != 0 {
        if let Some(Obj::Ext { hidden, change, .. }) = d.obj(s.object).map(|o| &**o) {
            if *hidden {
                s.size = 0.5;
                s.color = Some(Color::CLEAR);
                s.underline = false;
                s.strike = false
            }
            match change {
                Some((Change::Insert, _)) => {
                    s.color = Some(INSERTED);
                    s.underline = true
                }
                Some((Change::Delete, _)) => {
                    s.color = Some(DELETED);
                    s.strike = true
                }
                None => {}
            }
        }
    }
    s
}
fn make(
    d: &Doc,
    p: &Para,
    res: &PRes,
    start: usize,
    w: f32,
    align: Align,
    inline: &[Inline],
) -> TextLayout {
    let mut runs = vec![];
    let mut caps = false;
    for (r, s) in p.runs_in(start..p.len()) {
        caps |= matches!(
            d.obj(s.object).map(|o| &**o),
            Some(Obj::Ext { caps: true, .. })
        );
        runs.push((r.len(), shown(d, s)))
    }
    let owned;
    let mut t = &p.text[start..];
    if caps {
        let mut s = String::with_capacity(t.len());
        for (r, st) in p.runs_in(start..p.len()) {
            let up = matches!(
                d.obj(st.object).map(|o| &**o),
                Some(Obj::Ext { caps: true, .. })
            );
            for c in p.text[r].chars() {
                let mut u = c.to_uppercase();
                // Offsets must not move, so letters that change length stay as they are.
                match (up, u.next(), u.next()) {
                    (true, Some(x), None) if x.len_utf8() == c.len_utf8() => s.push(x),
                    _ => s.push(c),
                }
            }
        }
        owned = s;
        t = &owned
    }
    let untabbed;
    if t.contains('\t') && !inline.is_empty() {
        // DirectWrite ignores inline objects on tab characters.
        untabbed = t.replace('\t', "|");
        t = &untabbed
    }
    let only_objects = !t.is_empty() && t.chars().all(|c| c == OBJ);
    let mk = |space| {
        TextLayout::with_inline(
            t,
            &runs,
            &text::Para {
                width: w.max(1.),
                align,
                rtl: res.rtl,
                wrap: true,
                space,
                tab: DEFAULT_TAB,
                ..Default::default()
            },
            inline,
        )
    };
    match res.line {
        Spacing::Times(k) if only_objects || (k - 1.).abs() < 0.001 => mk(LineSpace::Auto),
        Spacing::Times(k) => mk(LineSpace::Times(k)),
        Spacing::Exact(h) => mk(LineSpace::Exact(h.max(1.))),
        Spacing::AtLeast(h) => {
            let l = mk(LineSpace::Auto);
            if l.lines().iter().all(|x| x.height >= h) || l.lines().iter().any(|x| x.height > h) {
                l
            } else {
                mk(LineSpace::Exact(h))
            }
        }
    }
}
struct Job<'a> {
    d: &'a Doc,
    p: &'a Arc<Para>,
    res: &'a PRes,
    fields: &'a Option<Fields>,
    notes: &'a HashMap<i64, u32>,
}
impl Job<'_> {
    fn inline(&self, start: usize, max_w: f32) -> Vec<Inline> {
        let mut v = vec![];
        if !self.p.text[start..].contains(OBJ) {
            return v;
        }
        for (r, s) in self.p.runs_in(start..self.p.len()) {
            for (i, c) in self.p.text[r.clone()].char_indices() {
                if c != OBJ {
                    continue;
                }
                let at = r.start + i - start;
                let (w, h) = match self.d.obj(s.object).map(|o| &**o) {
                    Some(Obj::Picture(p)) if p.wrap == ImgWrap::Inline => {
                        let k = (max_w / p.w).min(1.);
                        (p.w * k, p.h * k)
                    }
                    Some(Obj::Raw { w, h, .. }) => {
                        let k = (max_w / w).min(1.);
                        (w * k, h * k)
                    }
                    Some(Obj::PageNumber | Obj::PageCount | Obj::Footnote(_)) => {
                        let l = self.object_layout(s);
                        (l.width, l.lines().first().map_or(0., |l| l.baseline))
                    }
                    _ => (0., 0.),
                };
                v.push(Inline { at, w, h })
            }
        }
        v
    }
    fn object_layout(&self, s: &Style) -> TextLayout {
        object_layout(self.d, s, self.fields, self.notes)
    }
    /// Lays out from `start`. `x0` is the distance from the column's start edge to the text edge.
    fn chunk(&self, start: usize, w: f32, x0: f32) -> (TextLayout, Vec<Inline>) {
        let mut inline = self.inline(start, w);
        let t = &self.p.text[start..];
        let tabs: Vec<usize> = t.match_indices('\t').map(|x| x.0).collect();
        if tabs.is_empty() {
            return (
                make(self.d, self.p, self.res, start, w, self.res.align, &inline),
                inline,
            );
        }
        let first = inline.len();
        inline.extend(tabs.iter().map(|t| Inline {
            at: *t,
            w: DEFAULT_TAB / 2.,
            h: 1.,
        }));
        let mut stops: Vec<Tab> = self.res.tabs.as_deref().unwrap_or(&[]).to_vec();
        if self.res.first < 0. && start == 0 {
            stops.push(Tab {
                at: self.res.start,
                kind: TabKind::Start,
                leader: ' ',
            });
            stops.sort_by(|a, b| a.at.total_cmp(&b.at))
        }
        let custom = stops.last().map_or(0., |t| t.at);
        for (i, t0) in tabs.iter().enumerate().take(40) {
            let l = make(self.d, self.p, self.res, start, w, Align::Start, &inline);
            let c = l.caret(*t0);
            let pos = x0 + if self.res.rtl { w - c.x } else { c.x };
            let stop = stops.iter().find(|t| t.at > pos + 0.5).copied();
            let n = match stop {
                Some(s) if s.kind != TabKind::Start => {
                    let from = start + t0 + 1;
                    let end = self.p.text[from..]
                        .find(['\t', LINE_BREAK, PAGE_BREAK])
                        .map_or(self.p.len(), |e| from + e);
                    let seg = if end > from {
                        let q = self.p.slice(from..end);
                        let j = Job {
                            p: &Arc::new(q),
                            ..*self
                        };
                        let runs: Vec<_> =
                            j.p.runs
                                .iter()
                                .map(|r| (r.0, shown(self.d, &r.1)))
                                .collect();
                        TextLayout::with_inline(
                            &j.p.text,
                            &runs,
                            &Default::default(),
                            &j.inline(0, w),
                        )
                        .width
                    } else {
                        0.
                    };
                    let at = s.at.min(x0 + w - 0.5);
                    (at - pos
                        - if s.kind == TabKind::End {
                            seg
                        } else {
                            seg / 2.
                        })
                    .max(0.)
                }
                Some(s) => s.at - pos,
                None => {
                    let base = pos.max(custom);
                    ((base / DEFAULT_TAB + 0.01).floor() + 1.) * DEFAULT_TAB - pos
                }
            };
            inline[first + i].w = n.min(w)
        }
        (
            make(self.d, self.p, self.res, start, w, self.res.align, &inline),
            inline,
        )
    }
    /// `avoid` holds float rectangles relative to the column start and the paragraph top.
    fn measure(&self, width: f32, label: Option<String>, avoid: &[Rect]) -> ParaM {
        let res = self.res;
        let mut lines: Vec<LineM> = vec![];
        let mut chunks: Vec<Chunk> = vec![];
        let (mut start, mut y) = (0, 0.);
        let lead = match &label {
            Some(l) => {
                let w = label_layout(self.d, self.p, l, res.rtl).width;
                (res.first + w + 5.).max(0.)
            }
            None => res.first,
        };
        let (pl, pr) = if res.rtl {
            (res.end, res.start)
        } else {
            (res.start, res.end)
        };
        for _ in 0..4000 {
            let (mut a, mut b, mut until) = (pl, width - pr, f32::INFINITY);
            let probe = 14.;
            for r in avoid {
                if r.y < y + probe && r.bottom() > y {
                    until = until.min(r.bottom());
                    // Text goes to the wider side.
                    if r.x - a > b - r.right() {
                        b = b.min(r.x)
                    } else {
                        a = a.max(r.right())
                    }
                } else if r.y >= y + probe {
                    until = until.min(r.y)
                }
            }
            if b - a < 60.
                && until.is_finite()
                && avoid.iter().any(|r| r.y < y + probe && r.bottom() > y)
            {
                y = until + 0.5;
                continue;
            }
            let lead = if start == 0 { lead } else { 0. };
            if res.rtl {
                b -= lead
            } else {
                a += lead
            }
            let w = (b - a).max(12.);
            let x0 = if res.rtl { width - b } else { a };
            let (l, inline) = self.chunk(start, w, x0);
            let k = chunks.len();
            let mut taken = 0.;
            let mut n = 0;
            let all = l.lines();
            for (i, q) in all.iter().enumerate() {
                if i > 0 && ((lead != 0.) || y + q.y + q.height * 0.6 > until) {
                    break;
                }
                let range = start + q.range.start..start + q.range.end;
                // The empty line after a final page break is not shown.
                let ghost = range.is_empty()
                    && range.start == self.p.len()
                    && self.p.text.ends_with(PAGE_BREAK);
                if !ghost {
                    lines.push(LineM {
                        page_break: self.p.text[range.clone()].ends_with(PAGE_BREAK),
                        newline: q.newline,
                        range,
                        y: y + q.y,
                        h: q.height,
                        base: q.baseline,
                        chunk: k,
                    });
                    taken = q.y + q.height
                }
                n = i + 1
            }
            let partial = n < all.len();
            let next = all.get(n).map(|q| start + q.range.start);
            chunks.push(Chunk {
                start,
                x: a,
                y,
                w,
                inline,
                layout: RefCell::new(None),
                partial,
            });
            y += taken;
            match next {
                Some(s) => start = s,
                None => break,
            }
        }
        let mut floats = vec![];
        let mut notes = vec![];
        if self.p.text.contains(OBJ) {
            for (r, s) in self.p.runs_in(0..self.p.len()) {
                match self.d.obj(s.object).map(|o| &**o) {
                    Some(Obj::Picture(p)) if p.wrap != ImgWrap::Inline => {
                        floats.push((r.start, s.object))
                    }
                    Some(Obj::Footnote(n)) => notes.push((r.start, *n)),
                    _ => {}
                }
            }
        }
        ParaM {
            para: self.p.clone(),
            res: res.clone(),
            lines,
            chunks,
            height: y,
            width,
            floats,
            notes,
            label,
            fields: self.fields.clone(),
            used: Slot::new(0),
        }
    }
}
pub fn object_layout(
    d: &Doc,
    s: &Style,
    f: &Option<Fields>,
    notes: &HashMap<i64, u32>,
) -> TextLayout {
    let t = object_text(d, s.object, f, notes).unwrap_or_default();
    let mut st = shown(
        d,
        &Style {
            object: 0,
            ..s.clone()
        },
    );
    if matches!(d.obj(s.object).map(|o| &**o), Some(Obj::Footnote(_))) && st.script == 0 {
        st.script = 1
    }
    TextLayout::plain(&t, &st, &Default::default())
}
pub fn label_layout(d: &Doc, p: &Para, label: &str, rtl: bool) -> TextLayout {
    let mut s = shown(
        d,
        &Style {
            object: 0,
            highlight: None,
            underline: false,
            strike: false,
            script: 0,
            ..p.runs[0].1.clone()
        },
    );
    if label.chars().all(|c| !c.is_alphanumeric()) {
        s.family = "Arial".into();
        s.weight = 400
    }
    TextLayout::plain(
        label,
        &s,
        &text::Para {
            rtl,
            ..Default::default()
        },
    )
}
pub enum BlockM {
    Para(Rc<ParaM>),
    Table(Rc<TableM>),
    Raw(Arc<RawBlock>, f32),
}
impl BlockM {
    fn height(&self) -> f32 {
        match self {
            BlockM::Para(p) => p.res.before + p.height + p.res.after,
            BlockM::Table(t) => t.rows.iter().map(|r| r.h).sum(),
            BlockM::Raw(_, h) => *h,
        }
    }
}
pub struct CellM {
    pub cell: usize,
    /// From the table's left edge.
    pub x: f32,
    pub w: f32,
    pub span: usize,
    /// Block index, top offset in the cell and content.
    pub blocks: Vec<(usize, f32, BlockM)>,
    pub h: f32,
}
pub struct RowM {
    pub h: f32,
    pub cells: Vec<CellM>,
}
pub struct TableM {
    pub t: Arc<Table>,
    pub x: f32,
    pub w: f32,
    /// Column edges from the start edge.
    pub edges: Vec<f32>,
    pub rows: Vec<RowM>,
    used: Slot<u32>,
}
#[derive(Clone)]
pub struct Frag {
    pub story: Story,
    pub kind: FragKind,
}
#[derive(Clone)]
pub enum FragKind {
    /// Line `k` is at `y + lines[k].y`.
    Lines {
        m: Rc<ParaM>,
        path: Path,
        x: f32,
        y: f32,
        lines: Range<usize>,
        /// Same border as the paragraph before and after.
        join: (bool, bool),
    },
    Cell {
        m: Rc<TableM>,
        path: Path,
        row: usize,
        cell: usize,
        r: Rect,
        /// First and last piece of the row.
        ends: (bool, bool),
    },
    Float {
        r: Rect,
        id: u32,
        path: Path,
        byte: usize,
    },
    Raw {
        r: Rect,
        b: Arc<RawBlock>,
    },
    Rule(Rect),
}
pub struct Page {
    pub w: f32,
    pub h: f32,
    /// Top in the stacked view.
    pub y: f32,
    pub sec: Arc<Section>,
    pub header: Option<u32>,
    pub footer: Option<u32>,
    pub first: bool,
    pub section: usize,
    pub label: String,
    pub frags: Vec<Frag>,
    hf: RefCell<Option<Rc<Vec<Frag>>>>,
}
#[derive(Clone, Default)]
pub struct Pages {
    pub list: Rc<Vec<Page>>,
    /// First page of each body block.
    pub index: Rc<Vec<u32>>,
    pub complete: bool,
    pub notes: Rc<HashMap<i64, u32>>,
    pub labels: Rc<HashMap<(Story, Path), String>>,
}
pub const GAP: f32 = 24.;
type Key = (usize, u32, u64);
#[derive(Default)]
pub struct Engine {
    paras: HashMap<Key, Rc<ParaM>>,
    tables: HashMap<(usize, u32), Rc<TableM>>,
    styles: usize,
    nums: usize,
    now: u32,
    /// Continuous layout at this width instead of pages.
    pub web: Option<f32>,
}
fn hash(v: impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
impl Engine {
    pub fn clear(&mut self) {
        self.paras.clear();
        self.tables.clear();
    }
    fn para(
        &mut self,
        d: &Doc,
        p: &Arc<Para>,
        width: f32,
        label: Option<&String>,
        fields: &Option<Fields>,
        notes: &HashMap<i64, u32>,
        avoid: &[Rect],
    ) -> Rc<ParaM> {
        let mut extra = 0;
        if label.is_some() || !avoid.is_empty() || (p.text.contains(OBJ)) {
            let f = p
                .runs
                .iter()
                .any(|r| {
                    matches!(
                        d.obj(r.1.object).map(|o| &**o),
                        Some(Obj::PageNumber | Obj::PageCount)
                    )
                })
                .then_some(fields);
            let n: Vec<_> = p
                .runs
                .iter()
                .filter_map(|r| match d.obj(r.1.object).map(|o| &**o) {
                    Some(Obj::Footnote(n)) => notes.get(n),
                    _ => None,
                })
                .collect();
            let a: Vec<_> = avoid
                .iter()
                .map(|r| [r.x, r.y, r.w, r.h].map(|v| (v * 8.) as i32))
                .collect();
            extra = hash((label, f, n, a))
        }
        let key = (Arc::as_ptr(p) as usize, width.to_bits(), extra);
        if let Some(m) = self.paras.get(&key) {
            m.used.set(self.now);
            return m.clone();
        }
        let res = d.resolve(p);
        let m = Rc::new(
            Job {
                d,
                p,
                res: &res,
                fields,
                notes,
            }
            .measure(width, label.cloned(), avoid),
        );
        m.used.set(self.now);
        self.paras.insert(key, m.clone());
        m
    }
    fn table(
        &mut self,
        d: &Doc,
        t: &Arc<Table>,
        width: f32,
        path: &Path,
        story: Story,
        labels: &HashMap<(Story, Path), String>,
        notes: &HashMap<i64, u32>,
    ) -> Rc<TableM> {
        let mut lists = false;
        for c in t.rows.iter().flat_map(|r| &r.cells) {
            lists |= c.blocks.iter().any(|b| match b {
                Block::Para(p) => d.resolve(p).list.is_some(),
                Block::Table(_) => true,
                _ => false,
            })
        }
        let key = (Arc::as_ptr(t) as usize, width.to_bits());
        // Labels inside a table depend on lists before it, so such tables are not reused.
        if !lists {
            if let Some(m) = self.tables.get(&key) {
                m.used.set(self.now);
                return m.clone();
            }
        }
        let total: f32 = t.cols.iter().sum::<f32>().max(1.);
        let k = if total > width * 1.03 {
            width / total
        } else {
            1.
        };
        let mut edges = vec![0.];
        for c in &t.cols {
            edges.push(edges.last().unwrap() + c * k)
        }
        let w = *edges.last().unwrap();
        let mut rows: Vec<RowM> = vec![];
        for (r, row) in t.rows.iter().enumerate() {
            let mut g = 0;
            let mut cells = vec![];
            for (c, x) in row.cells.iter().enumerate() {
                let a = edges[g.min(edges.len() - 1)];
                g += x.span;
                let b = edges[g.min(edges.len() - 1)];
                if x.merge == VMerge::Continue {
                    continue;
                }
                let inner = (b - a - t.pad[1] - t.pad[3]).max(8.);
                let mut y = t.pad[0];
                let mut blocks = vec![];
                let mut p = path.clone();
                p.extend([r as u32, c as u32, 0]);
                let n = x.blocks.len();
                for (i, blk) in x.blocks.iter().enumerate() {
                    *p.last_mut().unwrap() = i as u32;
                    let m = self.block(d, blk, inner, &p, story, labels, notes);
                    let top = match &m {
                        BlockM::Para(m) if i > 0 => y + m.res.before,
                        _ => y,
                    };
                    let mut h = m.height();
                    if let BlockM::Para(m) = &m {
                        if i == 0 {
                            h -= m.res.before
                        }
                        // The paragraph Word requires after a nested table takes no room.
                        if i + 1 == n
                            && i > 0
                            && m.para.is_empty()
                            && matches!(x.blocks[i - 1], Block::Table(_))
                        {
                            h = 0.
                        }
                        if i + 1 == n {
                            h -= m.res.after.min(h)
                        }
                    }
                    blocks.push((i, top, m));
                    y += h
                }
                cells.push(CellM {
                    cell: c,
                    x: if t.rtl { w - b } else { a },
                    w: b - a,
                    span: crate::ops::row_span(t, r, c),
                    blocks,
                    h: y + t.pad[2],
                })
            }
            let need = cells
                .iter()
                .filter(|c| c.span == 1)
                .map(|c| c.h)
                .fold(4., f32::max);
            rows.push(RowM {
                h: if row.exact && row.height > 0. {
                    row.height
                } else {
                    need.max(row.height)
                },
                cells,
            })
        }
        for r in 0..rows.len() {
            for i in 0..rows[r].cells.len() {
                let (span, h) = (rows[r].cells[i].span, rows[r].cells[i].h);
                if span > 1 {
                    let end = (r + span).min(rows.len());
                    let have: f32 = rows[r..end].iter().map(|r| r.h).sum();
                    rows[end - 1].h += (h - have).max(0.)
                }
            }
        }
        let free = (width - w).max(0.);
        let lead = match t.align {
            Align::Center => free / 2.,
            Align::End => free,
            _ => t.indent,
        };
        let m = Rc::new(TableM {
            t: t.clone(),
            x: if t.rtl { width - w - lead } else { lead },
            w,
            edges,
            rows,
            used: Slot::new(self.now),
        });
        self.tables.insert(key, m.clone());
        m
    }
    fn block(
        &mut self,
        d: &Doc,
        b: &Block,
        width: f32,
        path: &Path,
        story: Story,
        labels: &HashMap<(Story, Path), String>,
        notes: &HashMap<i64, u32>,
    ) -> BlockM {
        match b {
            Block::Para(p) => {
                let l = if labels.is_empty() {
                    None
                } else {
                    labels.get(&(story, path.clone()))
                };
                BlockM::Para(self.para(d, p, width, l, &None, notes, &[]))
            }
            Block::Table(t) => BlockM::Table(self.table(d, t, width, path, story, labels, notes)),
            Block::Raw(r) => BlockM::Raw(r.clone(), if r.text.is_empty() { 0. } else { 34. }),
        }
    }
    /// Lays out a header, footer or note in one column. Returns fragments from y = 0 and the height.
    pub fn column(
        &mut self,
        d: &Doc,
        story: Story,
        width: f32,
        fields: &Option<Fields>,
        labels: &HashMap<(Story, Path), String>,
        notes: &HashMap<i64, u32>,
    ) -> (Vec<Frag>, f32) {
        let mut out = vec![];
        let mut y = 0.;
        for (i, b) in d.story(story).iter().enumerate() {
            let path = vec![i as u32];
            let m = match b {
                Block::Para(p) => BlockM::Para(self.para(
                    d,
                    p,
                    width,
                    labels.get(&(story, path.clone())),
                    fields,
                    notes,
                    &[],
                )),
                b => self.block(d, b, width, &path, story, labels, notes),
            };
            let top = match &m {
                BlockM::Para(m) if i > 0 => y + m.res.before,
                _ => y,
            };
            y += m.height()
                - match &m {
                    BlockM::Para(m) if i == 0 => m.res.before,
                    _ => 0.,
                };
            emit(d, &m, story, path, 0., top, (f32::MIN, f32::MAX), &mut out)
        }
        (out, y)
    }
    fn sweep(&mut self) {
        self.now = self.now.wrapping_add(1);
        if self.now.is_multiple_of(32) {
            let now = self.now;
            self.paras
                .retain(|_, m| now.wrapping_sub(m.used.get()) < 32);
            self.tables
                .retain(|_, m| now.wrapping_sub(m.used.get()) < 32)
        }
    }
    /// Drops DirectWrite objects of paragraphs outside the visible pages.
    pub fn trim(&self, keep: &std::collections::HashSet<usize>) {
        for m in self.paras.values() {
            if !keep.contains(&(Arc::as_ptr(&m.para) as usize)) {
                for c in &m.chunks {
                    c.layout.borrow_mut().take();
                }
            }
        }
    }
    /// Lays out the document. Stops at `deadline` once pages reach `min_y`.
    pub fn run(&mut self, d: &Doc, deadline: Option<Instant>, min_y: f32) -> Pages {
        let (s, n) = (
            Arc::as_ptr(&d.styles) as usize,
            Arc::as_ptr(&d.nums) as usize,
        );
        if (s, n) != (self.styles, self.nums) {
            self.clear();
            (self.styles, self.nums) = (s, n)
        }
        self.sweep();
        let (labels, notes) = labels(d);
        let mut secs = d.sections();
        // Missing headers continue from the section before.
        for i in 1..secs.len() {
            let prev = secs[i - 1].1.clone();
            let s = Arc::make_mut(&mut secs[i].1);
            for k in 0..3 {
                s.header[k] = s.header[k].or(prev.header[k]);
                s.footer[k] = s.footer[k].or(prev.footer[k])
            }
        }
        if let Some(w) = self.web {
            for s in &mut secs {
                let s = Arc::make_mut(&mut s.1);
                let side = (w * 0.04).clamp(14., 72.);
                s.w = w;
                s.h = 1e7;
                s.margin = [28., side, 40., side];
                s.cols = 1;
                s.header = [None; 3];
                s.footer = [None; 3];
                s.kind = SectionBreak::Continuous
            }
        }
        let mut f = Flow {
            d,
            e: self,
            labels: &labels,
            notes: &notes,
            secs,
            sec: 0,
            sec_first: 0,
            pages: vec![],
            col: 0,
            y: 0.,
            top: 0.,
            bottom: 0.,
            low: 0.,
            fresh: true,
            hard: true,
            avoid: vec![],
            note_ids: vec![],
            note_h: 0.,
            number: 0,
            heads: HashMap::new(),
        };
        f.new_page();
        let mut index = Vec::with_capacity(d.body.len());
        let mut complete = true;
        for i in 0..d.body.len() {
            if i % 8 == 0
                && deadline.is_some_and(|t| Instant::now() > t)
                && f.pages.last().is_some_and(|p| p.y + f.y > min_y)
            {
                complete = false;
                break;
            }
            let at = f.block(i);
            index.push(at as u32);
        }
        f.finish_page();
        let web = f.e.web.is_some();
        let end = f.y;
        let mut pages = f.pages;
        if web {
            if let Some(p) = pages.last_mut() {
                p.h = end + 60.
            }
        }
        Pages {
            list: Rc::new(pages),
            index: Rc::new(index),
            complete,
            notes: Rc::new(notes),
            labels: Rc::new(labels),
        }
    }
    /// Header and footer fragments of a page.
    pub fn hf(&mut self, d: &Doc, pages: &Pages, i: usize) -> Rc<Vec<Frag>> {
        let p = &pages.list[i];
        if let Some(v) = &*p.hf.borrow() {
            return v.clone();
        }
        let f = Some((p.label.clone(), pages.list.len().to_string()));
        let mut out = vec![];
        let (x, w) = (p.sec.margin[3], p.sec.text_width());
        for (id, head) in [(p.header, true), (p.footer, false)] {
            if let Some(id) = id {
                let (mut v, h) = self.column(d, Story::Hf(id), w, &f, &pages.labels, &pages.notes);
                let y = if head {
                    p.sec.header_at
                } else {
                    p.h - p.sec.footer_at - h
                };
                v.iter_mut().for_each(|f| f.shift(x, y));
                out.append(&mut v)
            }
        }
        let v = Rc::new(out);
        *p.hf.borrow_mut() = Some(v.clone());
        v
    }
}
impl Frag {
    pub fn shift(&mut self, dx: f32, dy: f32) {
        match &mut self.kind {
            FragKind::Lines { x, y, .. } => {
                *x += dx;
                *y += dy
            }
            FragKind::Cell { r, .. }
            | FragKind::Float { r, .. }
            | FragKind::Raw { r, .. }
            | FragKind::Rule(r) => *r = r.offset(dx, dy),
        }
    }
    pub fn rect(&self) -> Rect {
        match &self.kind {
            FragKind::Lines { m, x, y, lines, .. } => {
                let (a, b) = match (m.lines.get(lines.start), m.lines[..lines.end].last()) {
                    (Some(a), Some(b)) => (a.y, b.y + b.h),
                    _ => (0., 0.),
                };
                rect(*x, y + a, m.width, b - a)
            }
            FragKind::Cell { r, .. }
            | FragKind::Float { r, .. }
            | FragKind::Raw { r, .. }
            | FragKind::Rule(r) => *r,
        }
    }
}
fn labels(d: &Doc) -> (HashMap<(Story, Path), String>, HashMap<i64, u32>) {
    let mut l = HashMap::new();
    let mut n = HashMap::new();
    let mut run = |story: Story, b: &[Block], n: &mut HashMap<i64, u32>| {
        let mut c = Counter::default();
        each_para(b, &mut vec![], &mut |path, p| {
            let list = p
                .fmt
                .list
                .or_else(|| d.styles.get(p.fmt.style_id()).p.list)
                .filter(|l| l.num != 0);
            if let Some(r) = list {
                let s = c.next(d, r);
                if d.num(r.num).is_some() {
                    l.insert((story, path.clone()), s);
                }
            }
            if story == Story::Body && !d.notes.is_empty() && p.text.contains(OBJ) {
                for r in &p.runs {
                    if let Some(Obj::Footnote(id)) = d.obj(r.1.object).map(|o| &**o) {
                        let k = n.len() as u32 + 1;
                        n.entry(*id).or_insert(k);
                    }
                }
            }
        })
    };
    run(Story::Body, &d.body, &mut n);
    for i in 0..d.hf.len() {
        run(Story::Hf(i as u32), &d.hf[i].blocks, &mut n)
    }
    for x in d.notes.iter() {
        run(Story::Note(x.id), &x.blocks, &mut n)
    }
    (l, n)
}
/// Adds fragments for content inside a window of y values.
fn emit(
    d: &Doc,
    b: &BlockM,
    story: Story,
    path: Path,
    x: f32,
    y: f32,
    window: (f32, f32),
    out: &mut Vec<Frag>,
) {
    let inside = |a: f32, b: f32| a >= window.0 - 0.1 && b <= window.1 + 0.1;
    match b {
        BlockM::Para(m) => {
            let a = m.lines.iter().position(|l| inside(y + l.y, y + l.y + l.h));
            let e = m.lines.iter().rposition(|l| inside(y + l.y, y + l.y + l.h));
            if let (Some(a), Some(e)) = (a, e) {
                for (byte, id) in &m.floats {
                    if let Some(p) = d.picture(*id) {
                        let r = place(
                            p,
                            rect(x, y, m.width, 1e6),
                            rect(x, y, m.width, 1e6),
                            pt(x, y),
                            m.width,
                        );
                        out.push(Frag {
                            story,
                            kind: FragKind::Float {
                                r,
                                id: *id,
                                path: path.clone(),
                                byte: *byte,
                            },
                        })
                    }
                }
                out.push(Frag {
                    story,
                    kind: FragKind::Lines {
                        m: m.clone(),
                        path,
                        x,
                        y,
                        lines: a..e + 1,
                        join: (false, false),
                    },
                })
            }
        }
        BlockM::Table(m) => {
            let mut top = y;
            for (r, row) in m.rows.iter().enumerate() {
                if inside(top, top + row.h) {
                    emit_row(d, m, r, story, &path, x + m.x, top, (0., f32::MAX), out)
                }
                top += row.h
            }
        }
        BlockM::Raw(b, h) => {
            if *h > 0. && inside(y, y + h) {
                out.push(Frag {
                    story,
                    kind: FragKind::Raw {
                        r: rect(x, y + 3., 320., h - 6.),
                        b: b.clone(),
                    },
                })
            }
        }
    }
}
/// One row, or the piece of it whose content lies in `part`.
fn emit_row(
    d: &Doc,
    m: &Rc<TableM>,
    r: usize,
    story: Story,
    path: &Path,
    x: f32,
    y: f32,
    part: (f32, f32),
    out: &mut Vec<Frag>,
) {
    let row = &m.rows[r];
    let whole = part.0 <= 0. && part.1 >= row.h;
    let ends = (part.0 <= 0., part.1 >= row.h);
    let base = out.len();
    for c in &row.cells {
        let h = if c.span > 1 {
            m.rows[r..(r + c.span).min(m.rows.len())]
                .iter()
                .map(|r| r.h)
                .sum()
        } else {
            part.1.min(row.h) - part.0.max(0.)
        };
        let q = rect(x + c.x, y, c.w, h);
        out.insert(
            base,
            Frag {
                story,
                kind: FragKind::Cell {
                    m: m.clone(),
                    path: path.clone(),
                    row: r,
                    cell: c.cell,
                    r: q,
                    ends,
                },
            },
        );
        let slack = (h - c.h).max(0.);
        let dy = if whole || c.span > 1 {
            match m.t.rows[r].cells[c.cell].valign {
                1 => slack / 2.,
                2 => slack,
                _ => 0.,
            }
        } else {
            0.
        };
        for (i, top, b) in &c.blocks {
            let mut p = path.clone();
            p.extend([r as u32, c.cell as u32, *i as u32]);
            let win = if whole {
                (f32::MIN, f32::MAX)
            } else {
                (y, y + part.1 - part.0)
            };
            let left = if m.t.rtl { m.t.pad[1] } else { m.t.pad[3] };
            emit(
                d,
                b,
                story,
                p,
                x + c.x + left,
                y + top + dy - part.0,
                win,
                out,
            )
        }
    }
}
fn place(p: &Picture, page: Rect, margin: Rect, text: Point, col_w: f32) -> Rect {
    let area = |a: Anchor| match a {
        Anchor::Page => page,
        Anchor::Margin => margin,
        Anchor::Text => rect(text.x, text.y, col_w, margin.h),
    };
    let one = |from: f32, len: f32, size: f32, v: Place| match v {
        Place::At(d) => from + d,
        Place::Start => from,
        Place::Center => from + (len - size) / 2.,
        Place::End => from + len - size,
    };
    let (h, v) = (area(p.x.0), area(p.y.0));
    rect(
        one(h.x, h.w, p.w, p.x.1),
        one(v.y, v.h, p.h, p.y.1),
        p.w,
        p.h,
    )
}
struct Flow<'a> {
    d: &'a Doc,
    e: &'a mut Engine,
    labels: &'a HashMap<(Story, Path), String>,
    notes: &'a HashMap<i64, u32>,
    secs: Vec<(usize, Arc<Section>)>,
    sec: usize,
    sec_first: usize,
    pages: Vec<Page>,
    col: u32,
    y: f32,
    /// Top and bottom of the current text region.
    top: f32,
    bottom: f32,
    /// Lowest point of the columns in this region.
    low: f32,
    /// Nothing placed in this column yet.
    fresh: bool,
    /// The column started with a forced break, so space before counts.
    hard: bool,
    avoid: Vec<Rect>,
    note_ids: Vec<i64>,
    note_h: f32,
    number: u32,
    heads: HashMap<(u32, u32), f32>,
}
impl Flow<'_> {
    fn s(&self) -> Arc<Section> {
        self.secs[self.sec].1.clone()
    }
    fn hf_height(&mut self, id: Option<u32>, w: f32) -> f32 {
        let Some(id) = id else { return 0. };
        if let Some(h) = self.heads.get(&(id, w.to_bits())) {
            return *h;
        }
        let h = self
            .e
            .column(self.d, Story::Hf(id), w, &None, self.labels, self.notes)
            .1;
        self.heads.insert((id, w.to_bits()), h);
        h
    }
    fn finish_page(&mut self) {
        if self.note_ids.is_empty() {
            return;
        }
        let s = self.pages.last().unwrap().sec.clone();
        let x = s.margin[3];
        let mut y = self.bottom + 8.;
        let w = s.text_width();
        let line = rect(if s.rtl { x + w - 192. } else { x }, y - 5., 192., 1.);
        let mut v = vec![Frag {
            story: Story::Body,
            kind: FragKind::Rule(line),
        }];
        for id in std::mem::take(&mut self.note_ids) {
            let (mut n, h) =
                self.e
                    .column(self.d, Story::Note(id), w, &None, self.labels, self.notes);
            n.iter_mut().for_each(|f| f.shift(x, y));
            v.append(&mut n);
            y += h
        }
        self.pages.last_mut().unwrap().frags.append(&mut v);
        self.note_h = 0.
    }
    fn new_page(&mut self) {
        if !self.pages.is_empty() {
            self.finish_page()
        }
        let s = self.s();
        self.number += 1;
        let first = self.sec_first == self.pages.len();
        if first {
            if let Some(n) = s.page_start {
                self.number = n
            }
        }
        let even = self.d.even_odd && self.number.is_multiple_of(2);
        let k = if s.first && first {
            1
        } else if even {
            2
        } else {
            0
        };
        let (header, footer) = (s.header[k], s.footer[k]);
        let w = s.text_width();
        let (hh, fh) = (self.hf_height(header, w), self.hf_height(footer, w));
        let y = self.pages.last().map_or(0., |p| p.y + p.h + GAP);
        self.top = if hh > 0. {
            s.margin[0].max(s.header_at + hh + 4.)
        } else {
            s.margin[0]
        };
        self.bottom = (s.h
            - if fh > 0. {
                s.margin[2].max(s.footer_at + fh + 4.)
            } else {
                s.margin[2]
            })
        .max(self.top + 40.);
        self.pages.push(Page {
            w: s.w,
            h: s.h,
            y,
            header,
            footer,
            first: s.first && first,
            section: self.sec,
            label: format_number(s.page_fmt.as_deref().unwrap_or("decimal"), self.number),
            sec: s,
            frags: vec![],
            hf: RefCell::new(None),
        });
        self.col = 0;
        self.y = self.top;
        self.low = self.top;
        self.fresh = true;
        self.hard = false;
        self.avoid.clear()
    }
    fn next_col(&mut self) {
        self.low = self.low.max(self.y);
        if self.col + 1 < self.s().cols.max(1) {
            self.col += 1;
            self.y = self.top;
            self.fresh = true;
            self.hard = false
        } else {
            self.new_page()
        }
    }
    fn col_x(&self) -> f32 {
        let s = &self.secs[self.sec].1;
        let n = s.cols.max(1);
        let i = if s.rtl { n - 1 - self.col } else { self.col };
        s.margin[3] + i as f32 * (s.col_width() + s.gap)
    }
    fn push(&mut self, f: Frag) {
        self.pages.last_mut().unwrap().frags.push(f)
    }
    fn next_section(&mut self) {
        if self.sec + 1 >= self.secs.len() {
            return;
        }
        self.sec += 1;
        let s = self.s();
        let p = self.pages.last().unwrap();
        if s.kind == SectionBreak::Continuous && (p.w - s.w).abs() < 1. && (p.h - s.h).abs() < 1. {
            self.y = self.y.max(self.low);
            self.top = self.y;
            self.low = self.y;
            self.col = 0;
            // The next full page belongs to this section.
            self.sec_first = if s.page_start.is_some() || s.first {
                self.pages.len()
            } else {
                usize::MAX
            }
        } else {
            let odd = self.number % 2 == 1;
            if (s.kind == SectionBreak::Odd && !odd && s.page_start.is_none())
                || (s.kind == SectionBreak::Even && odd)
            {
                // Next page already has the right parity.
            } else if matches!(s.kind, SectionBreak::Odd | SectionBreak::Even)
                && s.page_start.is_none()
            {
                self.sec_first = usize::MAX;
                self.new_page()
            }
            self.sec_first = self.pages.len();
            self.new_page();
            self.hard = true
        }
    }
    /// Places a block and returns the page where it starts.
    fn block(&mut self, i: usize) -> usize {
        let b = &self.d.body[i];
        let w = self.s().col_width();
        let path = vec![i as u32];
        let at;
        match b {
            Block::Para(p) => {
                at = self.para(i, p, w, path);
                if p.fmt.section.is_some() {
                    self.next_section()
                }
            }
            Block::Table(t) => {
                let m = self
                    .e
                    .table(self.d, t, w, &path, Story::Body, self.labels, self.notes);
                at = self.table(m, path)
            }
            Block::Raw(r) => {
                if !r.text.is_empty() {
                    if self.y + 34. > self.bottom {
                        self.next_col()
                    }
                    let r2 = rect(self.col_x(), self.y + 3., w.min(320.), 28.);
                    self.push(Frag {
                        story: Story::Body,
                        kind: FragKind::Raw {
                            r: r2,
                            b: r.clone(),
                        },
                    });
                    self.y += 34.;
                    self.fresh = false
                }
                at = self.pages.len() - 1
            }
        }
        at
    }
    fn measured(&mut self, p: &Arc<Para>, w: f32, path: &Path, avoid: &[Rect]) -> Rc<ParaM> {
        let l = if self.labels.is_empty() {
            None
        } else {
            self.labels.get(&(Story::Body, path.clone()))
        };
        self.e.para(self.d, p, w, l, &None, self.notes, avoid)
    }
    /// Height that has to stay together from block `i`: headings and the start of what follows.
    fn keep(&mut self, i: usize, w: f32) -> f32 {
        let mut h = 0.;
        for k in i..(i + 12).min(self.d.body.len()) {
            match &self.d.body[k] {
                Block::Para(p) => {
                    let m = self.measured(p, w, &vec![k as u32], &[]);
                    if k > i {
                        h += m.res.before
                    }
                    if !m.res.keep_next {
                        let n = if m.res.keep_lines || m.lines.len() <= 3 {
                            m.lines.len()
                        } else {
                            2
                        };
                        return h + m.lines[..n].iter().map(|l| l.h).sum::<f32>();
                    }
                    h += m.height + m.res.after
                }
                Block::Table(t) => {
                    let m = self.e.table(
                        self.d,
                        t,
                        w,
                        &vec![k as u32],
                        Story::Body,
                        self.labels,
                        self.notes,
                    );
                    return h + m.rows.first().map_or(0., |r| r.h);
                }
                Block::Raw(_) => return h,
            }
        }
        h
    }
    fn para(&mut self, i: usize, p: &Arc<Para>, w: f32, path: Path) -> usize {
        let mut m = self.measured(p, w, &path, &[]);
        let web = self.e.web.is_some();
        if m.res.break_before && !web && !(self.fresh && self.col == 0) {
            self.new_page();
            self.hard = true
        }
        let near = |k: Option<usize>| match k.and_then(|k| self.d.body.get(k)) {
            Some(Block::Para(q)) => Some(q),
            _ => None,
        };
        let (prev, next) = (near(i.checked_sub(1)), near(Some(i + 1)));
        let same = |q: Option<&Arc<Para>>| q.is_some_and(|q| q.fmt.style_id() == p.fmt.style_id());
        let (mut before, mut after) = (m.res.before, m.res.after);
        if m.res.contextual {
            if same(prev) {
                before = 0.
            }
            if same(next) {
                after = 0.
            }
        }
        let bordered = |q: Option<&Arc<Para>>| {
            m.res.borders.is_some() && q.is_some_and(|q| self.d.resolve(q).borders == m.res.borders)
        };
        let join = (bordered(prev), bordered(next));
        if self.fresh && !self.hard {
            before = 0.
        }
        if m.res.keep_next && !self.fresh {
            let h = before + self.keep(i, w);
            if self.y + h > self.bottom && h < self.bottom - self.top {
                self.next_col();
                before = 0.
            }
        }
        self.y += before;
        let x = self.col_x();
        // A paragraph that starts below the last line goes to the next column before its floats are placed.
        let head = m.lines.first().map_or(0., |l| l.h);
        if !self.fresh && self.y + head > self.bottom {
            self.next_col()
        }
        let x = if self.fresh { self.col_x() } else { x };
        for (byte, id) in m.floats.clone() {
            let Some(pic) = self.d.picture(id) else {
                continue;
            };
            let s = self.s();
            let margin = rect(
                s.margin[3],
                self.pages.last().unwrap().sec.margin[0],
                s.text_width(),
                (s.h - s.margin[0] - s.margin[2]).max(1.),
            );
            let mut r = place(pic, rect(0., 0., s.w, s.h), margin, pt(x, self.y), w);
            if matches!(pic.wrap, ImgWrap::Square | ImgWrap::TopBottom) {
                if pic.y.0 == Anchor::Text
                    && r.bottom() > self.bottom
                    && !self.fresh
                    && pic.h < self.bottom - self.top
                {
                    // A picture that does not fit takes its paragraph to the next page.
                    self.next_col();
                    r.y = self.y
                }
                self.avoid.push(if pic.wrap == ImgWrap::TopBottom {
                    rect(0., r.y - 2., s.w, r.h + 4.)
                } else {
                    r.inset(-9., -2.)
                })
            }
            self.push(Frag {
                story: Story::Body,
                kind: FragKind::Float {
                    r,
                    id,
                    path: path.clone(),
                    byte,
                },
            })
        }
        let x = self.col_x();
        let y0 = self.y;
        let span = rect(x, y0, w, m.height + 400.);
        let avoid: Vec<Rect> = self
            .avoid
            .iter()
            .filter(|r| r.overlaps(&span))
            .map(|r| r.offset(-x, -y0))
            .collect();
        if !avoid.is_empty() {
            m = self.measured(p, w, &path, &avoid)
        }
        let start = self.pages.len() - 1;
        let n = m.lines.len();
        let mut a = 0;
        while a < n {
            let shift = m.lines[a].y;
            // The first piece keeps gaps that floats made above it.
            let origin = if a == 0 { self.y } else { self.y - shift };
            let mut k = a;
            let mut notes_h = 0.;
            let mut brk = false;
            while k < n {
                let l = &m.lines[k];
                let mut extra = 0.;
                for (_, id) in m.notes.iter().filter(|x| l.range.contains(&x.0)) {
                    if !self.note_ids.contains(id) {
                        let w = self.s().text_width();
                        extra += self
                            .e
                            .column(self.d, Story::Note(*id), w, &None, self.labels, self.notes)
                            .1
                            + if self.note_h + notes_h == 0. { 10. } else { 0. }
                    }
                }
                if origin + l.y + l.h > self.bottom - notes_h - extra + 0.5 {
                    break;
                }
                notes_h += extra;
                k += 1;
                if l.page_break && !web {
                    brk = true;
                    break;
                }
            }
            if !brk && k < n {
                if m.res.keep_lines && !self.fresh && a == 0 && m.height < self.bottom - self.top {
                    k = a
                } else if m.res.widow {
                    if n - k == 1 && k > a {
                        k -= 1
                    }
                    if k == a + 1 && a == 0 && n > 1 {
                        k = a
                    }
                }
                if k == a && self.fresh {
                    k = a + 1
                }
            }
            if k > a {
                self.bottom -= notes_h;
                self.note_h += notes_h;
                for (_, id) in m
                    .notes
                    .iter()
                    .filter(|x| m.lines[a..k].iter().any(|l| l.range.contains(&x.0)))
                {
                    if !self.note_ids.contains(id) {
                        self.note_ids.push(*id)
                    }
                }
                self.push(Frag {
                    story: Story::Body,
                    kind: FragKind::Lines {
                        m: m.clone(),
                        path: path.clone(),
                        x: self.col_x(),
                        y: origin,
                        lines: a..k,
                        join,
                    },
                });
                let l = &m.lines[k - 1];
                self.y = origin + l.y + l.h;
                self.fresh = false;
                self.low = self.low.max(self.y)
            }
            a = k;
            if brk {
                self.new_page();
                self.hard = true
            } else if a < n {
                self.next_col()
            }
        }
        if !self.fresh {
            self.y += after
        }
        // The paragraph may have moved on before its first line.
        let first = self
            .pages
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, q)| {
                q.frags
                    .iter()
                    .any(|f| matches!(&f.kind, FragKind::Lines{path: x, ..} if *x == path))
            })
            .map_or(start, |x| x.0);
        self.low = self.low.max(self.y);
        first
    }
    fn table(&mut self, m: Rc<TableM>, path: Path) -> usize {
        let heads =
            m.t.rows
                .iter()
                .take_while(|r| r.header)
                .count()
                .min(m.rows.len().saturating_sub(1));
        let head_h: f32 = m.rows[..heads].iter().map(|r| r.h).sum();
        let mut start = None;
        for r in 0..m.rows.len() {
            let h = m.rows[r].h;
            if self.y + h > self.bottom + 0.5 && h <= self.bottom - self.top - head_h && !self.fresh
            {
                self.next_col();
                self.repeat(&m, heads, r, &path)
            }
            start.get_or_insert(self.pages.len() - 1);
            let x = self.col_x() + m.x;
            if self.y + h <= self.bottom + 0.5 {
                self.row(&m, r, &path, x, (0., f32::MAX), h);
                continue;
            }
            // Taller than a page: cut between lines.
            let mut from = 0.;
            for _ in 0..500 {
                let room = self.bottom - self.y;
                let mut to = from + room;
                if to < h {
                    for c in &m.rows[r].cells {
                        for (_, top, b) in &c.blocks {
                            to = cut(b, *top, from, to)
                        }
                    }
                    if to <= from + 1. {
                        if !self.fresh {
                            self.next_col();
                            self.repeat(&m, heads, r, &path);
                            continue;
                        }
                        to = from + room
                    }
                }
                let to = to.min(h);
                let x = self.col_x() + m.x;
                self.row(
                    &m,
                    r,
                    &path,
                    x,
                    (from, if to >= h { f32::MAX } else { to }),
                    to - from,
                );
                from = to;
                if from >= h - 0.5 {
                    break;
                }
                self.next_col();
                self.repeat(&m, heads, r, &path)
            }
        }
        self.low = self.low.max(self.y);
        start.unwrap_or(self.pages.len() - 1)
    }
    fn row(&mut self, m: &Rc<TableM>, r: usize, path: &Path, x: f32, part: (f32, f32), h: f32) {
        let y = self.y;
        let mut v = vec![];
        emit_row(self.d, m, r, Story::Body, path, x, y, part, &mut v);
        self.pages.last_mut().unwrap().frags.append(&mut v);
        self.y += h;
        self.fresh = false
    }
    fn repeat(&mut self, m: &Rc<TableM>, heads: usize, r: usize, path: &Path) {
        if r >= heads {
            for k in 0..heads {
                let x = self.col_x() + m.x;
                self.row(m, k, path, x, (0., f32::MAX), m.rows[k].h)
            }
        }
    }
}
/// Moves a cut up to the top of any line it would cross.
fn cut(b: &BlockM, y: f32, from: f32, mut to: f32) -> f32 {
    match b {
        BlockM::Para(m) => {
            for l in &m.lines {
                let (a, e) = (y + l.y, y + l.y + l.h);
                if a >= from && a < to && e > to {
                    to = a
                }
            }
        }
        BlockM::Table(m) => {
            let mut a = y;
            for r in &m.rows {
                if a >= from && a < to && a + r.h > to {
                    to = a
                }
                a += r.h
            }
        }
        BlockM::Raw(_, h) => {
            if y >= from && y < to && y + h > to {
                to = y
            }
        }
    }
    to
}
impl Pages {
    pub fn height(&self) -> f32 {
        self.list.last().map_or(0., |p| p.y + p.h)
    }
    pub fn width(&self) -> f32 {
        self.list.iter().map(|p| p.w).fold(0., f32::max)
    }
    pub fn page_at(&self, y: f32) -> usize {
        self.list
            .partition_point(|p| p.y + p.h + GAP / 2. < y)
            .min(self.list.len().saturating_sub(1))
    }
    /// Page and box of a caret. `near` picks the page for repeated headers and footers.
    pub fn caret(
        &self,
        e: &mut Engine,
        d: &Doc,
        story: Story,
        at: &At,
        near: usize,
    ) -> Option<(usize, Rect)> {
        let find = |v: &[Frag]| {
            v.iter().find_map(|f| match &f.kind {
                FragKind::Lines {
                    m,
                    path,
                    x,
                    y,
                    lines,
                    ..
                } if f.story == story && *path == at.path => lines
                    .contains(&m.line_of(at.byte))
                    .then(|| m.caret(d, at.byte).offset(*x, *y)),
                _ => None,
            })
        };
        match story {
            Story::Hf(id) => {
                let has = |i: &usize| {
                    let p = &self.list[*i];
                    p.header == Some(id) || p.footer == Some(id)
                };
                let i = Some(near)
                    .filter(|i| *i < self.list.len() && has(i))
                    .or_else(|| (0..self.list.len()).find(has))?;
                find(&e.hf(d, self, i)).map(|r| (i, r))
            }
            Story::Body => {
                let first = *self.index.get(*at.path.first()? as usize)? as usize;
                (first..self.list.len())
                    .take(400)
                    .find_map(|i| find(&self.list[i].frags).map(|r| (i, r)))
            }
            Story::Note(_) => {
                (0..self.list.len()).find_map(|i| find(&self.list[i].frags).map(|r| (i, r)))
            }
        }
    }
    /// Nearest text position on a page in one story.
    pub fn hit(&self, d: &Doc, frags: &[Frag], story: Story, p: Point) -> Option<At> {
        // A cell under the pointer limits the search to its content.
        let mut scope: Option<Path> = None;
        for f in frags.iter().filter(|f| f.story == story) {
            if let FragKind::Cell {
                path, row, cell, r, ..
            } = &f.kind
            {
                if r.contains(p) && scope.as_ref().is_none_or(|s| path.len() > s.len()) {
                    let mut q = path.clone();
                    q.extend([*row as u32, *cell as u32]);
                    scope = Some(q)
                }
            }
        }
        let mut best: Option<(f32, At)> = None;
        for f in frags.iter().filter(|f| f.story == story) {
            if let FragKind::Lines {
                m,
                path,
                x,
                y,
                lines,
                ..
            } = &f.kind
            {
                if scope.as_ref().is_some_and(|s| !path.starts_with(s)) {
                    continue;
                }
                let r = f.rect();
                let dy = (r.y - p.y).max(p.y - r.bottom()).max(0.);
                let dx = (r.x - p.x).max(p.x - r.right()).max(0.);
                let score = dy * 4. + dx;
                if best.as_ref().is_none_or(|b| score < b.0) {
                    let k = lines
                        .clone()
                        .find(|k| p.y < y + m.lines[*k].y + m.lines[*k].h)
                        .unwrap_or(lines.end - 1);
                    best = Some((
                        score,
                        At {
                            path: path.clone(),
                            byte: m.hit(d, k, p.x - x),
                        },
                    ))
                }
            }
        }
        best.map(|b| b.1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn doc(v: Vec<Para>) -> Doc {
        let mut d = Doc::blank(false);
        d.body = Arc::new(v.into_iter().map(|p| Block::Para(Arc::new(p))).collect());
        d
    }
    fn p(d: &Doc, s: &str, f: PFmt) -> Para {
        Para::new(s, d.styles.base(f.style_id(), false).clone(), f)
    }
    fn lines(g: &Pages) -> Vec<(usize, u32, Range<usize>)> {
        g.list
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                p.frags.iter().filter_map(move |f| match &f.kind {
                    FragKind::Lines { path, lines, .. } => Some((i, path[0], lines.clone())),
                    _ => None,
                })
            })
            .collect()
    }
    #[test]
    fn breaks_and_keeps() {
        let b = Doc::blank(false);
        let long = "word ".repeat(400);
        let d = doc(vec![
            p(&b, "one\u{c}two", PFmt::default()),
            p(&b, "x\u{c}", PFmt::default()),
            p(&b, &long, PFmt::default()),
            p(&b, &long, PFmt::default()),
        ]);
        let g = Engine::default().run(&d, None, 0.);
        let l = lines(&g);
        assert_eq!(&l[..3], &[(0, 0, 0..1), (1, 0, 1..2), (1, 1, 0..1)]);
        assert_eq!(l[3].0, 2);
        // No single line is left behind or carried over.
        for w in l[3..].windows(2) {
            if w[0].1 == w[1].1 {
                assert!(w[0].2.len() > 1 && w[1].2.len() > 1, "{l:?}")
            }
        }
        // A heading moves with the text after it.
        let mut v: Vec<Para> = (0..22).map(|_| p(&b, "line", PFmt::default())).collect();
        for n in 0..12 {
            v.insert(0, p(&b, "line", PFmt::default()));
            let mut w = v.clone();
            w.push(p(
                &b,
                "Heading",
                PFmt {
                    style: Some("Heading1".into()),
                    ..Default::default()
                },
            ));
            w.push(p(&b, "after after", PFmt::default()));
            let g = Engine::default().run(&doc(w), None, 0.);
            let l = lines(&g);
            let k = l.len();
            assert_eq!(l[k - 1].0, l[k - 2].0, "{n}")
        }
    }
    #[test]
    fn indents_tabs_and_rtl() {
        let b = Doc::blank(false);
        let d = doc(vec![
            p(
                &b,
                &"word ".repeat(60),
                PFmt {
                    first: Some(40.),
                    ..Default::default()
                },
            ),
            p(
                &b,
                "a\tb",
                PFmt {
                    tabs: Some(Arc::new([Tab {
                        at: 400.,
                        kind: TabKind::End,
                        leader: '.',
                    }])),
                    ..Default::default()
                },
            ),
            p(&b, "مرحبا بالعالم", PFmt::default()),
        ]);
        let g = Engine::default().run(&d, None, 0.);
        let m = |i: usize| match &g.list[0].frags[i].kind {
            FragKind::Lines { m, .. } => m.clone(),
            _ => panic!(),
        };
        let a = m(0);
        assert!(a.caret(&d, 0).x > 39. && a.lines.len() > 2);
        assert!(a.caret(&d, a.lines[1].range.start).x < 1.);
        assert_eq!(a.lines.last().unwrap().range.end, a.para.len());
        let t = m(1);
        assert!((t.caret(&d, 3).x - 400.).abs() < 2., "{:?}", t.caret(&d, 3));
        let r = m(2);
        assert!(r.res.rtl && r.caret(&d, 0).x > r.width - 2.);
        assert_eq!(r.hit(&d, 0, 0.), r.para.len());
    }
    #[test]
    fn large_document_is_incremental() {
        let b = Doc::blank(false);
        let text = "The quick brown fox jumps over the lazy dog and keeps going. النص العربي هنا. "
            .repeat(6);
        let mut d = doc((0..2600).map(|_| p(&b, &text, PFmt::default())).collect());
        let mut e = Engine::default();
        let t = Instant::now();
        let g = e.run(&d, None, 0.);
        let first = t.elapsed();
        assert!(g.list.len() > 300, "{}", g.list.len());
        let mut worst = std::time::Duration::ZERO;
        for i in 0..20 {
            para_mut(Arc::make_mut(&mut d.body), &[1300])
                .unwrap()
                .insert(i, "x", &b.styles.fallback.latin);
            let t = Instant::now();
            e.run(&d, None, 0.);
            worst = worst.max(t.elapsed())
        }
        println!("{} pages: first {first:?}, edit {worst:?}", g.list.len());
        assert!(worst.as_millis() < 400);
        // A deadline returns what is ready.
        let part = Engine::default().run(&d, Some(Instant::now()), 3000.);
        assert!(!part.complete && part.height() >= 3000.);
    }
}
