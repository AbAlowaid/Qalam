//! Edits on the block tree. Positions stay valid or are returned; drawing and undo live elsewhere.
use crate::model::*;
use std::{ops::Range, sync::Arc};
use warraq_ui::{
    edit::*,
    text::{Align, Style},
    theme::*,
};

/// A selection reduced to one container.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    /// Blocks `a.0..=b.0` of a container. A table at an end is always covered whole.
    Text {
        parent: Path,
        a: (usize, usize),
        b: (usize, usize),
    },
    /// Rows and grid columns, inclusive.
    Cells {
        table: Path,
        rows: (usize, usize),
        cols: (usize, usize),
    },
}
pub fn span(blocks: &[Block], a: &At, b: &At) -> Span {
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    let mut k = 0;
    loop {
        let deep = a.path.len() > k + 1 && b.path.len() > k + 1;
        if !deep || a.path[k] != b.path[k] {
            break;
        }
        if a.path[k + 1..k + 3] != b.path[k + 1..k + 3] {
            let t = a.path[..=k].to_vec();
            if let Some(tb) = table(blocks, &t) {
                let g = |p: &[u32]| {
                    let row = &tb.rows[p[k + 1] as usize];
                    let c = p[k + 2] as usize;
                    let s = col_of(row, c);
                    (s, s + row.cells[c].span - 1)
                };
                let (x, y) = (g(&a.path), g(&b.path));
                let (ra, rb) = (a.path[k + 1] as usize, b.path[k + 1] as usize);
                return Span::Cells {
                    table: t,
                    rows: (ra.min(rb), ra.max(rb)),
                    cols: (x.0.min(y.0), x.1.max(y.1)),
                };
            }
            break;
        }
        k += 3
    }
    let end = |p: &At, last: bool| {
        (
            p.path[k] as usize,
            if p.path.len() == k + 1 {
                p.byte
            } else if last {
                usize::MAX
            } else {
                0
            },
        )
    };
    Span::Text {
        parent: a.path[..k].to_vec(),
        a: end(a, false),
        b: end(b, true),
    }
}
/// Paragraphs a span touches with the covered bytes.
pub fn span_paras(blocks: &[Block], s: &Span) -> Vec<(Path, Range<usize>)> {
    let mut v = vec![];
    match s {
        Span::Text { parent, a, b } => {
            let Some(c) = container(blocks, parent) else {
                return v;
            };
            for i in a.0..=b.0.min(c.len().saturating_sub(1)) {
                let mut p = parent.clone();
                match &c[i] {
                    Block::Para(x) => {
                        p.push(i as u32);
                        let s = if i == a.0 { a.1.min(x.len()) } else { 0 };
                        let e = if i == b.0 { b.1.min(x.len()) } else { x.len() };
                        v.push((p, s..e.max(s)))
                    }
                    x => {
                        let n = p.len();
                        each_para(std::slice::from_ref(x), &mut p, &mut |q, x| {
                            let mut q = q.clone();
                            q[n] = i as u32;
                            v.push((q, 0..x.len()))
                        })
                    }
                }
            }
        }
        Span::Cells { table: tp, .. } => {
            let Some(t) = table(blocks, tp) else { return v };
            for (r, c) in cells_in(t, s) {
                let mut p = tp.clone();
                p.extend([r as u32, c as u32]);
                each_para(&t.rows[r].cells[c].blocks, &mut p, &mut |q, x| {
                    v.push((q.clone(), 0..x.len()))
                })
            }
        }
    }
    v
}
pub fn cells_in(t: &Table, s: &Span) -> Vec<(usize, usize)> {
    let Span::Cells { rows, cols, .. } = s else {
        return vec![];
    };
    let mut v = vec![];
    for r in rows.0..=rows.1.min(t.rows.len().saturating_sub(1)) {
        let mut g = 0;
        for (c, x) in t.rows[r].cells.iter().enumerate() {
            if g <= cols.1 && g + x.span > cols.0 && x.merge != VMerge::Continue {
                v.push((r, c))
            }
            g += x.span
        }
    }
    v
}
fn empty_like(p: &Para) -> Block {
    Block::Para(Arc::new(Para::new(
        "",
        clean(p.style_at(0)),
        PFmt {
            section: None,
            src: None,
            ..p.fmt.clone()
        },
    )))
}
/// Style for new text: drops the object an existing style points to.
pub fn clean(s: &Style) -> Style {
    Style {
        object: 0,
        ..s.clone()
    }
}
fn any_para(b: &[Block]) -> Option<&Arc<Para>> {
    para(b, &first_para(b))
}
/// A container always ends with a paragraph, so the caret can go after a table.
pub fn tidy(v: &mut Vec<Block>, like: Option<Block>) {
    if !matches!(v.last(), Some(Block::Para(_))) {
        v.push(like.unwrap_or_else(|| new_para(Style::default(), PFmt::default())))
    }
}
pub fn delete(blocks: &mut Vec<Block>, s: &Span) -> At {
    match s {
        Span::Text { parent, a, b } => {
            let like = any_para(blocks).map(|p| empty_like(p));
            let Some(c) = container_mut(blocks, parent) else {
                return At::default();
            };
            let mk = |i: usize, byte: usize| {
                let mut path = parent.clone();
                path.push(i as u32);
                At { path, byte }
            };
            if a.0 == b.0 {
                if let Block::Para(p) = &mut c[a.0] {
                    let p = Arc::make_mut(p);
                    let n = p.len();
                    p.delete(a.1.min(n)..b.1.min(n));
                    return mk(a.0, a.1.min(p.len()));
                }
            }
            let last = b.0.min(c.len() - 1);
            let tail = match &c[last] {
                Block::Para(p) => {
                    let mut p = (**p).clone();
                    let n = b.1.min(p.len());
                    p.delete(0..n);
                    Some(p)
                }
                _ => None,
            };
            match &mut c[a.0] {
                Block::Para(p) => {
                    let p = Arc::make_mut(p);
                    let n = p.len();
                    p.delete(a.1.min(n)..n);
                    if let Some(t) = tail {
                        if a.1 == 0 {
                            p.fmt = t.fmt.clone()
                        }
                        p.fmt.section = t.fmt.section.clone();
                        p.append(t);
                    }
                    c.drain(a.0 + 1..=last);
                }
                _ => {
                    c.drain(a.0..=last);
                    if let Some(t) = tail {
                        c.insert(a.0, Block::Para(Arc::new(t)))
                    }
                }
            }
            tidy(c, like.clone());
            // The position must be a paragraph; a table may have moved up.
            if !matches!(c.get(a.0), Some(Block::Para(_))) {
                c.insert(
                    a.0.min(c.len()),
                    like.unwrap_or_else(|| new_para(Style::default(), PFmt::default())),
                )
            }
            let n = match &c[a.0] {
                Block::Para(p) => a.1.min(p.len()),
                _ => 0,
            };
            mk(a.0, n)
        }
        Span::Cells { table: tp, .. } => {
            let Some(t) = table_mut(blocks, tp) else {
                return At::default();
            };
            let list = cells_in(t, s);
            for (r, c) in &list {
                clear_cell(&mut t.rows[*r].cells[*c])
            }
            let mut path = tp.clone();
            let (r, c) = list.first().copied().unwrap_or_default();
            path.extend([r as u32, c as u32, 0]);
            At { path, byte: 0 }
        }
    }
}
fn clear_cell(c: &mut Cell) {
    let p = any_para(&c.blocks).map_or_else(
        || new_para(Style::default(), PFmt::default()),
        |p| empty_like(p),
    );
    c.blocks = vec![p]
}
/// Splits a paragraph. The second half keeps the section end.
pub fn split(blocks: &mut Vec<Block>, at: &At) -> At {
    let i = at.block();
    let Some(c) = container_mut(blocks, at.parent()) else {
        return at.clone();
    };
    let Some(Block::Para(p)) = c.get_mut(i) else {
        return at.clone();
    };
    let p = Arc::make_mut(p);
    let mut b = p.split_off(at.byte.min(p.len()));
    p.fmt.section = None;
    if b.is_empty() {
        b.runs[0].1.object = 0
    }
    if p.is_empty() {
        p.runs[0].1.object = 0
    }
    c.insert(i + 1, Block::Para(Arc::new(b)));
    let mut path = at.path.clone();
    *path.last_mut().unwrap() += 1;
    At { path, byte: 0 }
}
pub fn insert_text(blocks: &mut Vec<Block>, at: &At, s: &str, style: &Style) -> At {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut at = at.clone();
    for (i, part) in s.split('\n').enumerate() {
        if i > 0 {
            at = split(blocks, &at)
        }
        let part: String = part
            .chars()
            .filter(|c| !c.is_control() || matches!(*c, '\t' | PAGE_BREAK))
            .collect();
        if let Some(p) = para_mut(blocks, &at.path) {
            at.byte = at.byte.min(p.len());
            p.insert(at.byte, &part, style);
            at.byte += part.len()
        }
    }
    at
}
/// Inserts blocks at a position. A single paragraph joins the text around it.
pub fn paste(blocks: &mut Vec<Block>, at: &At, mut new: Vec<Block>) -> At {
    if new.is_empty() {
        return at.clone();
    }
    if let [Block::Para(n)] = &new[..] {
        let n = (**n).clone();
        if let Some(p) = para_mut(blocks, &at.path) {
            let end = at.byte + n.len();
            if p.is_empty() {
                let (section, src) = (p.fmt.section.clone(), n.fmt.src.clone());
                *p = n;
                p.fmt.section = section;
                p.fmt.src = src
            } else {
                let tail = p.split_off(at.byte);
                p.append(n);
                p.append(tail)
            }
            return at.with(end);
        }
        return at.clone();
    }
    let next = split(blocks, at);
    let Some(c) = container_mut(blocks, at.parent()) else {
        return at.clone();
    };
    let i = at.block();
    let (mut from, mut to) = (i + 1, next.block());
    if let Block::Para(h) = &mut c[i] {
        if h.is_empty() {
            c.remove(i);
            from -= 1;
            to -= 1
        } else if let Block::Para(n) = &new[0] {
            Arc::make_mut(h).append((**n).clone());
            new.remove(0);
        }
    }
    let n = new.len();
    c.splice(from..from, new);
    to += n;
    // Join the last pasted paragraph with the rest of the split one.
    if let (Some(Block::Para(t)), Some(Block::Para(_))) =
        (c.get(to).cloned(), to.checked_sub(1).and_then(|k| c.get(k)))
    {
        if n > 0 {
            if let Block::Para(l) = &mut c[to - 1] {
                let l = Arc::make_mut(l);
                let byte = l.len();
                l.fmt.section = t.fmt.section.clone();
                l.append((*t).clone());
                c.remove(to);
                let mut path = at.path.clone();
                *path.last_mut().unwrap() = to as u32 - 1;
                return At { path, byte };
            }
        }
    }
    let mut path = at.path.clone();
    *path.last_mut().unwrap() = to as u32;
    At { path, byte: 0 }
}
/// Copies the covered blocks.
pub fn slice(blocks: &[Block], s: &Span) -> Vec<Block> {
    match s {
        Span::Text { parent, a, b } => {
            let Some(c) = container(blocks, parent) else {
                return vec![];
            };
            (a.0..=b.0.min(c.len().saturating_sub(1)))
                .map(|i| match &c[i] {
                    Block::Para(p) => {
                        let s = if i == a.0 { a.1.min(p.len()) } else { 0 };
                        let e = if i == b.0 { b.1.min(p.len()) } else { p.len() };
                        let mut q = p.slice(s..e.max(s));
                        q.fmt.section = None;
                        Block::Para(Arc::new(q))
                    }
                    x => x.clone(),
                })
                .collect()
        }
        Span::Cells {
            table: tp,
            rows,
            cols,
        } => {
            let Some(t) = table(blocks, tp) else {
                return vec![];
            };
            let mut n = (**t).clone();
            n.rows = n
                .rows
                .drain(rows.0..=rows.1.min(t.rows.len() - 1))
                .collect();
            for r in &mut n.rows {
                let mut g = 0;
                r.cells.retain(|c| {
                    let k = g <= cols.1 && g + c.span > cols.0;
                    g += c.span;
                    k
                })
            }
            for c in n.rows[0].cells.iter_mut() {
                if c.merge == VMerge::Continue {
                    c.merge = VMerge::None
                }
            }
            n.cols = n.cols[cols.0..=cols.1.min(t.cols.len() - 1)].to_vec();
            vec![Block::Table(Arc::new(n))]
        }
    }
}
// ---- caret movement ----
pub fn next_stop(d: &Doc, p: &Para, mut i: usize) -> usize {
    loop {
        let n = next_char(&p.text, i);
        if n >= p.len() || !(p.text[i..].starts_with(OBJ) && d.is_mark(p.style_at(n).object)) {
            return n;
        }
        i = n
    }
}
pub fn prev_stop(d: &Doc, p: &Para, mut i: usize) -> usize {
    loop {
        let n = prev_char(&p.text, i);
        if n == 0 || !(p.text[n..].starts_with(OBJ) && d.is_mark(p.style_at(i).object)) {
            return n;
        }
        i = n
    }
}
// ---- tables ----
pub fn col_of(r: &Row, cell: usize) -> usize {
    r.cells[..cell.min(r.cells.len())]
        .iter()
        .map(|c| c.span)
        .sum()
}
pub fn cell_at(r: &Row, col: usize) -> Option<usize> {
    let mut g = 0;
    r.cells.iter().position(|c| {
        g += c.span;
        col < g
    })
}
fn blank_cell(like: Option<&Cell>, span: usize, merge: VMerge) -> Cell {
    let mut c = like.cloned().unwrap_or_else(|| Cell {
        span,
        merge,
        blocks: vec![],
        shade: None,
        borders: [edge(0.5, Color::BLACK); 4],
        valign: 0,
        src: None,
    });
    c.span = span;
    c.merge = merge;
    clear_cell(&mut c);
    c
}
pub fn new_table(rows: usize, cols: usize, width: f32, style: &Style, rtl: bool) -> Table {
    let fmt = PFmt {
        after: Some(0.),
        line: Some(Spacing::Times(1.15)),
        ..Default::default()
    };
    let cell = || Cell {
        span: 1,
        merge: VMerge::None,
        blocks: vec![new_para(clean(style), fmt.clone())],
        shade: None,
        borders: [edge(0.5, rgb(0x7f7f7f)); 4],
        valign: 0,
        src: None,
    };
    Table {
        cols: vec![width / cols as f32; cols],
        rows: (0..rows)
            .map(|_| Row {
                cells: (0..cols).map(|_| cell()).collect(),
                height: 0.,
                exact: false,
                header: false,
                src: None,
            })
            .collect(),
        rtl,
        align: Align::Start,
        indent: 0.,
        pad: [2., 7.2, 2., 7.2],
        src: None,
        wrap: None,
    }
}
pub fn insert_row(t: &mut Table, at: usize, like: usize) {
    let like = &t.rows[like.min(t.rows.len() - 1)];
    let below = t.rows.get(at);
    let mut g = 0;
    let cells = like
        .cells
        .iter()
        .map(|c| {
            let inside = below
                .and_then(|r| r.cells.get(cell_at(r, g)?))
                .is_some_and(|x| x.merge == VMerge::Continue);
            g += c.span;
            blank_cell(
                Some(c),
                c.span,
                if inside {
                    VMerge::Continue
                } else {
                    VMerge::None
                },
            )
        })
        .collect();
    let row = Row {
        cells,
        header: false,
        src: None,
        ..like.clone()
    };
    t.rows.insert(at.min(t.rows.len()), row)
}
pub fn insert_col(t: &mut Table, at: usize) {
    let total: f32 = t.cols.iter().sum();
    let near = at.min(t.cols.len() - 1);
    t.cols.insert(at, t.cols[near]);
    let k = total / t.cols.iter().sum::<f32>();
    t.cols.iter_mut().for_each(|c| *c *= k);
    for r in &mut t.rows {
        let mut g = 0;
        let mut put = r.cells.len();
        let mut wide = false;
        for (i, c) in r.cells.iter_mut().enumerate() {
            if g < at && at < g + c.span {
                c.span += 1;
                wide = true;
                break;
            }
            if g >= at {
                put = i;
                break;
            }
            g += c.span
        }
        if !wide {
            let like = r
                .cells
                .get(put.min(r.cells.len().saturating_sub(1)))
                .cloned();
            let m = match &like {
                // A new cell beside a merged one stays separate.
                Some(c) if c.merge != VMerge::None => VMerge::None,
                _ => VMerge::None,
            };
            r.cells.insert(put, blank_cell(like.as_ref(), 1, m))
        }
    }
}
/// Returns false when nothing is left.
pub fn delete_rows(t: &mut Table, a: usize, b: usize) -> bool {
    let b = b.min(t.rows.len() - 1);
    if let Some(next) = t.rows.get(b + 1).cloned() {
        // A merge that loses its first row continues from the next one.
        let mut g = 0;
        for (i, c) in next.cells.iter().enumerate() {
            if c.merge == VMerge::Continue {
                let top = (0..=b).rev().find_map(|r| {
                    let x = &t.rows[r].cells[cell_at(&t.rows[r], g)?];
                    (x.merge == VMerge::Start).then(|| (r, x.clone()))
                });
                if let Some((r, x)) = top.filter(|x| x.0 >= a) {
                    let _ = r;
                    t.rows[b + 1].cells[i] = x
                }
            }
            g += c.span
        }
    }
    t.rows.drain(a..=b);
    normalize(t);
    !t.rows.is_empty()
}
pub fn delete_cols(t: &mut Table, a: usize, b: usize) -> bool {
    let b = b.min(t.cols.len() - 1);
    for r in &mut t.rows {
        let mut g = 0;
        r.cells.retain_mut(|c| {
            let (s, e) = (g, g + c.span);
            g = e;
            let cut = e.min(b + 1).saturating_sub(s.max(a));
            c.span -= cut;
            c.span > 0
        })
    }
    t.cols.drain(a..=b);
    t.rows.retain(|r| !r.cells.is_empty());
    normalize(t);
    !t.rows.is_empty() && !t.cols.is_empty()
}
/// Drops vertical merges of a single row and continuations without a start.
pub fn normalize(t: &mut Table) {
    let find = |t: &Table, r: usize, g: usize, span: usize| {
        t.rows.get(r).and_then(|row| {
            let i = cell_at(row, g)?;
            (col_of(row, i) == g && row.cells[i].span == span).then(|| row.cells[i].merge)
        })
    };
    for r in 0..t.rows.len() {
        let mut g = 0;
        for c in 0..t.rows[r].cells.len() {
            let (m, span) = (t.rows[r].cells[c].merge, t.rows[r].cells[c].span);
            let above = r
                .checked_sub(1)
                .and_then(|r| find(t, r, g, span))
                .is_some_and(|m| m != VMerge::None);
            let below = find(t, r + 1, g, span) == Some(VMerge::Continue);
            let new = match m {
                VMerge::Continue if !above => {
                    if below {
                        VMerge::Start
                    } else {
                        VMerge::None
                    }
                }
                VMerge::Start if !below => VMerge::None,
                m => m,
            };
            t.rows[r].cells[c].merge = new;
            g += span
        }
    }
}
/// Number of rows a cell covers.
pub fn row_span(t: &Table, r: usize, c: usize) -> usize {
    let row = &t.rows[r];
    if row.cells[c].merge != VMerge::Start {
        return 1;
    }
    let g = col_of(row, c);
    1 + t.rows[r + 1..]
        .iter()
        .take_while(|x| cell_at(x, g).is_some_and(|i| x.cells[i].merge == VMerge::Continue))
        .count()
}
pub fn merge(t: &mut Table, s: &Span) -> (usize, usize) {
    let Span::Cells { rows, cols, .. } = s else {
        return (0, 0);
    };
    let (r0, mut r1) = (rows.0, rows.1.min(t.rows.len() - 1));
    let (mut c0, mut c1) = *cols;
    // Grow until no cell sticks out.
    loop {
        let old = (r1, c0, c1);
        for r in r0..=r1 {
            for c in 0..t.rows[r].cells.len() {
                let g = col_of(&t.rows[r], c);
                let e = g + t.rows[r].cells[c].span - 1;
                if g <= c1 && e >= c0 {
                    c0 = c0.min(g);
                    c1 = c1.max(e);
                    r1 = r1.max(r + row_span(t, r, c) - 1)
                }
            }
        }
        if old == (r1, c0, c1) {
            break;
        }
    }
    let mut all = vec![];
    for r in r0..=r1 {
        let row = &mut t.rows[r];
        let Some(i) = cell_at(row, c0) else { continue };
        let j = cell_at(row, c1).unwrap_or(row.cells.len() - 1);
        for c in &row.cells[i..=j] {
            if c.merge != VMerge::Continue
                && c.blocks
                    .iter()
                    .any(|b| !matches!(b, Block::Para(p) if p.is_empty()))
            {
                all.extend(c.blocks.iter().cloned())
            }
        }
        row.cells.drain(i + 1..=j);
        row.cells[i].span = c1 - c0 + 1;
        row.cells[i].merge = match (r0 == r1, r == r0) {
            (true, _) => VMerge::None,
            (_, true) => VMerge::Start,
            _ => VMerge::Continue,
        };
        clear_cell(&mut row.cells[i])
    }
    let c = cell_at(&t.rows[r0], c0).unwrap_or(0);
    if !all.is_empty() {
        tidy(&mut all, None);
        t.rows[r0].cells[c].blocks = all
    }
    (r0, c)
}
pub fn split_cell(t: &mut Table, r: usize, c: usize) {
    let n = row_span(t, r, c);
    let g = col_of(&t.rows[r], c);
    for k in r..r + n {
        let Some(i) = cell_at(&t.rows[k], g) else {
            continue;
        };
        let row = &mut t.rows[k];
        let span = row.cells[i].span;
        row.cells[i].merge = VMerge::None;
        row.cells[i].span = 1;
        for j in 1..span {
            let b = blank_cell(Some(&row.cells[i]), 1, VMerge::None);
            row.cells.insert(i + j, b)
        }
    }
}
/// Next or previous cell in reading order.
pub fn step_cell(t: &Table, r: usize, c: usize, fwd: bool) -> Option<(usize, usize)> {
    let mut v = t
        .rows
        .iter()
        .enumerate()
        .flat_map(|(r, row)| (0..row.cells.len()).map(move |c| (r, c)))
        .filter(|x| t.rows[x.0].cells[x.1].merge != VMerge::Continue);
    if fwd {
        v.find(|x| *x > (r, c))
    } else {
        v.take_while(|x| *x < (r, c)).last()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn doc(s: &[&str]) -> Vec<Block> {
        s.iter()
            .map(|s| Block::Para(Arc::new(Para::new(s, Style::default(), PFmt::default()))))
            .collect()
    }
    fn text(b: &[Block]) -> String {
        let mut s = String::new();
        plain(b, &mut s);
        s
    }
    #[test]
    fn text_edits() {
        let mut b = doc(&["Hello", "world", "وراق"]);
        let s = span(&b, &at(0, 2), &at(2, 4));
        assert_eq!(text(&slice(&b, &s)), "llo\nworld\nور");
        assert_eq!(delete(&mut b, &s), at(0, 2));
        assert_eq!(text(&b), "Heاق");
        let e = insert_text(&mut b, &at(0, 2), "a\nb", &Style::default());
        assert_eq!((text(&b).as_str(), e), ("Hea\nbاق", at(1, 1)));
        let e = paste(&mut b, &at(0, 1), doc(&["1", "2", "3"]));
        assert_eq!((text(&b).as_str(), e), ("H1\n2\n3ea\nbاق", at(2, 1)));
        let e = paste(&mut b, &at(1, 1), doc(&["x"]));
        assert_eq!((text(&b).as_str(), e), ("H1\n2x\n3ea\nbاق", at(1, 2)));
    }
    #[test]
    fn table_edits() {
        let mut t = new_table(3, 3, 300., &Style::default(), false);
        for r in 0..3 {
            for c in 0..3 {
                t.rows[r].cells[c].blocks = doc(&[&format!("{r}{c}")])
            }
        }
        let mut b = vec![Block::Table(Arc::new(t))];
        b.extend(doc(&["end"]));
        let p = |r, c| At {
            path: vec![0, r, c, 0],
            byte: 0,
        };
        let s = span(&b, &p(0, 1), &p(1, 0));
        assert_eq!(
            s,
            Span::Cells {
                table: vec![0],
                rows: (0, 1),
                cols: (0, 1)
            }
        );
        assert_eq!(span_paras(&b, &s).len(), 4);
        let t = table_mut(&mut b, &[0]).unwrap();
        merge(t, &s);
        assert_eq!(t.rows[0].cells.len(), 2);
        assert_eq!(row_span(t, 0, 0), 2);
        assert_eq!(text(&t.rows[0].cells[0].blocks), "00\n01\n10\n11");
        insert_col(t, 1);
        assert_eq!(t.rows[0].cells[0].span, 3);
        assert_eq!(t.rows[2].cells.len(), 4);
        insert_row(t, 1, 0);
        assert_eq!(row_span(t, 0, 0), 3);
        delete_rows(t, 0, 0);
        assert_eq!(t.rows[0].cells[0].merge, VMerge::Start);
        assert_eq!(text(&t.rows[0].cells[0].blocks), "00\n01\n10\n11");
        delete_cols(t, 0, 1);
        assert_eq!(t.rows[0].cells[0].span, 1);
        split_cell(t, 0, 0);
        assert!(t
            .rows
            .iter()
            .all(|r| r.cells.iter().all(|c| c.merge == VMerge::None)));
        assert!((t.cols.len()) == 2);
        // Walk through the table in both directions.
        let mut q = first_para(&b);
        let mut n = 1;
        while let Some(x) = step_para(&b, &q, true) {
            q = x;
            n += 1
        }
        assert_eq!((q.clone(), n), (vec![1], 10));
        while let Some(x) = step_para(&b, &q, false) {
            q = x;
            n -= 1
        }
        assert_eq!(n, 1);
        // Deleting across the table removes it whole.
        let mut b = [doc(&["a"]), b].concat();
        let s = span(&b, &at(0, 0), &at(2, 1));
        delete(&mut b, &s);
        assert_eq!(text(&b), "nd");
    }
}
