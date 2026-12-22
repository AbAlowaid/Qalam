//! Rich Text Format, read and written, with right-to-left paragraphs and Arabic code pages.
use crate::{build::*, fonts, model::*, ops};
use std::{collections::HashMap, fmt::Write as _, sync::Arc};
use warraq_ui::{
    text::{Align, Style},
    theme::*,
};
#[derive(Clone, Default)]
struct Ch {
    font: Option<u32>,
    afont: Option<u32>,
    size: Option<f32>,
    asize: Option<f32>,
    bold: bool,
    abold: bool,
    italic: bool,
    aitalic: bool,
    under: bool,
    strike: bool,
    hidden: bool,
    color: usize,
    back: usize,
    script: i8,
    /// Which half the following properties set, and whether the run ended right to left.
    assoc_seen: bool,
    rtl: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Dest {
    Text,
    Skip,
    Fonts,
    Colors,
    Styles,
    Instr,
    Pict,
    ListTable,
    LevelText,
    Overrides,
}
#[derive(Clone)]
struct State {
    ch: Ch,
    f: PFmt,
    style: u32,
    table: bool,
    uc: usize,
    dest: Dest,
    link: Option<Arc<str>>,
    /// Set by `\*`: skip the group when its keyword is unknown.
    star: bool,
    end: Option<End>,
}
#[derive(Clone, Copy, PartialEq)]
enum End {
    Field,
    Instr,
    Pict,
    Hf(bool, usize),
    Note,
    Font,
    Style,
    List,
}
#[derive(Default)]
struct Sink {
    blocks: Vec<Block>,
    para: Option<Para>,
    rows: Vec<RowDef>,
    cells: Vec<Vec<Block>>,
    cell: Vec<Block>,
    defs: Vec<CellDef>,
    next: CellDef,
    left: f32,
    header: bool,
    rtl: bool,
}
#[derive(Clone, Default)]
struct CellDef {
    x: f32,
    vstart: bool,
    vcont: bool,
    hcont: bool,
    shade: usize,
    valign: u8,
    edges: [Option<(LineKind, f32, usize)>; 4],
}
struct RowDef {
    cells: Vec<Vec<Block>>,
    defs: Vec<CellDef>,
    left: f32,
    header: bool,
    rtl: bool,
}
#[derive(Default, Clone)]
struct ListDef {
    id: i32,
    levels: Vec<Level>,
}
#[derive(Default)]
struct Pict {
    hex: Vec<u8>,
    half: Option<u8>,
    goal: (f32, f32),
    scale: (f32, f32),
    ok: bool,
}
struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    d: Doc,
    stack: Vec<State>,
    st: State,
    sinks: Vec<Sink>,
    ansi: u32,
    fonts: HashMap<u32, (String, u32)>,
    font: (u32, u32, String),
    colors: Vec<Option<Color>>,
    rgb: (Option<u8>, Option<u8>, Option<u8>),
    styles: HashMap<u32, Arc<str>>,
    style: (u32, String),
    bytes: Vec<u8>,
    high: Option<u16>,
    skip: usize,
    instr: String,
    fields: Vec<String>,
    pict: Pict,
    lists: Vec<ListDef>,
    over: HashMap<i32, i32>,
    over_id: i32,
    nums: HashMap<i32, u32>,
    ls: i32,
    pn: Option<&'static str>,
    pn_num: HashMap<&'static str, u32>,
    level: Vec<u8>,
    hf: [Option<Vec<Block>>; 6],
    border: Option<usize>,
    border_cell: bool,
    pub lost: Vec<(&'static str, &'static str)>,
}
fn cp_of(charset: u32, ansi: u32) -> u32 {
    match charset {
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => ansi,
    }
}
pub type Lost = Vec<(&'static str, &'static str)>;
pub fn read(b: &[u8], ar: bool) -> Result<(Doc, Lost), String> {
    if !b.starts_with(b"{\\rtf") {
        return Err("not an RTF file".into());
    }
    let mut d = Doc::blank(ar);
    d.styles = Arc::new({
        let mut s = Styles::builtin("Times New Roman", 12., 1., 0.);
        if let Some(n) = s.defs.first_mut() {
            n.p.line = None
        }
        s.rebuild();
        s
    });
    d.section = Arc::new(Section {
        w: 816.,
        h: 1056.,
        margin: [96., 120., 96., 120.],
        ..Default::default()
    });
    let st = State {
        ch: Ch::default(),
        f: PFmt::default(),
        style: 0,
        table: false,
        uc: 1,
        dest: Dest::Text,
        link: None,
        star: false,
        end: None,
    };
    let mut r = Reader {
        b,
        i: 0,
        d,
        stack: vec![],
        st,
        sinks: vec![Sink::default()],
        ansi: 1252,
        fonts: HashMap::new(),
        font: (0, 0, String::new()),
        colors: vec![],
        rgb: (None, None, None),
        styles: HashMap::new(),
        style: (0, String::new()),
        bytes: vec![],
        high: None,
        skip: 0,
        instr: String::new(),
        fields: vec![],
        pict: Pict::default(),
        lists: vec![],
        over: HashMap::new(),
        over_id: 0,
        nums: HashMap::new(),
        ls: 0,
        pn: None,
        pn_num: HashMap::new(),
        level: vec![],
        hf: Default::default(),
        border: None,
        border_cell: false,
        lost: vec![],
    };
    r.run();
    while r.sinks.len() > 1 {
        r.sinks.pop();
    }
    r.end_doc();
    Ok((r.d, r.lost))
}
impl Reader<'_> {
    fn run(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            self.i += 1;
            match c {
                b'{' => {
                    self.flush();
                    if self.stack.len() < 500 {
                        let mut s = self.st.clone();
                        std::mem::swap(&mut s, &mut self.st);
                        self.stack.push(s);
                        self.st.end = None;
                        self.st.star = false
                    } else {
                        return;
                    }
                }
                b'}' => {
                    self.flush();
                    self.close();
                    match self.stack.pop() {
                        Some(s) => self.st = s,
                        None => return,
                    }
                    if self.stack.is_empty() {
                        return;
                    }
                }
                b'\\' => self.control(),
                b'\r' | b'\n' => {}
                c => self.byte(c),
            }
        }
        self.flush()
    }
    fn byte(&mut self, c: u8) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        match self.st.dest {
            Dest::Skip => {}
            Dest::Pict => {
                if let Some(v) = (c as char).to_digit(16) {
                    match self.pict.half.take() {
                        Some(h) => self.pict.hex.push(h << 4 | v as u8),
                        None => self.pict.half = Some(v as u8),
                    }
                }
            }
            Dest::LevelText => self.level.push(c),
            Dest::Colors if c == b';' => {
                let (r, g, b) = std::mem::take(&mut self.rgb);
                self.colors.push(match (r, g, b) {
                    (None, None, None) => None,
                    (r, g, b) => Some(rgb((r.unwrap_or(0) as u32) << 16
                        | (g.unwrap_or(0) as u32) << 8
                        | b.unwrap_or(0) as u32)),
                })
            }
            _ => self.bytes.push(c),
        }
    }
    /// Bytes gathered in one font become text.
    fn flush(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let b = std::mem::take(&mut self.bytes);
        let ch = &self.st.ch;
        let font = if ch.rtl || ch.font.is_none() {
            ch.font.or(ch.afont)
        } else {
            ch.font
        };
        let cp = match self.st.dest {
            Dest::Fonts => cp_of(self.font.1, self.ansi),
            _ => font
                .and_then(|f| self.fonts.get(&f))
                .map_or(self.ansi, |f| cp_of(f.1, self.ansi)),
        };
        let s = if b.is_ascii() {
            String::from_utf8_lossy(&b).into_owned()
        } else {
            codepage(&b, cp)
        };
        self.text(&s)
    }
    fn text(&mut self, s: &str) {
        match self.st.dest {
            Dest::Fonts => self.font.2.push_str(s),
            Dest::Styles => self.style.1.push_str(s),
            Dest::Instr => self.instr.push_str(s),
            Dest::Text => {
                if self.st.ch.hidden {
                    return;
                }
                let s: String = s
                    .chars()
                    .filter(|c| (!c.is_control() || matches!(*c, '\t' | PAGE_BREAK)) && *c != OBJ)
                    .collect();
                self.put(&s, 0)
            }
            _ => {}
        }
    }
    fn put(&mut self, s: &str, object: u32) {
        let mut p = self.open();
        let ch = self.st.ch.clone();
        let link = self.st.link.clone();
        let look = |x: &mut Style, cs: bool| {
            // Associated properties describe the script the run direction does not cover.
            let plain = !ch.assoc_seen || cs == ch.rtl;
            let (font, size, bold, italic) = if plain {
                (ch.font, ch.size, ch.bold, ch.italic)
            } else {
                (
                    ch.afont.or(ch.font),
                    ch.asize.or(ch.size),
                    ch.abold,
                    ch.aitalic,
                )
            };
            if let Some(f) = font
                .and_then(|f| self.fonts.get(&f))
                .and_then(|f| fonts::clean(&f.0))
            {
                x.family = f
            }
            if let Some(v) = size {
                x.size = v
            }
            x.weight = if bold { 700 } else { 400 };
            x.italic = italic;
            x.underline = ch.under;
            x.strike = ch.strike;
            x.script = ch.script;
            x.color = self
                .colors
                .get(ch.color)
                .copied()
                .flatten()
                .filter(|c| *c != Color::BLACK);
            x.highlight = self
                .colors
                .get(ch.back)
                .copied()
                .flatten()
                .filter(|_| ch.back > 0);
            x.link = link.clone();
            x.object = object
        };
        let mut at = 0;
        for (n, cs) in split_scripts(s, p.fmt.rtl.unwrap_or(self.d.rtl)) {
            let mut x = self.d.styles.base(p.fmt.style_id(), cs).clone();
            look(&mut x, cs);
            p.push(&s[at..at + n], x);
            at += n
        }
        self.sinks.last_mut().unwrap().para = Some(p)
    }
    fn open(&mut self) -> Para {
        if let Some(p) = self.sinks.last_mut().unwrap().para.take() {
            return p;
        }
        empty(&self.d, self.st.f.clone())
    }
    /// Ends the paragraph. Formatting comes from the state at its end.
    fn par(&mut self, cell: bool) {
        let mut f = self.st.f.clone();
        if let Some(id) = self.styles.get(&self.st.style) {
            f.style = Some(id.clone());
        }
        if self.ls > 0 || self.pn.is_some() {
            let lvl = f.list.map_or(0, |l| l.lvl);
            f.list = self.list().map(|num| ListRef { num, lvl });
            f.start = None;
            f.first = None
        } else {
            f.list = None
        }
        let mut p = self.open();
        if p.is_empty() {
            let mut q = empty(&self.d, f.clone());
            if let Some(v) = self.st.ch.size {
                q.runs[0].1.size = v
            }
            p = q
        }
        f.section = None;
        p.fmt = f;
        let b = Block::Para(Arc::new(p));
        let table = self.st.table || cell;
        if !table {
            self.end_table()
        }
        let s = self.sinks.last_mut().unwrap();
        if table {
            s.cell.push(b)
        } else {
            s.blocks.push(b)
        }
        if cell {
            let c = std::mem::take(&mut s.cell);
            s.cells.push(c)
        }
    }
    fn list(&mut self) -> Option<u32> {
        if let Some(k) = self.pn {
            if let Some(id) = self.pn_num.get(k) {
                return Some(*id);
            }
            let id = add_list(&mut self.d, k);
            self.pn_num.insert(k, id);
            return Some(id);
        }
        if let Some(id) = self.nums.get(&self.ls) {
            return Some(*id);
        }
        let list = self.over.get(&self.ls)?;
        let def = self.lists.iter().find(|l| l.id == *list)?.clone();
        if def.levels.is_empty() {
            return None;
        }
        let id = add_list(&mut self.d, "number");
        let mut levels = new_levels("number");
        for (a, b) in levels.iter_mut().zip(def.levels) {
            *a = b
        }
        if let Some(n) = Arc::make_mut(&mut self.d.nums).last_mut() {
            n.levels = levels
        }
        self.nums.insert(self.ls, id);
        Some(id)
    }
    fn row(&mut self) {
        let s = self.sinks.last_mut().unwrap();
        if s.cells.is_empty() || s.rows.len() >= 20000 {
            s.cells.clear();
            return;
        }
        s.rows.push(RowDef {
            cells: std::mem::take(&mut s.cells),
            defs: s.defs.clone(),
            left: s.left,
            header: s.header,
            rtl: s.rtl,
        })
    }
    fn end_table(&mut self) {
        let rows = {
            let s = self.sinks.last_mut().unwrap();
            let stray = std::mem::take(&mut s.cell);
            if s.rows.is_empty() {
                // Text of a table that never closed is still text.
                let cells = std::mem::take(&mut s.cells);
                s.blocks.extend(cells.into_iter().flatten());
                s.blocks.extend(stray);
                return;
            }
            s.cells.clear();
            std::mem::take(&mut s.rows)
        };
        let mut xs: Vec<f32> = vec![];
        for r in &rows {
            xs.push(r.left);
            xs.extend(r.defs.iter().map(|d| d.x))
        }
        xs.sort_by(f32::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1.5);
        if xs.len() < 2 || xs.len() > 200 {
            let s = self.sinks.last_mut().unwrap();
            s.blocks
                .extend(rows.into_iter().flat_map(|r| r.cells).flatten());
            return;
        }
        let near = |x: f32| {
            let i = xs.partition_point(|v| *v < x - 1.5);
            i.min(xs.len() - 1)
        };
        let st = self.d.styles.fallback.latin.clone();
        let mut t = ops::new_table(1, 1, 100., &st, rows[0].rtl);
        let proto = t.rows[0].cells[0].clone();
        let blank = Cell {
            borders: [NO_EDGE; 4],
            ..proto
        };
        t.cols = xs.windows(2).map(|w| (w[1] - w[0]).max(4.)).collect();
        t.indent = xs[0].max(0.);
        t.pad = [0., 7.2, 0., 7.2];
        t.rows.clear();
        for r in rows {
            let mut cells: Vec<Cell> = vec![];
            let mut g = near(r.left);
            if g > 0 {
                cells.push(Cell {
                    span: g,
                    ..blank.clone()
                })
            }
            for (i, d) in r.defs.iter().enumerate() {
                let e = near(d.x).max(g + 1).min(xs.len() - 1);
                if e <= g {
                    break;
                }
                let mut blocks = r.cells.get(i).cloned().unwrap_or_default();
                if d.hcont && !cells.is_empty() {
                    let c = cells.last_mut().unwrap();
                    c.span += e - g;
                    g = e;
                    continue;
                }
                if blocks.is_empty() || d.vcont {
                    blocks = blank.blocks.clone()
                }
                let edge = |k: usize| {
                    d.edges[k].map_or(NO_EDGE, |(kind, w, c)| Edge {
                        kind,
                        w: w.max(0.6),
                        color: self
                            .colors
                            .get(c)
                            .copied()
                            .flatten()
                            .unwrap_or(Color::BLACK),
                    })
                };
                cells.push(Cell {
                    span: e - g,
                    merge: match (d.vstart, d.vcont) {
                        (_, true) => VMerge::Continue,
                        (true, _) => VMerge::Start,
                        _ => VMerge::None,
                    },
                    blocks,
                    shade: self
                        .colors
                        .get(d.shade)
                        .copied()
                        .flatten()
                        .filter(|_| d.shade > 0),
                    borders: [edge(0), edge(1), edge(2), edge(3)],
                    valign: d.valign,
                    src: None,
                });
                g = e
            }
            if g < xs.len() - 1 {
                cells.push(Cell {
                    span: xs.len() - 1 - g,
                    ..blank.clone()
                })
            }
            t.rows.push(Row {
                cells,
                height: 0.,
                exact: false,
                header: r.header,
                src: None,
            })
        }
        ops::normalize(&mut t);
        self.sinks
            .last_mut()
            .unwrap()
            .blocks
            .push(Block::Table(Arc::new(t)))
    }
    fn finish(&mut self) -> Vec<Block> {
        if self.sinks.last().is_some_and(|s| s.para.is_some()) {
            self.par(false)
        }
        self.end_table();
        let mut v = std::mem::take(&mut self.sinks.last_mut().unwrap().blocks);
        if !matches!(v.last(), Some(Block::Para(_))) {
            v.push(text_para(&self.d, PFmt::default(), ""))
        }
        v
    }
    fn end_doc(&mut self) {
        let v = self.finish();
        self.d.body = Arc::new(v);
        // Mostly right-to-left paragraphs make a right-to-left document.
        let (mut r, mut all) = (0, 0);
        each_para(&self.d.body, &mut vec![], &mut |_, p| {
            if !p.is_empty() {
                all += 1;
                r += (p.fmt.rtl == Some(true)) as usize
            }
        });
        if all > 0 {
            self.d.rtl = r * 2 > all;
            self.d.ar = self.d.rtl
        }
        let s = Arc::make_mut(&mut self.d.section);
        s.rtl = self.d.rtl;
        s.first |= self.hf[1].is_some() || self.hf[4].is_some();
        let mut parts = vec![];
        for (i, b) in std::mem::take(&mut self.hf).into_iter().enumerate() {
            let Some(blocks) = b else { continue };
            let slot = if i < 3 { &mut s.header } else { &mut s.footer };
            slot[i % 3] = Some(parts.len() as u32);
            parts.push(Arc::new(HfPart {
                blocks,
                path: None,
                edited: true,
            }))
        }
        self.d.hf = Arc::new(parts)
    }
    fn close(&mut self) {
        match self.st.end {
            Some(End::Font) => {
                let n = std::mem::take(&mut self.font.2);
                let n = n.trim_end_matches(';').trim().to_owned();
                if !n.is_empty() {
                    self.fonts.insert(self.font.0, (n, self.font.1));
                }
            }
            Some(End::Style) => {
                let n = std::mem::take(&mut self.style.1).to_lowercase();
                let n = n.trim().trim_end_matches(';');
                let id = match n {
                    "heading 1" => "Heading1",
                    "heading 2" => "Heading2",
                    "heading 3" => "Heading3",
                    "title" => "Title",
                    "subtitle" => "Subtitle",
                    "quote" => "Quote",
                    _ => "",
                };
                if !id.is_empty() {
                    self.styles.insert(self.style.0, id.into());
                }
            }
            Some(End::Instr) => {
                let s = std::mem::take(&mut self.instr);
                if let Some(f) = self.fields.last_mut() {
                    *f = s
                }
            }
            Some(End::Field) => {
                self.fields.pop();
            }
            Some(End::Pict) => self.picture(),
            Some(End::Hf(head, k)) => {
                let v = self.finish();
                self.sinks.pop();
                self.hf[k + if head { 0 } else { 3 }] = Some(v)
            }
            Some(End::Note) => {
                let blocks = self.finish();
                self.sinks.pop();
                let id = self.d.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                // The mark inside the note got a provisional id.
                Arc::make_mut(&mut self.d.notes).push(Arc::new(Note { id, blocks }));
                self.d.notes_edited = true;
                let o = self.d.intern(Obj::Footnote(id));
                let ch = std::mem::take(&mut self.st.ch);
                self.st.ch.script = 1;
                self.put("\u{fffc}", o);
                self.st.ch = ch
            }
            Some(End::List) => self.level_text(),
            None => {}
        }
    }
    fn level_text(&mut self) {
        let v = std::mem::take(&mut self.level);
        let mut s = String::new();
        let mut it = v.iter().skip(1);
        while let Some(&b) = it.next() {
            match b {
                0..=8 => {
                    let _ = write!(s, "%{}", b + 1);
                }
                0xff => {
                    // A code unit written as `\uN`.
                    let (a, b) = (it.next(), it.next());
                    if let (Some(a), Some(b)) = (a, b) {
                        if let Some(c) = char::from_u32((*a as u32) << 8 | *b as u32) {
                            s.push(if c as u32 >= 0xf000 { '•' } else { c })
                        }
                    }
                }
                b';' => {}
                b => s.push(b as char),
            }
        }
        if let Some(l) = self.lists.last_mut().and_then(|l| l.levels.last_mut()) {
            if &*l.fmt == "bullet" {
                l.text = match s.as_str() {
                    "\u{b7}" | "" => "•".into(),
                    "o" => "◦".into(),
                    "\u{a7}" => "▪".into(),
                    s => s.into(),
                }
            } else if !s.is_empty() {
                l.text = s
            }
        }
    }
    fn picture(&mut self) {
        let p = std::mem::take(&mut self.pict);
        let size = (p.goal.0 > 0. && p.goal.1 > 0.).then(|| {
            let k = |v: f32| if v > 0. { v / 100. } else { 1. };
            (p.goal.0 * k(p.scale.0), p.goal.1 * k(p.scale.1))
        });
        let w = self.d.section.text_width();
        match picture(p.hex, w, size, "").filter(|_| p.ok) {
            Some(x) => {
                let o = self.d.intern(Obj::Picture(x));
                self.put("\u{fffc}", o)
            }
            None => self.lose(
                "Pictures in Windows metafile format were left out.",
                "حُذفت الصور المخزنة بصيغة ملفات ويندوز التعريفية.",
            ),
        }
    }
    fn lose(&mut self, en: &'static str, ar: &'static str) {
        if !self.lost.contains(&(en, ar)) {
            self.lost.push((en, ar))
        }
    }
    fn control(&mut self) {
        let Some(&c) = self.b.get(self.i) else {
            return;
        };
        if !c.is_ascii_alphabetic() {
            self.i += 1;
            match c {
                b'\'' => {
                    let h = self.b.get(self.i..self.i + 2).and_then(|h| {
                        let d = |c: u8| (c as char).to_digit(16);
                        Some((d(h[0])? << 4 | d(h[1])?) as u8)
                    });
                    self.i += 2;
                    if let Some(h) = h {
                        if self.st.dest == Dest::Colors {
                            return;
                        }
                        self.byte(h)
                    }
                }
                b'*' => self.st.star = true,
                b'~' => self.symbol('\u{a0}'),
                b'_' => self.symbol('\u{2011}'),
                b'-' => self.symbol('\u{ad}'),
                b'\r' | b'\n' => self.word("par", None),
                c => self.byte(c),
            }
            return;
        }
        let s = self.i;
        while self.b.get(self.i).is_some_and(u8::is_ascii_alphabetic) && self.i - s < 40 {
            self.i += 1
        }
        let w = std::str::from_utf8(&self.b[s..self.i]).unwrap_or("");
        let n0 = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1
        }
        while self.b.get(self.i).is_some_and(u8::is_ascii_digit) && self.i - n0 < 12 {
            self.i += 1
        }
        let n: Option<i32> = std::str::from_utf8(&self.b[n0..self.i])
            .ok()
            .and_then(|s| s.parse::<i64>().ok())
            .map(|v| v.clamp(-2_000_000, 2_000_000_000) as i32);
        if self.b.get(self.i) == Some(&b' ') {
            self.i += 1
        }
        let w = w.to_owned();
        self.word(&w, n)
    }
    fn symbol(&mut self, c: char) {
        self.flush();
        let mut b = [0; 4];
        self.text(c.encode_utf8(&mut b))
    }
    fn word(&mut self, w: &str, n: Option<i32>) {
        let v = n.unwrap_or(0);
        let on = n != Some(0);
        if w == "u" {
            let u = if v < 0 { v + 65536 } else { v } as u32;
            if self.st.dest == Dest::LevelText {
                self.level.extend([0xff, (u >> 8) as u8, u as u8]);
                self.skip = self.st.uc;
                return;
            }
            self.flush();
            self.skip = self.st.uc;
            let c = match (self.high.take(), u) {
                (_, 0xd800..=0xdbff) => {
                    self.high = Some(u as u16);
                    None
                }
                (Some(h), 0xdc00..=0xdfff) => {
                    char::from_u32(0x10000 + ((h as u32 - 0xd800) << 10) + (u - 0xdc00))
                }
                _ => char::from_u32(u),
            };
            if let Some(c) = c {
                let mut b = [0; 4];
                self.text(c.encode_utf8(&mut b))
            }
            return;
        }
        if w == "bin" {
            let end = (self.i + v.max(0) as usize).min(self.b.len());
            if self.st.dest == Dest::Pict {
                self.pict.hex.extend(&self.b[self.i..end])
            }
            self.i = end;
            return;
        }
        self.flush();
        if self.st.dest == Dest::Skip {
            return;
        }
        let star = std::mem::take(&mut self.st.star);
        let px = v as f32 / 15.;
        // Destinations.
        match w {
            "fonttbl" => return self.st.dest = Dest::Fonts,
            "colortbl" => return self.st.dest = Dest::Colors,
            "stylesheet" => return self.st.dest = Dest::Styles,
            "listtable" => return self.st.dest = Dest::ListTable,
            "listoverridetable" => return self.st.dest = Dest::Overrides,
            "field" => {
                self.fields.push(String::new());
                return self.st.end = Some(End::Field);
            }
            "fldinst" => {
                self.instr.clear();
                self.st.dest = Dest::Instr;
                return self.st.end = Some(End::Instr);
            }
            "fldrslt" => {
                let f = self.fields.last().cloned().unwrap_or_default();
                let mut it = f.split_whitespace();
                match it.next().unwrap_or("").to_ascii_uppercase().as_str() {
                    "HYPERLINK" => {
                        let t = f
                            .split('"')
                            .nth(1)
                            .unwrap_or_else(|| it.next().unwrap_or(""));
                        let t = if f.contains("\\l") {
                            format!("#{t}")
                        } else {
                            t.to_owned()
                        };
                        self.st.link = safe_href(&t).map(Into::into)
                    }
                    k @ ("PAGE" | "NUMPAGES") => {
                        let o = self.d.intern(if k == "PAGE" {
                            Obj::PageNumber
                        } else {
                            Obj::PageCount
                        });
                        self.put("\u{fffc}", o);
                        self.st.dest = Dest::Skip
                    }
                    _ => {}
                }
                return;
            }
            "pict" => {
                self.pict = Pict::default();
                self.st.dest = Dest::Pict;
                return self.st.end = Some(End::Pict);
            }
            "header" | "headerr" | "headerl" | "headerf" | "footer" | "footerr" | "footerl"
            | "footerf" => {
                let k = match w.as_bytes()[w.len() - 1] {
                    b'f' => 1,
                    b'l' => 2,
                    _ => 0,
                };
                if k == 2 {
                    self.d.even_odd = true
                }
                self.sinks.push(Sink::default());
                self.st.ch = Ch::default();
                self.st.f = PFmt::default();
                self.st.table = false;
                return self.st.end = Some(End::Hf(w.starts_with('h'), k));
            }
            "footnote" if self.sinks.len() == 1 => {
                self.sinks.push(Sink::default());
                self.st.ch = Ch::default();
                self.st.f = PFmt::default();
                self.st.table = false;
                return self.st.end = Some(End::Note);
            }
            "shppict" | "shp" | "shpinst" | "shptxt" => return,
            "info" | "nonshppict" | "listtext" | "pntext" | "sn" | "sv" | "themedata"
            | "colorschememapping" | "bkmkstart" | "bkmkend" | "generator" | "xmlnstbl"
            | "revtbl" | "rsidtbl" | "private" | "template" | "objdata" | "annotation"
            | "atnid" | "atnauthor" | "falt" | "panose" | "listname" | "pntxta" | "pntxtb"
            | "levelnumbers" | "do" | "nesttableprops" => {
                if matches!(w, "annotation") {
                    self.lose("Comments were left out.", "حُذفت التعليقات.")
                }
                return self.st.dest = Dest::Skip;
            }
            "pn" => return,
            "leveltext" => {
                self.level.clear();
                self.st.dest = Dest::LevelText;
                return self.st.end = Some(End::List);
            }
            _ if star => return self.st.dest = Dest::Skip,
            _ => {}
        }
        match self.st.dest {
            Dest::Fonts => {
                match w {
                    "f" => {
                        self.font = (v as u32, 0, String::new());
                        self.st.end = Some(End::Font)
                    }
                    "fcharset" => self.font.1 = v as u32,
                    _ => {}
                }
                return;
            }
            Dest::Colors => {
                let b = Some(v.clamp(0, 255) as u8);
                match w {
                    "red" => self.rgb.0 = b,
                    "green" => self.rgb.1 = b,
                    "blue" => self.rgb.2 = b,
                    _ => {}
                }
                return;
            }
            Dest::Styles => {
                match w {
                    "s" => {
                        self.style = (v as u32, String::new());
                        self.st.end = Some(End::Style)
                    }
                    "cs" | "ds" | "ts" => self.st.dest = Dest::Skip,
                    _ => {}
                }
                return;
            }
            Dest::Pict => {
                match w {
                    "pngblip" | "jpegblip" => self.pict.ok = true,
                    "picwgoal" => self.pict.goal.0 = px,
                    "pichgoal" => self.pict.goal.1 = px,
                    "picscalex" => self.pict.scale.0 = v as f32,
                    "picscaley" => self.pict.scale.1 = v as f32,
                    _ => {}
                }
                return;
            }
            Dest::ListTable => {
                let last = self.lists.last_mut();
                match (w, last) {
                    ("list", _) => self.lists.push(ListDef::default()),
                    ("listid", Some(l)) => l.id = v,
                    ("listlevel", Some(l)) => {
                        let k = l.levels.len();
                        l.levels.push(Level {
                            fmt: "decimal".into(),
                            text: format!("%{}.", k + 1),
                            start: 1,
                            indent: (k + 1) as f32 * 48.,
                            hang: 24.,
                            font: None,
                        })
                    }
                    (_, Some(l)) => {
                        if let Some(l) = l.levels.last_mut() {
                            match w {
                                "levelnfc" | "levelnfcn" => {
                                    l.fmt = match v {
                                        1 => "upperRoman",
                                        2 => "lowerRoman",
                                        3 => "upperLetter",
                                        4 => "lowerLetter",
                                        23 => "bullet",
                                        46 => "arabicAlpha",
                                        48 => "arabicAbjad",
                                        45 => "hindiNumbers",
                                        255 => "none",
                                        _ => "decimal",
                                    }
                                    .into()
                                }
                                "levelstartat" => l.start = v.max(0) as u32,
                                "li" | "lin" => l.indent = px,
                                "fi" => l.hang = -px,
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
            Dest::Overrides => {
                match w {
                    "listid" => self.over_id = v,
                    "ls" => {
                        self.over.insert(v, self.over_id);
                    }
                    _ => {}
                }
                return;
            }
            Dest::Text => {}
            _ => return,
        }
        let blank = |k: u32| CellDef {
            shade: k as usize,
            ..Default::default()
        };
        let flag = |c: bool| Some(c);
        let ch = &mut self.st.ch;
        let f = &mut self.st.f;
        match w {
            "ansicpg" if v > 0 => self.ansi = v as u32,
            "uc" => self.st.uc = v.max(0) as usize,
            // Characters.
            "plain" => *ch = Ch::default(),
            "f" => ch.font = Some(v as u32),
            "af" => ch.afont = Some(v as u32),
            "fs" => ch.size = Some((v as f32 / 2.).clamp(1., 1600.) * PT),
            "afs" => ch.asize = Some((v as f32 / 2.).clamp(1., 1600.) * PT),
            "b" => ch.bold = on,
            "ab" => ch.abold = on,
            "i" => ch.italic = on,
            "ai" => ch.aitalic = on,
            "ul" | "uld" | "uldash" | "uldb" | "ulw" | "ulth" | "ulwave" => ch.under = on,
            "ulnone" => ch.under = false,
            "strike" | "striked" => ch.strike = on,
            "v" => ch.hidden = on,
            "cf" => ch.color = v.max(0) as usize,
            "highlight" | "chcbpat" | "cb" => ch.back = v.max(0) as usize,
            "super" => ch.script = on as i8,
            "sub" => ch.script = -(on as i8),
            "nosupersub" => ch.script = 0,
            "rtlch" | "ltrch" => {
                ch.assoc_seen = true;
                ch.rtl = w == "rtlch"
            }
            "chftn" => {
                let id = self.d.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                if self.sinks.len() > 1 {
                    let o = self.d.intern(Obj::Footnote(id));
                    self.put("\u{fffc}", o)
                }
            }
            "chpgn" => {
                let o = self.d.intern(Obj::PageNumber);
                self.put("\u{fffc}", o)
            }
            "tab" => self.symbol('\t'),
            "line" => self.symbol(LINE_BREAK),
            "page" => self.symbol(PAGE_BREAK),
            "emdash" => self.symbol('—'),
            "endash" => self.symbol('–'),
            "bullet" => self.symbol('•'),
            "lquote" => self.symbol('‘'),
            "rquote" => self.symbol('’'),
            "ldblquote" => self.symbol('“'),
            "rdblquote" => self.symbol('”'),
            "rtlmark" => self.symbol('\u{200f}'),
            "ltrmark" => self.symbol('\u{200e}'),
            "zwj" => self.symbol('\u{200d}'),
            "zwnj" => self.symbol('\u{200c}'),
            "emspace" | "enspace" | "qmspace" => self.symbol(' '),
            // Paragraphs.
            "par" | "nestrow" => self.par(false),
            "nestcell" => self.symbol('\t'),
            "sect" => {
                self.par(false);
                self.symbol(PAGE_BREAK)
            }
            "pard" => {
                *f = PFmt::default();
                self.st.table = false;
                self.st.style = 0;
                self.ls = 0;
                self.pn = None;
                self.border = None
            }
            "s" => self.st.style = v as u32,
            "rtlpar" => f.rtl = flag(true),
            "ltrpar" => f.rtl = flag(false),
            "qc" => f.align = Some(Align::Center),
            "qj" => f.align = Some(Align::Justify),
            "ql" => {
                f.align = Some(if f.rtl == Some(true) {
                    Align::End
                } else {
                    Align::Start
                })
            }
            "qr" => {
                f.align = Some(if f.rtl == Some(true) {
                    Align::Start
                } else {
                    Align::End
                })
            }
            "li" if f.rtl != Some(true) => f.start = Some(px),
            "li" => f.end = Some(px),
            "ri" if f.rtl != Some(true) => f.end = Some(px),
            "ri" => f.start = Some(px),
            "lin" => f.start = Some(px),
            "rin" => f.end = Some(px),
            "fi" => f.first = Some(px),
            "sb" => f.before = Some(px.max(0.)),
            "sa" => f.after = Some(px.max(0.)),
            "sl" if v != 0 => {
                f.line = Some(if v < 0 {
                    Spacing::Exact(-px)
                } else {
                    Spacing::AtLeast(px)
                })
            }
            "slmult" if v == 1 => {
                if let Some(Spacing::AtLeast(h) | Spacing::Exact(h)) = f.line {
                    f.line = Some(Spacing::Times((h * 15. / 240. * 100.).round() / 100.))
                }
            }
            "keep" => f.keep_lines = flag(true),
            "keepn" => f.keep_next = flag(true),
            "pagebb" => f.break_before = flag(true),
            "outlinelevel" if (0..9).contains(&v) => f.outline = Some(v as u8),
            "cbpat" => f.shade = Some(self.colors.get(v.max(0) as usize).copied().flatten()),
            "tx" => {
                let mut t = f.tabs.as_deref().unwrap_or(&[]).to_vec();
                if t.len() < 60 {
                    t.push(Tab {
                        at: px,
                        kind: TabKind::Start,
                        leader: ' ',
                    });
                    f.tabs = Some(t.into())
                }
            }
            "ls" => {
                self.ls = v;
                let lvl = f.list.map_or(0, |l| l.lvl);
                f.list = Some(ListRef { num: 1, lvl })
            }
            "ilvl" => {
                f.list = Some(ListRef {
                    num: 1,
                    lvl: v.clamp(0, 8) as u8,
                })
            }
            "pnlvlblt" => self.pn_set("bullet"),
            "pnlvlbody" | "pndec" => self.pn_set("number"),
            // Tables.
            "intbl" => self.st.table = true,
            "cell" => self.par(true),
            "row" => self.row(),
            "trowd" => {
                let s = self.sinks.last_mut().unwrap();
                s.defs.clear();
                s.next = blank(0);
                s.left = 0.;
                s.header = false;
                s.rtl = false
            }
            "trleft" => self.sinks.last_mut().unwrap().left = px,
            "trhdr" => self.sinks.last_mut().unwrap().header = true,
            "rtlrow" => self.sinks.last_mut().unwrap().rtl = true,
            "clvmgf" => self.sinks.last_mut().unwrap().next.vstart = true,
            "clvmrg" => self.sinks.last_mut().unwrap().next.vcont = true,
            "clmrg" => self.sinks.last_mut().unwrap().next.hcont = true,
            "clcbpat" => self.sinks.last_mut().unwrap().next.shade = v.max(0) as usize,
            "clvertalc" => self.sinks.last_mut().unwrap().next.valign = 1,
            "clvertalb" => self.sinks.last_mut().unwrap().next.valign = 2,
            "cellx" => {
                let s = self.sinks.last_mut().unwrap();
                let mut c = std::mem::take(&mut s.next);
                c.x = px;
                if s.defs.len() < 64 {
                    s.defs.push(c)
                }
            }
            "clbrdrt" | "clbrdrr" | "clbrdrb" | "clbrdrl" => {
                let rtl = self.sinks.last().is_some_and(|s| s.rtl);
                self.border_cell = true;
                self.border = Some(match (w, rtl) {
                    ("clbrdrt", _) => 0,
                    ("clbrdrb", _) => 2,
                    ("clbrdrr", false) | ("clbrdrl", true) => 1,
                    _ => 3,
                })
            }
            "brdrt" | "brdrr" | "brdrb" | "brdrl" => {
                self.border_cell = false;
                self.border = Some(
                    ["brdrt", "brdrr", "brdrb", "brdrl"]
                        .iter()
                        .position(|k| *k == w)
                        .unwrap_or(0),
                )
            }
            "brdrs" | "brdrth" | "brdrdb" | "brdrdot" | "brdrdash" | "brdrw" | "brdrcf"
            | "brdrnone" | "brdrnil" => self.edge(w, px, v),
            "trbrdrt" | "trbrdrl" | "trbrdrb" | "trbrdrr" | "trbrdrh" | "trbrdrv" => {
                self.border = None
            }
            // Page.
            "paperw" | "pgwsxn" if px > 100. => Arc::make_mut(&mut self.d.section).w = px,
            "paperh" | "pghsxn" if px > 100. => Arc::make_mut(&mut self.d.section).h = px,
            "margt" | "margtsxn" => Arc::make_mut(&mut self.d.section).margin[0] = px.abs(),
            "margr" | "margrsxn" => Arc::make_mut(&mut self.d.section).margin[1] = px.abs(),
            "margb" | "margbsxn" => Arc::make_mut(&mut self.d.section).margin[2] = px.abs(),
            "margl" | "marglsxn" => Arc::make_mut(&mut self.d.section).margin[3] = px.abs(),
            "titlepg" => Arc::make_mut(&mut self.d.section).first = true,
            "cols" => Arc::make_mut(&mut self.d.section).cols = v.clamp(1, 12) as u32,
            _ => {}
        }
    }
    fn pn_set(&mut self, k: &'static str) {
        self.pn = Some(k);
        // Set inside a group, but it belongs to the paragraph.
        if let Some(s) = self.stack.last_mut() {
            s.f.list = Some(ListRef { num: 1, lvl: 0 })
        }
        self.st.f.list = Some(ListRef { num: 1, lvl: 0 })
    }
    fn edge(&mut self, w: &str, px: f32, v: i32) {
        let Some(k) = self.border else { return };
        let kind = match w {
            "brdrdb" => LineKind::Double,
            "brdrdot" => LineKind::Dotted,
            "brdrdash" => LineKind::Dashed,
            "brdrnone" | "brdrnil" => LineKind::None,
            _ => LineKind::Solid,
        };
        if self.border_cell {
            let e = &mut self.sinks.last_mut().unwrap().next.edges[k];
            match w {
                "brdrw" => {
                    if let Some(e) = e {
                        e.1 = px
                    }
                }
                "brdrcf" => {
                    if let Some(e) = e {
                        e.2 = v.max(0) as usize
                    }
                }
                _ => *e = (kind != LineKind::None).then_some((kind, 1., 0)),
            }
        } else {
            let mut b = self
                .st
                .f
                .borders
                .as_deref()
                .copied()
                .unwrap_or([NO_EDGE; 4]);
            match w {
                "brdrw" => b[k].w = px.max(0.6),
                "brdrcf" => {
                    b[k].color = self
                        .colors
                        .get(v.max(0) as usize)
                        .copied()
                        .flatten()
                        .unwrap_or(Color::BLACK)
                }
                _ => {
                    b[k].kind = kind;
                    b[k].w = 1.
                }
            }
            self.st.f.borders = Some(Arc::new(b))
        }
    }
}
// ---- writing ----
struct Writer<'a> {
    d: &'a Doc,
    out: String,
    fonts: Vec<Arc<str>>,
    colors: Vec<u32>,
    lists: Vec<u32>,
}
const STYLES: [&str; 6] = [
    "Heading1", "Heading2", "Heading3", "Title", "Subtitle", "Quote",
];
const STYLE_NAMES: [&str; 6] = [
    "heading 1",
    "heading 2",
    "heading 3",
    "Title",
    "Subtitle",
    "Quote",
];
fn tw(v: f32) -> i32 {
    (v * 15.).round() as i32
}
fn esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c)
            }
            '\t' => out.push_str("\\tab "),
            LINE_BREAK => out.push_str("\\line "),
            PAGE_BREAK => out.push_str("\\page "),
            '\u{a0}' => out.push_str("\\~"),
            '\u{ad}' => out.push_str("\\-"),
            ' '..='~' => out.push(c),
            c => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    let _ = write!(out, "\\u{}?", *u as i16);
                }
            }
        }
    }
}
pub fn write(d: &Doc, blocks: &[Block], full: bool) -> String {
    let mut w = Writer {
        d,
        out: String::new(),
        fonts: vec![d.styles.fallback.latin.family.clone()],
        colors: vec![],
        lists: vec![],
    };
    if full {
        let s = &d.section;
        let _ = write!(
            w.out,
            "\\paperw{}\\paperh{}\\margt{}\\margr{}\\margb{}\\margl{}",
            tw(s.w),
            tw(s.h),
            tw(s.margin[0]),
            tw(s.margin[1]),
            tw(s.margin[2]),
            tw(s.margin[3])
        );
        if s.first {
            w.out.push_str("\\titlepg")
        }
        if s.cols > 1 {
            let _ = write!(w.out, "\\cols{}", s.cols);
        }
        if d.even_odd {
            w.out.push_str("\\facingp")
        }
        for (v, k) in [(s.header, "header"), (s.footer, "footer")] {
            for (i, sfx) in ["", "f", "l"].iter().enumerate() {
                if let Some(h) = v[i].and_then(|i| d.hf.get(i as usize)) {
                    let sfx = if i == 0 && d.even_odd { "r" } else { sfx };
                    let _ = write!(w.out, "{{\\{k}{sfx} ");
                    w.blocks(&h.blocks, false);
                    w.out.push('}')
                }
            }
        }
    }
    w.blocks(blocks, false);
    let mut h = String::from("{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl");
    for (i, f) in w.fonts.iter().enumerate() {
        let _ = write!(h, "{{\\f{i}\\fnil ");
        esc(f, &mut h);
        h.push_str(";}")
    }
    h.push_str("}{\\colortbl;");
    for c in &w.colors {
        let _ = write!(
            h,
            "\\red{}\\green{}\\blue{};",
            c >> 16 & 255,
            c >> 8 & 255,
            c & 255
        );
    }
    h.push_str("}{\\stylesheet{\\s0 Normal;}");
    for (i, n) in STYLE_NAMES.iter().enumerate() {
        let _ = write!(h, "{{\\s{} {n};}}", i + 1);
    }
    h.push('}');
    if !w.lists.is_empty() {
        h.push_str("{\\*\\listtable");
        for l in &w.lists {
            let Some(n) = d.num(*l) else { continue };
            let _ = write!(h, "{{\\list\\listtemplateid{l}");
            for v in n.levels.iter().take(9) {
                let nfc = match &*v.fmt {
                    "upperRoman" => 1,
                    "lowerRoman" => 2,
                    "upperLetter" => 3,
                    "lowerLetter" => 4,
                    "bullet" => 23,
                    "arabicAlpha" => 46,
                    "arabicAbjad" => 48,
                    "none" => 255,
                    _ => 0,
                };
                // Text is a length, then level numbers as raw bytes.
                let (mut t, mut len, mut at) = (String::new(), 0, String::new());
                let mut it = v.text.chars().peekable();
                while let Some(c) = it.next() {
                    len += 1;
                    match (c, it.peek().and_then(|c| c.to_digit(10))) {
                        ('%', Some(k)) if k > 0 && nfc != 23 => {
                            it.next();
                            let _ = write!(t, "\\'{:02x}", k - 1);
                            let _ = write!(at, "\\'{len:02x}");
                        }
                        _ => esc(c.encode_utf8(&mut [0; 4]), &mut t),
                    }
                }
                let _ = write!(h, "{{\\listlevel\\levelnfc{nfc}\\leveljc0\\levelfollow0\\levelstartat{}{{\\leveltext\\'{len:02x}{t};}}{{\\levelnumbers{at};}}\\fi{}\\li{}\\lin{}}}", v.start, -tw(v.hang), tw(v.indent), tw(v.indent));
            }
            let _ = write!(h, "\\listid{l}}}");
        }
        h.push_str("}{\\*\\listoverridetable");
        for (i, l) in w.lists.iter().enumerate() {
            let _ = write!(
                h,
                "{{\\listoverride\\listid{l}\\listoverridecount0\\ls{}}}",
                i + 1
            );
        }
        h.push('}')
    }
    h.push('\n');
    h.push_str(&w.out);
    h.push('}');
    h
}
impl Writer<'_> {
    fn font(&mut self, f: &Arc<str>) -> usize {
        match self.fonts.iter().position(|x| x == f) {
            Some(i) => i,
            None => {
                self.fonts.push(f.clone());
                self.fonts.len() - 1
            }
        }
    }
    fn color(&mut self, c: Color) -> usize {
        let c = c.to_rgb();
        match self.colors.iter().position(|x| *x == c) {
            Some(i) => i + 1,
            None => {
                self.colors.push(c);
                self.colors.len()
            }
        }
    }
    fn blocks(&mut self, b: &[Block], cell: bool) {
        for (i, x) in b.iter().enumerate() {
            match x {
                Block::Para(p) => {
                    self.para(p, cell);
                    self.out.push_str(if cell && i + 1 == b.len() {
                        "\\cell\n"
                    } else {
                        "\\par\n"
                    })
                }
                Block::Table(t) if cell => {
                    // A table inside a cell becomes tabbed lines.
                    for r in &t.rows {
                        self.out.push_str("\\pard\\intbl ");
                        for c in &r.cells {
                            let mut s = String::new();
                            plain(&c.blocks, &mut s);
                            esc(&s.replace('\n', " "), &mut self.out);
                            self.out.push_str("\\tab ")
                        }
                        self.out.push_str("\\par\n")
                    }
                }
                Block::Table(t) => self.table(t),
                Block::Raw(r) => {
                    self.out.push_str("\\pard ");
                    esc(&r.text.replace('\n', " "), &mut self.out);
                    self.out.push_str("\\par\n")
                }
            }
        }
    }
    fn para(&mut self, p: &Para, cell: bool) {
        let r = self.d.resolve(p);
        self.out.push_str("\\pard\\plain");
        if cell {
            self.out.push_str("\\intbl")
        }
        if let Some(i) = STYLES.iter().position(|s| *s == p.fmt.style_id()) {
            let _ = write!(self.out, "\\s{}", i + 1);
        }
        self.out
            .push_str(if r.rtl { "\\rtlpar" } else { "\\ltrpar" });
        self.out.push_str(match (r.align, r.rtl) {
            (Align::Center, _) => "\\qc",
            (Align::Justify, _) => "\\qj",
            (Align::Start | Align::Left, false) | (Align::End | Align::Right, true) => "\\ql",
            _ => "\\qr",
        });
        let (l, e) = if r.rtl {
            (r.end, r.start)
        } else {
            (r.start, r.end)
        };
        let _ = write!(
            self.out,
            "\\fi{}\\li{}\\ri{}\\lin{}\\rin{}\\sb{}\\sa{}",
            tw(r.first),
            tw(l),
            tw(e),
            tw(r.start),
            tw(r.end),
            tw(r.before),
            tw(r.after)
        );
        let _ = match r.line {
            Spacing::Times(k) => write!(self.out, "\\sl{}\\slmult1", (k * 240.).round() as i32),
            Spacing::Exact(h) => write!(self.out, "\\sl-{}\\slmult0", tw(h)),
            Spacing::AtLeast(h) => write!(self.out, "\\sl{}\\slmult0", tw(h)),
        };
        for (on, k) in [
            (r.keep_next, "\\keepn"),
            (r.keep_lines, "\\keep"),
            (r.break_before, "\\pagebb"),
        ] {
            if on {
                self.out.push_str(k)
            }
        }
        if let Some(o) = r.outline {
            let _ = write!(self.out, "\\outlinelevel{o}");
        }
        for t in r.tabs.as_deref().unwrap_or(&[]) {
            let _ = write!(self.out, "\\tx{}", tw(t.at));
        }
        if let Some(b) = &r.borders {
            for (k, e) in ["t", "r", "b", "l"].iter().zip(b.iter()) {
                self.edge(&format!("\\brdr{k}"), e)
            }
        }
        if let Some(c) = r.shade {
            let c = self.color(c);
            let _ = write!(self.out, "\\cbpat{c}");
        }
        if let Some(l) = r.list {
            let i = match self.lists.iter().position(|x| *x == l.num) {
                Some(i) => i,
                None => {
                    self.lists.push(l.num);
                    self.lists.len() - 1
                }
            };
            let _ = write!(self.out, "\\ls{}\\ilvl{}", i + 1, l.lvl);
        }
        self.out.push(' ');
        let mut link = None;
        for (rg, s) in p.runs_in(0..p.len()) {
            if s.link != link {
                if link.is_some() {
                    self.out.push_str("}}")
                }
                if let Some(l) = &s.link {
                    self.out.push_str("{\\field{\\*\\fldinst HYPERLINK ");
                    let t = match l.strip_prefix('#') {
                        Some(a) => {
                            self.out.push_str("\\\\l ");
                            a
                        }
                        None => l,
                    };
                    self.out.push('"');
                    esc(t, &mut self.out);
                    self.out.push_str("\"}{\\fldrslt ")
                }
                link = s.link.clone()
            }
            self.run(&p.text[rg], s, r.rtl)
        }
        if link.is_some() {
            self.out.push_str("}}")
        }
    }
    fn edge(&mut self, k: &str, e: &Edge) {
        if e.kind == LineKind::None {
            return;
        }
        let c = self.color(e.color);
        let kind = match e.kind {
            LineKind::Double => "db",
            LineKind::Dotted => "dot",
            LineKind::Dashed => "dash",
            _ => "s",
        };
        let _ = write!(
            self.out,
            "{k}\\brdr{kind}\\brdrw{}\\brdrcf{c}",
            tw(e.w).max(5)
        );
    }
    fn run(&mut self, t: &str, s: &Style, rtl: bool) {
        let mut hidden = false;
        if let Some(Obj::Ext {
            hidden: h, change, ..
        }) = self.d.obj(s.object).map(|o| &**o)
        {
            hidden = *h;
            // The accepted text is what other readers should see.
            if matches!(change, Some((Change::Delete, _))) {
                return;
            }
        }
        let f = self.font(&s.family);
        let mut look = format!("\\f{f}\\fs{}", (s.size / PT * 2.).round() as i32);
        for (on, k) in [
            (s.weight >= 600, "\\b"),
            (s.italic, "\\i"),
            (s.underline, "\\ul"),
            (s.strike, "\\strike"),
            (s.script > 0, "\\super"),
            (s.script < 0, "\\sub"),
            (hidden, "\\v"),
        ] {
            if on {
                look.push_str(k)
            }
        }
        if let Some(c) = s.color {
            let _ = write!(look, "\\cf{}", self.color(c));
        }
        if let Some(c) = s.highlight {
            let c = self.color(c);
            let _ = write!(look, "\\highlight{c}");
        }
        if t.starts_with(OBJ) {
            match self.d.obj(s.object).map(|o| &**o) {
                Some(Obj::Picture(p)) if matches!(p.ext, "png" | "jpeg") => {
                    let _ = writeln!(
                        self.out,
                        "{{\\pict\\{}blip\\picwgoal{}\\pichgoal{}",
                        p.ext,
                        tw(p.w),
                        tw(p.h)
                    );
                    for c in p.data.chunks(64) {
                        for b in c {
                            let _ = write!(self.out, "{b:02x}");
                        }
                        self.out.push('\n')
                    }
                    self.out.push('}')
                }
                Some(Obj::PageNumber) => {
                    let _ = write!(
                        self.out,
                        "{{\\field{{\\*\\fldinst PAGE}}{{\\fldrslt{look} 1}}}}"
                    );
                }
                Some(Obj::PageCount) => {
                    let _ = write!(
                        self.out,
                        "{{\\field{{\\*\\fldinst NUMPAGES}}{{\\fldrslt{look} 1}}}}"
                    );
                }
                Some(Obj::Footnote(id)) => {
                    let _ = write!(self.out, "{{\\super\\chftn}}");
                    if let Some(n) = self.d.notes.iter().find(|n| n.id == *id) {
                        // Inside the note itself the mark is all there is.
                        if !self.out.contains("{\\footnote") || !self.in_note() {
                            let n = n.clone();
                            self.out.push_str("{\\footnote ");
                            self.blocks(&n.blocks, false);
                            self.out.push('}')
                        }
                    }
                }
                Some(Obj::Raw { text, .. }) => esc(&text.replace('\n', " "), &mut self.out),
                _ => {}
            }
            return;
        }
        for (n, cs) in {
            let mut at = 0;
            split_scripts(t, rtl)
                .into_iter()
                .map(|(n, cs)| {
                    at += n;
                    (at - n..at, cs)
                })
                .collect::<Vec<_>>()
        } {
            let dir = if cs { "\\rtlch" } else { "\\ltrch" };
            let _ = write!(self.out, "{{{dir}{look} ");
            esc(&t[n], &mut self.out);
            self.out.push('}')
        }
    }
    fn in_note(&self) -> bool {
        self.out.rfind("{\\footnote").is_some_and(|i| {
            let mut deep = 0i32;
            let mut skip = false;
            for b in self.out[i..].bytes() {
                match b {
                    _ if skip => {
                        skip = false;
                        continue;
                    }
                    b'\\' => {
                        skip = true;
                        continue;
                    }
                    b'{' => deep += 1,
                    b'}' => deep -= 1,
                    _ => {}
                }
                skip = false
            }
            deep > 0
        })
    }
    fn table(&mut self, t: &Table) {
        for (r, row) in t.rows.iter().enumerate() {
            let mut def = String::from("\\trowd\\trgaph108");
            if t.rtl {
                def.push_str("\\rtlrow")
            }
            let _ = write!(def, "\\trleft{}", tw(t.indent));
            if row.header {
                def.push_str("\\trhdr")
            }
            let at = std::mem::take(&mut self.out);
            self.out = def;
            let mut g = 0;
            for c in &row.cells {
                match c.merge {
                    VMerge::Start => self.out.push_str("\\clvmgf"),
                    VMerge::Continue => self.out.push_str("\\clvmrg"),
                    VMerge::None => {}
                }
                self.out
                    .push_str(["\\clvertalt", "\\clvertalc", "\\clvertalb"][c.valign as usize % 3]);
                let (e, s) = if t.rtl { ("l", "r") } else { ("r", "l") };
                for (k, i) in [("t", 0), (e, 1), ("b", 2), (s, 3)] {
                    self.edge(&format!("\\clbrdr{k}"), &c.borders[i])
                }
                if let Some(s) = c.shade {
                    let s = self.color(s);
                    let _ = write!(self.out, "\\clcbpat{s}");
                }
                g += c.span;
                let x: f32 = t.cols.iter().take(g).sum();
                let _ = write!(self.out, "\\cellx{}", tw(t.indent + x));
            }
            let def = std::mem::replace(&mut self.out, at);
            self.out.push_str(&def);
            self.out.push('\n');
            for (i, c) in row.cells.iter().enumerate() {
                if c.merge == VMerge::Continue || c.blocks.is_empty() {
                    self.out.push_str("\\pard\\intbl\\cell\n")
                } else {
                    self.blocks(&t.rows[r].cells[i].blocks, true)
                }
            }
            self.out.push_str("\\row\n")
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rtf_round_trip() {
        let mut d = Doc::blank(true);
        let n = add_list(&mut d, "arabicAlpha");
        let mut p = empty(&d, PFmt::default());
        put(&d, &mut p, "نص عربي {with} \\ English 😀", |_| {});
        put(&d, &mut p, "bold", |s| s.weight = 700);
        put(&d, &mut p, " رابط", |s| {
            s.link = Some("https://a.b/?q=1".into())
        });
        let pic = picture(crate::docx::tests::png(), 500., Some((40., 30.)), "").unwrap();
        put_picture(&mut d, &mut p, pic);
        let mut t = ops::new_table(3, 3, 600., &d.styles.fallback.latin, true);
        ops::merge(
            &mut t,
            &ops::Span::Cells {
                table: vec![2],
                rows: (0, 1),
                cols: (0, 1),
            },
        );
        t.rows[0].cells[0].shade = Some(rgb(0xffeedd));
        t.rows[2].cells[2].blocks = vec![text_para(
            &d,
            PFmt {
                after: Some(0.),
                ..Default::default()
            },
            "خلية",
        )];
        d.body = Arc::new(vec![
            text_para(&d, styled("Heading1"), "عنوان"),
            Block::Para(Arc::new(p)),
            Block::Table(Arc::new(t)),
            text_para(
                &d,
                PFmt {
                    list: Some(ListRef { num: n, lvl: 0 }),
                    ..Default::default()
                },
                "بند",
            ),
            text_para(
                &d,
                PFmt {
                    rtl: Some(false),
                    align: Some(Align::End),
                    first: Some(24.),
                    ..Default::default()
                },
                "plain",
            ),
        ]);
        let s = write(&d, &d.body, true);
        assert!(s.is_ascii());
        let (r, lost) = read(s.as_bytes(), false).unwrap();
        assert!(lost.is_empty() && r.rtl);
        assert_eq!(r.plain(), d.plain());
        assert_eq!(r.body.len(), 5);
        assert!((r.section.w - d.section.w).abs() < 0.1);
        let ps: Vec<_> = r
            .body
            .iter()
            .filter_map(|b| {
                if let Block::Para(p) = b {
                    Some(p)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(ps[0].fmt.style_id(), "Heading1");
        assert!(ps[1]
            .runs
            .iter()
            .any(|r| r.1.weight == 700 && r.1.link.is_none()));
        assert!(ps[1]
            .runs
            .iter()
            .any(|r| r.1.link.as_deref() == Some("https://a.b/?q=1")));
        assert!(ps[1]
            .runs
            .iter()
            .any(|x| r.picture(x.1.object).is_some_and(|p| p.w == 40.)));
        assert_eq!(
            &*r.num(ps[2].fmt.list.unwrap().num).unwrap().levels[0].fmt,
            "arabicAlpha"
        );
        assert_eq!(
            (ps[3].fmt.align, ps[3].fmt.first),
            (Some(Align::End), Some(24.))
        );
        let Block::Table(t) = &r.body[2] else {
            panic!()
        };
        assert_eq!((t.cols.len(), t.rtl), (3, true));
        assert_eq!(
            t.rows[0]
                .cells
                .iter()
                .map(|c| (c.span, c.merge))
                .collect::<Vec<_>>(),
            [(2, VMerge::Start), (1, VMerge::None)]
        );
        assert_eq!(t.rows[1].cells[0].merge, VMerge::Continue);
        assert_eq!(t.rows[0].cells[0].shade, Some(rgb(0xffeedd)));
    }
    #[test]
    fn foreign_and_damaged_rtf() {
        // WordPad style: code page 1256 text, associated properties, an old-style bullet.
        let s = b"{\\rtf1\\ansi\\ansicpg1256{\\fonttbl{\\f0\\fnil\\fcharset178 Arial;}{\\f1\\fnil\\fcharset2 Symbol;}}{\\*\\unknown junk}\\pard\\rtlpar\\qr\\f0\\rtlch\\fs28 \\'c7\\'e1\\'d3\\'e1\\'c7\\'e3\\ltrch\\par\\pard{\\pntext\\f1\\'B7\\tab}{\\*\\pn\\pnlvlblt\\pnf1\\pnindent0{\\pntxtb\\'B7}}\\fi-360\\li720 item\\par}";
        let (d, _) = read(s, false).unwrap();
        assert_eq!(d.plain(), "السلام\nitem\n".trim_end());
        let Block::Para(p) = &d.body[0] else { panic!() };
        assert_eq!(
            (p.fmt.rtl, p.fmt.align, p.runs[0].1.size),
            (Some(true), Some(Align::Start), 14. * PT)
        );
        let Block::Para(p) = &d.body[1] else { panic!() };
        assert!(p.fmt.list.is_some());
        for i in 0..s.len() {
            let _ = read(&s[..i], false);
        }
        let deep = format!("{{\\rtf1{}", "{\\footnote\\header".repeat(5000));
        let _ = read(deep.as_bytes(), false);
        let _ = read(b"{\\rtf1\\trowd\\cellx-99999\\cellx99999999\\intbl a\\cell\\row\\cell\\row\\par{\\pict\\bin999999999 x}", false);
    }
}
