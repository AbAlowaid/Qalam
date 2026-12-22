//! Changes to a workbook. The caller keeps the earlier copy for undo and recalculates afterwards.
use super::book::*;
use super::func::line_order;
use super::input;
use super::parse::{self, parse, Change};
use super::sheet::*;
use super::style::*;
use super::value::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clear {
    All,
    Values,
    Formats,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edges {
    All,
    Outer,
    Inner,
    Top,
    Bottom,
    Left,
    Right,
    Across,
    Down,
    None,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Join {
    All,
    Rows,
    Cols,
}

/// The references a chart holds, for rewriting.
pub fn chart_refs(c: &mut warraq_chart::Chart) -> impl Iterator<Item = &mut Option<String>> {
    c.series
        .iter_mut()
        .flat_map(|s| [&mut s.name_ref, &mut s.values_ref, &mut s.x_ref])
        .chain([&mut c.categories_ref])
}

impl Book {
    pub fn put(&mut self, i: usize, r: u32, c: u32, text: &str) -> Result<(), parse::SyntaxError> {
        let id = self.sheets[i].style(r, c);
        let style = self.styles.get(id);
        let p = input::read(text, style.code(), self.day_first)?;
        let format = p.format.filter(|_| style.format.is_none());
        let styled = format.map(|f| {
            let mut s = (*style).clone();
            s.set_format(f);
            self.styles.intern(s)
        });
        let s = self.sheet_mut(i);
        match p.formula {
            Some(f) => {
                if s.formula(r, c).is_none_or(|x| *x.text != *f) {
                    s.set_formula(r, c, Some(Formula::new(&f)));
                    s.set_value(r, c, Value::Empty);
                }
            }
            None => {
                s.set_formula(r, c, None);
                s.set_value(r, c, p.value);
            }
        }
        if let Some(id) = styled {
            s.set_style(r, c, id);
        }
        Ok(())
    }
    pub fn clear(&mut self, i: usize, ranges: &[Range], what: Clear) {
        let s = self.sheet_mut(i);
        for g in ranges {
            for (r, c) in s.cells_in(*g) {
                if what != Clear::Formats {
                    s.set_formula(r, c, None);
                    s.set_value(r, c, Value::Empty);
                }
                if what != Clear::Values {
                    s.set_own_style(r, c, 0);
                }
            }
            if what != Clear::Values {
                if g.whole_cols() {
                    Arc::make_mut(&mut s.col_styles).retain(|c, _| !(g.c1..=g.c2).contains(c));
                }
                if g.whole_rows() {
                    Arc::make_mut(&mut s.row_styles).retain(|r, _| !(g.r1..=g.r2).contains(r));
                }
                if s.merges.iter().any(|m| g.covers(m)) {
                    Arc::make_mut(&mut s.merges).retain(|m| !g.covers(m));
                }
            }
            if what == Clear::All {
                if s.links.keys().any(|k| g.has(k.r, k.c)) {
                    Arc::make_mut(&mut s.links).retain(|k, _| !g.has(k.r, k.c));
                }
                if s.notes.keys().any(|k| g.has(k.r, k.c)) {
                    Arc::make_mut(&mut s.notes).retain(|k, _| !g.has(k.r, k.c));
                }
                if s.sparks.iter().any(|k| g.has(k.at.r, k.at.c)) {
                    Arc::make_mut(&mut s.sparks).retain(|k| !g.has(k.at.r, k.at.c));
                }
            }
        }
    }
    /// Changes styles. Whole rows and columns store the style once.
    pub fn restyle(&mut self, i: usize, ranges: &[Range], f: impl Fn(&mut Style)) {
        let styles = self.styles.clone();
        let mut seen: HashMap<u32, u32> = HashMap::new();
        let mut map = |id: u32| {
            *seen.entry(id).or_insert_with(|| {
                let mut s = (*styles.get(id)).clone();
                f(&mut s);
                styles.intern(s)
            })
        };
        let s = self.sheet_mut(i);
        for &g in ranges {
            let own = |s: &Sheet| {
                s.cells_in(g)
                    .into_iter()
                    .filter(|(r, c)| s.own_style(*r, *c) != 0)
                    .collect::<Vec<_>>()
            };
            if g.whole_cols() || g.whole_rows() {
                let cells: Vec<_> = own(s)
                    .into_iter()
                    .map(|(r, c)| (r, c, map(s.own_style(r, c))))
                    .collect();
                let mut cross = vec![];
                if g.whole_cols() {
                    for &r in s.row_styles.keys().filter(|_| !g.whole_rows()) {
                        cross.extend(
                            (g.c1..=g.c2)
                                .filter(|c| s.own_style(r, *c) == 0)
                                .map(|c| (r, c, map(s.line_style(r, c)))),
                        );
                    }
                    let m = Arc::make_mut(&mut s.col_styles);
                    for c in g.c1..=g.c2 {
                        let id = map(m.get(&c).copied().unwrap_or(0));
                        m.insert(c, id);
                    }
                    m.retain(|_, v| *v != 0);
                    if g.whole_rows() {
                        Arc::make_mut(&mut s.row_styles)
                            .values_mut()
                            .for_each(|v| *v = map(*v));
                    }
                } else {
                    let cols = s.col_styles.clone();
                    let m = Arc::make_mut(&mut s.row_styles);
                    for r in g.r1..=g.r2 {
                        let had = m.get(&r).copied();
                        let id = map(had.unwrap_or(0));
                        m.insert(r, if id == 0 { PLAIN } else { id });
                        if had.is_none() {
                            cross.extend(cols.iter().map(|(c, id)| (r, *c, map(*id))));
                        }
                    }
                    cross.retain(|(r, c, _)| s.own_style(*r, *c) == 0);
                }
                for (r, c, id) in cells.into_iter().chain(cross) {
                    s.set_style(r, c, id);
                }
            } else {
                for (r, c) in g.cells() {
                    let id = s.style(r, c);
                    s.set_style(r, c, map(id));
                }
            }
        }
    }
    /// Draws or removes borders. The shared edge of the neighbouring cells follows.
    pub fn border(&mut self, i: usize, g: Range, edges: Edges, line: Option<Border>) {
        let line = line.filter(|_| edges != Edges::None);
        let styles = self.styles.clone();
        let s = self.sheet_mut(i);
        // Whole rows and columns are drawn only over the used part.
        let (rows, cols) = s.extent();
        let g = range(
            g.r1,
            g.c1,
            if g.whole_cols() {
                g.r2.min(rows.max(g.r1 + 1) - 1)
            } else {
                g.r2
            },
            if g.whole_rows() {
                g.c2.min(cols.max(g.c1 + 1) - 1)
            } else {
                g.c2
            },
        );
        let mut seen: HashMap<(u32, usize), u32> = HashMap::new();
        let mut put = |r: i64, c: i64, side: usize| {
            if r < 0 || c < 0 || r >= MAX_ROWS as i64 || c >= MAX_COLS as i64 {
                return;
            }
            let (r, c) = (r as u32, c as u32);
            let id = s.style(r, c);
            let new = *seen.entry((id, side)).or_insert_with(|| {
                let mut x = (*styles.get(id)).clone();
                x.borders[side] = line;
                styles.intern(x)
            });
            s.set_style(r, c, new);
        };
        for (r, c) in g.cells() {
            let (top, bottom, left, right) = (r == g.r1, r == g.r2, c == g.c1, c == g.c2);
            use Edges::*;
            let all = matches!(edges, All | None);
            let (r, c) = (r as i64, c as i64);
            if all
                || (top && matches!(edges, Outer | Top))
                || (!top && matches!(edges, Inner | Across))
            {
                put(r, c, TOP);
                put(r - 1, c, BOTTOM);
            }
            if all || (bottom && matches!(edges, Outer | Bottom)) {
                put(r, c, BOTTOM);
                put(r + 1, c, TOP);
            }
            if all
                || (left && matches!(edges, Outer | Left))
                || (!left && matches!(edges, Inner | Down))
            {
                put(r, c, LEFT);
                put(r, c - 1, RIGHT);
            }
            if all || (right && matches!(edges, Outer | Right)) {
                put(r, c, RIGHT);
                put(r, c + 1, LEFT);
            }
        }
    }
    pub fn merge(&mut self, i: usize, g: Range, how: Join) {
        let s = self.sheet_mut(i);
        let g = s.clamp(g).map_or(g, |u| {
            if g.area() > 1 << 20 {
                range(g.r1, g.c1, u.r2, u.c2)
            } else {
                g
            }
        });
        let parts: Vec<Range> = match how {
            Join::All => vec![g],
            Join::Rows => (g.r1..=g.r2).map(|r| range(r, g.c1, r, g.c2)).collect(),
            Join::Cols => (g.c1..=g.c2).map(|c| range(g.r1, c, g.r2, c)).collect(),
        };
        for p in parts.into_iter().filter(|p| !p.is_cell()) {
            Arc::make_mut(&mut s.merges).retain(|m| !m.meets(&p));
            let mut cells = s.cells_in(p);
            cells.sort_unstable();
            // The first value moves to the corner. The rest is dropped.
            if let Some(&(r, c)) = cells.iter().find(|(r, c)| !s.is_empty_at(*r, *c)) {
                let (v, f) = (s.value(r, c), s.formula(r, c).cloned());
                for &(r, c) in &cells {
                    s.set_formula(r, c, None);
                    s.set_value(r, c, Value::Empty);
                }
                s.set_value(p.r1, p.c1, v);
                s.set_formula(p.r1, p.c1, f);
            }
            Arc::make_mut(&mut s.merges).push(p);
        }
    }
    pub fn unmerge(&mut self, i: usize, g: Range) -> bool {
        let hit = self.sheets[i].merges.iter().any(|m| m.meets(&g));
        if hit {
            Arc::make_mut(&mut self.sheet_mut(i).merges).retain(|m| !m.meets(&g));
        }
        hit
    }

    /// Rewrites every formula, name and chart reference of the workbook.
    fn rewrite_all(&mut self, f: impl Fn(&str, &parse::Expr, &Sheet) -> Option<String>) {
        for i in 0..self.sheets.len() {
            let mut out = vec![];
            let s = &self.sheets[i];
            s.each_formula(|r, c, x| {
                if let Ok(e) = &x.parsed().expr {
                    if let Some(t) = f(&x.text, e, s) {
                        out.push((r, c, t));
                    }
                }
            });
            let text = |t: &str| parse(t).ok().and_then(|e| f(t, &e, s));
            let mut objects = s.objects.clone();
            let mut any = false;
            if objects
                .iter()
                .any(|o| matches!(o.kind, ObjectKind::Chart(_)))
            {
                for o in Arc::make_mut(&mut objects) {
                    let ObjectKind::Chart(c) = &mut o.kind else {
                        continue;
                    };
                    let mut n = (**c).clone();
                    let mut hit = false;
                    for x in chart_refs(&mut n) {
                        if let Some(t) = x.as_deref().and_then(text) {
                            *x = Some(t);
                            hit = true;
                        }
                    }
                    if hit {
                        *c = Arc::new(n);
                        any = true;
                    }
                }
            }
            if out.is_empty() && !any {
                continue;
            }
            let s = self.sheet_mut(i);
            for (r, c, t) in out {
                s.set_formula(r, c, Some(Formula::new(&t)));
            }
            if any {
                s.objects = objects;
            }
        }
        let owner = &self.sheets[0];
        let mut names = (*self.names).clone();
        let mut any = false;
        for n in names.values_mut() {
            if let Some(t) = parse(&n.text).ok().and_then(|e| f(&n.text, &e, owner)) {
                n.text = t.into();
                any = true;
            }
        }
        if any {
            self.names = Arc::new(names);
        }
    }
    /// Inserts lines at `at`, or deletes them when `count` is negative. Everything that refers to them follows.
    pub fn shift_lines(&mut self, i: usize, rows: bool, at: u32, count: i64) {
        let (name, id) = (self.sheets[i].name.clone(), self.sheets[i].id);
        self.rewrite_all(|t, e, s| parse::shift(t, e, &s.name, &name, rows, at, count));
        let max = if rows { MAX_ROWS } else { MAX_COLS };
        let line = |p: u32| parse::shift_line(p, at, count, max);
        let span = |g: &Range| -> Option<Range> {
            if rows {
                parse::shift_span(g.r1, g.r2, at, count, max).map(|(a, b)| range(a, g.c1, b, g.c2))
            } else {
                parse::shift_span(g.c1, g.c2, at, count, max).map(|(a, b)| range(g.r1, a, g.r2, b))
            }
        };
        let place = |x: Cell| {
            if rows {
                line(x.r).map(|r| cell(r, x.c))
            } else {
                line(x.c).map(|c| cell(x.r, c))
            }
        };
        let s = self.sheet_mut(i);
        s.drop_spills();
        s.move_lines(rows, line);
        let styles = if rows {
            &mut s.row_styles
        } else {
            &mut s.col_styles
        };
        let old = std::mem::take(Arc::make_mut(styles));
        *Arc::make_mut(styles) = old
            .into_iter()
            .filter_map(|(k, v)| line(k).map(|k| (k, v)))
            .collect();
        if rows {
            s.heights = Arc::new(s.heights.shifted(line));
        } else {
            s.widths = Arc::new(s.widths.shifted(line));
        }
        let groups = if rows {
            &mut s.row_groups
        } else {
            &mut s.col_groups
        };
        *groups = Arc::new(
            groups
                .iter()
                .filter_map(|(k, v)| line(*k).map(|k| (k, *v)))
                .collect(),
        );
        // New lines look like the line before them.
        if count > 0 && at > 0 {
            let n = count.min(1000) as u32;
            let used = s.extent();
            for k in 0..if rows { used.1 } else { used.0 } {
                let own = if rows {
                    s.own_style(at - 1, k)
                } else {
                    s.own_style(k, at - 1)
                };
                if own != 0 {
                    for j in 0..n {
                        if rows {
                            s.set_own_style(at + j, k, own)
                        } else {
                            s.set_own_style(k, at + j, own)
                        }
                    }
                }
            }
        }
        s.merges = Arc::new(
            s.merges
                .iter()
                .filter_map(span)
                .filter(|m| !m.is_cell())
                .collect(),
        );
        s.links = Arc::new(
            s.links
                .iter()
                .filter_map(|(k, v)| Some((place(*k)?, v.clone())))
                .collect(),
        );
        s.notes = Arc::new(
            s.notes
                .iter()
                .filter_map(|(k, v)| Some((place(*k)?, v.clone())))
                .collect(),
        );
        let frozen = if rows {
            &mut s.freeze.r
        } else {
            &mut s.freeze.c
        };
        if at < *frozen {
            *frozen = if count > 0 {
                *frozen + count as u32
            } else {
                *frozen - ((-count) as u32).min(*frozen - at)
            };
        }
        s.filter = s.filter.take().and_then(|f| {
            let cols = f
                .cols
                .iter()
                .filter_map(|(k, v)| Some((if rows { *k } else { line(*k)? }, v.clone())))
                .collect();
            Some(Arc::new(Filter {
                range: span(&f.range)?,
                cols,
            }))
        });
        let list = |v: &[Range]| v.iter().filter_map(span).collect::<Vec<_>>();
        s.rules = Arc::new(
            s.rules
                .iter()
                .map(|x| Rule {
                    ranges: list(&x.ranges),
                    ..x.clone()
                })
                .filter(|x| !x.ranges.is_empty())
                .collect(),
        );
        s.checks = Arc::new(
            s.checks
                .iter()
                .map(|x| Check {
                    ranges: list(&x.ranges),
                    ..x.clone()
                })
                .filter(|x| !x.ranges.is_empty())
                .collect(),
        );
        for o in Arc::make_mut(&mut s.objects) {
            o.at = place(o.at).unwrap_or(if rows {
                cell(at, o.at.c)
            } else {
                cell(o.at.r, at)
            });
        }
        if let Some(a) = s.page.area {
            Arc::make_mut(&mut s.page).area = span(&a);
        }
        self.tables = if self.tables.iter().any(|t| t.sheet == id) {
            Arc::new(
                self.tables
                    .iter()
                    .filter_map(|t| {
                        if t.sheet == id {
                            span(&t.range).map(|g| Table {
                                range: g,
                                ..t.clone()
                            })
                        } else {
                            Some(t.clone())
                        }
                    })
                    .collect(),
            )
        } else {
            self.tables.clone()
        };
        for k in 0..self.sheets.len() {
            let own = self.sheets[k].id;
            if self.sheets[k]
                .sparks
                .iter()
                .any(|x| own == id || x.sheet == Some(id))
            {
                let v = self.sheets[k].sparks.iter();
                let v = v
                    .filter_map(|x| {
                        Some(Spark {
                            at: if own == id { place(x.at)? } else { x.at },
                            src: if x.sheet.unwrap_or(own) == id {
                                span(&x.src)?
                            } else {
                                x.src
                            },
                            ..x.clone()
                        })
                    })
                    .collect();
                self.sheet_mut(k).sparks = Arc::new(v);
            }
            if let Some(p) = self.sheets[k].pivot.clone().filter(|p| p.sheet == id) {
                if let Some(g) = span(&p.src) {
                    self.sheet_mut(k).pivot = Some(Arc::new(super::pivot::Pivot {
                        src: g,
                        ..(*p).clone()
                    }));
                }
            }
        }
    }

    pub fn add_sheet(&mut self, at: usize, name: &str, rtl: bool) -> usize {
        let mut s = Sheet::new(self.new_id(), name);
        s.rtl = rtl;
        let at = at.min(self.sheets.len());
        self.sheets.insert(at, Arc::new(s));
        self.active = at;
        at
    }
    pub fn delete_sheet(&mut self, i: usize) -> bool {
        if self
            .sheets
            .iter()
            .enumerate()
            .filter(|(k, s)| *k != i && !s.hidden)
            .count()
            == 0
        {
            return false;
        }
        let s = self.sheets.remove(i);
        if self.active > i || self.active >= self.sheets.len() {
            self.active = self.active.saturating_sub(1);
        }
        while self.sheets[self.active].hidden {
            self.active = (self.active + 1) % self.sheets.len();
        }
        if self.names.keys().any(|k| k.0 == Some(s.id)) {
            Arc::make_mut(&mut self.names).retain(|k, _| k.0 != Some(s.id));
        }
        if self.tables.iter().any(|t| t.sheet == s.id) {
            Arc::make_mut(&mut self.tables).retain(|t| t.sheet != s.id);
        }
        self.rewrite_all(|t, e, _| {
            parse::rewrite(t, e, |r| {
                if r.sheet.as_ref().is_some_and(|n| eq_text(n, &s.name)) {
                    Change::Broken
                } else {
                    Change::Keep
                }
            })
        });
        true
    }
    /// Says what is wrong with a sheet name, if anything.
    pub fn check_name(&self, i: Option<usize>, name: &str) -> Result<(), [&'static str; 2]> {
        let n = name.trim();
        if n.is_empty()
            || n.chars().count() > 31
            || n.contains(['[', ']', ':', '*', '?', '/', '\\'])
            || n.starts_with('\'')
            || n.ends_with('\'')
        {
            return Err([
                "A sheet name needs 1 to 31 characters without [ ] : * ? / \\",
                "يحتاج اسم الورقة إلى 1 إلى 31 حرفاً دون [ ] : * ? / \\",
            ]);
        }
        if self.find(n).is_some_and(|k| Some(k) != i) {
            return Err([
                "Another sheet already has this name",
                "توجد ورقة أخرى بهذا الاسم",
            ]);
        }
        Ok(())
    }
    pub fn rename_sheet(&mut self, i: usize, name: &str) {
        let (from, to) = (self.sheets[i].name.clone(), name.trim());
        if *from == *to {
            return;
        }
        self.rewrite_all(|t, e, _| parse::rename(t, e, &from, to));
        self.sheet_mut(i).name = to.into();
    }
    pub fn duplicate_sheet(&mut self, i: usize) -> usize {
        let mut s = (*self.sheets[i]).clone();
        let from = s.name.clone();
        let short: String = from.chars().take(26).collect();
        let name = (2..)
            .map(|k| format!("{short} ({k})"))
            .find(|n| self.find(n).is_none())
            .unwrap_or_default();
        s.id = self.new_id();
        s.name = name.as_str().into();
        s.hidden = false;
        s.pivot = None;
        // References of the copied charts keep pointing at the copy.
        for o in Arc::make_mut(&mut s.objects) {
            o.id = self.new_id();
            if let ObjectKind::Chart(c) = &mut o.kind {
                for x in chart_refs(Arc::make_mut(c)) {
                    if let Some(t) = x
                        .as_ref()
                        .and_then(|t| parse::rename(t, &parse(t).ok()?, &from, &name))
                    {
                        *x = Some(t);
                    }
                }
            }
        }
        self.sheets.insert(i + 1, Arc::new(s));
        self.active = i + 1;
        i + 1
    }
    pub fn set_name(&mut self, name: &str, text: &str, scope: Option<u32>) -> bool {
        let first = name
            .chars()
            .next()
            .is_some_and(|c| is_letter(c) || c == '_');
        if !first
            || !name.chars().all(is_word)
            || parse_cell(name).is_some()
            || parse(text.trim_start_matches('=')).is_err()
        {
            return false;
        }
        let n = Name {
            name: name.into(),
            scope,
            text: text.trim_start_matches('=').into(),
        };
        Arc::make_mut(&mut self.names).insert((scope, name.to_uppercase()), n);
        true
    }

    /// Sorts rows by columns. Rows hidden by a filter stay where they are, and blanks go last.
    pub fn sort(&mut self, i: usize, g: Range, keys: &[(u32, bool)], header: bool) {
        let s = &self.sheets[i];
        let Some(u) = s.clamp(g) else { return };
        let first = g.r1 + header as u32;
        let rows: Vec<u32> = (first..=u.r2)
            .filter(|r| !s.heights.full(*r).filtered)
            .collect();
        if rows.len() < 2 {
            return;
        }
        let cols: Vec<(Vec<Value>, bool)> = keys
            .iter()
            .map(|(c, down)| (rows.iter().map(|r| s.value(*r, *c)).collect(), *down))
            .collect();
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|a, b| {
            cols.iter()
                .map(|(v, down)| line_order(&v[*a], &v[*b], *down))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.reorder(i, range(first, g.c1, u.r2, u.c2), &rows, &order);
    }
    fn reorder(&mut self, i: usize, g: Range, rows: &[u32], order: &[usize]) {
        type Kept = (Value, Option<Arc<Formula>>, u32);
        let s = self.sheet_mut(i);
        s.drop_spills();
        for c in g.c1..=g.c2 {
            let old: Vec<Kept> = rows
                .iter()
                .map(|&r| (s.value(r, c), s.formula(r, c).cloned(), s.own_style(r, c)))
                .collect();
            for (k, &from) in order.iter().enumerate() {
                if k == from {
                    continue;
                }
                let r = rows[k];
                let (v, f, style) = &old[from];
                let f = f.as_ref().map(|f| {
                    let new =
                        f.parsed().expr.as_ref().ok().and_then(|e| {
                            parse::offset(&f.text, e, r as i64 - rows[from] as i64, 0)
                        });
                    new.map_or_else(|| f.clone(), |t| Formula::new(&t))
                });
                s.set_value(r, c, v.clone());
                s.set_formula(r, c, f);
                s.set_own_style(r, c, *style);
            }
        }
        let place: HashMap<u32, u32> = order
            .iter()
            .enumerate()
            .map(|(k, from)| (rows[*from], rows[k]))
            .collect();
        let map = |k: &Cell| {
            if g.has(k.r, k.c) {
                cell(place.get(&k.r).copied().unwrap_or(k.r), k.c)
            } else {
                *k
            }
        };
        if !s.links.is_empty() {
            s.links = Arc::new(s.links.iter().map(|(k, v)| (map(k), v.clone())).collect());
        }
        if !s.notes.is_empty() {
            s.notes = Arc::new(s.notes.iter().map(|(k, v)| (map(k), v.clone())).collect());
        }
    }
    /// Removes rows that repeat earlier ones in the chosen columns. Returns how many were removed.
    pub fn dedupe(&mut self, i: usize, g: Range, cols: &[u32], header: bool) -> usize {
        let s = &self.sheets[i];
        let Some(u) = s.clamp(g) else { return 0 };
        let first = g.r1 + header as u32;
        let mut seen = HashSet::new();
        let (mut keep, mut gone) = (vec![], 0);
        for r in first..=u.r2 {
            let k: Vec<_> = cols
                .iter()
                .map(|c| super::eval::Key::of(&s.value(r, *c)))
                .collect();
            if seen.insert(k) {
                keep.push(r)
            } else {
                gone += 1
            }
        }
        if gone > 0 {
            let rows: Vec<u32> = (first..=u.r2).collect();
            let order: Vec<usize> = keep.iter().map(|r| (r - first) as usize).collect();
            let all = range(first, g.c1, u.r2, u.c2);
            self.reorder(i, all, &rows, &order);
            self.clear(
                i,
                &[range(first + keep.len() as u32, g.c1, u.r2, u.c2)],
                Clear::All,
            );
        }
        gone
    }
    /// Splits text into the columns to its right.
    pub fn split(&mut self, i: usize, g: Range, by: &str, merge: bool) -> usize {
        let Some(g) = self.sheets[i].clamp(range(g.r1, g.c1, g.r2, g.c1)) else {
            return 0;
        };
        let mut n = 0;
        for r in g.r1..=g.r2 {
            let Value::Text(t) = self.sheets[i].value(r, g.c1) else {
                continue;
            };
            let parts: Vec<&str> = if by.is_empty() {
                t.split_whitespace().collect()
            } else {
                t.split(by)
                    .map(str::trim)
                    .filter(|x| !merge || !x.is_empty())
                    .collect()
            };
            if parts.len() < 2 {
                continue;
            }
            n += 1;
            for (k, p) in parts.iter().enumerate().take((MAX_COLS - g.c1) as usize) {
                let c = g.c1 + k as u32;
                if self.put(i, r, c, p).is_err() {
                    let _ = self.put(i, r, c, &format!("'{p}"));
                }
            }
        }
        n
    }

    /// Hides the rows that do not pass the sheet's filter.
    pub fn filter(&mut self, i: usize) {
        let s = &self.sheets[i];
        let mut hide: HashSet<u32> = HashSet::new();
        if let Some(f) = s.filter.clone() {
            let last = f.range.r2.min(s.extent().0.max(1) - 1);
            for (c, by) in &f.cols {
                let rows: Vec<u32> = (f.range.r1 + 1..=last).collect();
                hide.extend(self.failing(i, *c, by, &rows));
            }
        }
        let s = &self.sheets[i];
        let old: Vec<u32> = s
            .heights
            .entries()
            .filter(|x| x.1.filtered)
            .map(|x| x.0)
            .collect();
        if old.len() == hide.len() && old.iter().all(|r| hide.contains(r)) {
            return;
        }
        let all: Vec<u32> = old.into_iter().chain(hide.iter().copied()).collect();
        Arc::make_mut(&mut self.sheet_mut(i).heights)
            .edit(all, |r, x| x.filtered = hide.contains(&r));
    }
    fn failing(&self, i: usize, c: u32, by: &FilterBy, rows: &[u32]) -> Vec<u32> {
        let s = &self.sheets[i];
        let text = |r: u32| self.text(s, r, c);
        let (op, a, b) = match by {
            FilterBy::Hide(set) => {
                return rows
                    .iter()
                    .copied()
                    .filter(|r| set.contains(text(*r).trim()))
                    .collect()
            }
            FilterBy::Cond { op, a, b } => (*op, a, b),
        };
        let typed = |t: &str| {
            input::read(t, "General", self.day_first).map_or_else(|_| t.into(), |p| p.value)
        };
        let (x, y) = (typed(a), typed(b));
        let nums = || {
            rows.iter()
                .filter_map(|r| s.value(*r, c).num())
                .collect::<Vec<f64>>()
        };
        let mean = || {
            let v = nums();
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        let edge = |down: bool| {
            let mut v = nums();
            v.sort_by(|a, b| if down { b.total_cmp(a) } else { a.total_cmp(b) });
            let k = (x.num().unwrap_or(10.).max(1.) as usize).min(v.len());
            v.get(k.wrapping_sub(1)).copied()
        };
        let limit = match op {
            FilterOp::Top => edge(true),
            FilterOp::Bottom => edge(false),
            FilterOp::Above | FilterOp::Below => Some(mean()),
            _ => None,
        };
        let la = a.to_lowercase();
        rows.iter()
            .copied()
            .filter(|&r| {
                let v = s.value(r, c);
                let t = || text(r).to_lowercase();
                let order = |o: &Value| (!v.is_blank() && v.same_type(o)).then(|| compare(&v, o));
                let same = || v.same_type(&x) && compare(&v, &x).is_eq() || t() == la;
                !match op {
                    FilterOp::Equal => same(),
                    FilterOp::NotEqual => !same(),
                    FilterOp::Contains => t().contains(&la),
                    FilterOp::NotContains => !t().contains(&la),
                    FilterOp::Begins => t().starts_with(&la),
                    FilterOp::Ends => t().ends_with(&la),
                    FilterOp::Greater => order(&x).is_some_and(|o| o.is_gt()),
                    FilterOp::GreaterEqual => order(&x).is_some_and(|o| o.is_ge()),
                    FilterOp::Less => order(&x).is_some_and(|o| o.is_lt()),
                    FilterOp::LessEqual => order(&x).is_some_and(|o| o.is_le()),
                    FilterOp::Between => {
                        order(&x).is_some_and(|o| o.is_ge()) && order(&y).is_some_and(|o| o.is_le())
                    }
                    FilterOp::Blank => v.is_blank(),
                    FilterOp::NotBlank => !v.is_blank(),
                    FilterOp::Top => v.num().zip(limit).is_some_and(|(n, l)| n >= l),
                    FilterOp::Bottom => v.num().zip(limit).is_some_and(|(n, l)| n <= l),
                    FilterOp::Below => v.num().zip(limit).is_some_and(|(n, l)| n < l),
                    _ => v.num().zip(limit).is_some_and(|(n, l)| n > l),
                }
            })
            .collect()
    }
    /// The distinct texts of a filtered column with their counts, in value order.
    pub fn choices(&self, i: usize, c: u32) -> Vec<(Arc<str>, usize)> {
        let s = &self.sheets[i];
        let Some(f) = &s.filter else { return vec![] };
        let last = f.range.r2.min(s.extent().0.max(1) - 1);
        // Rows hidden by the other columns are left out.
        let rows: Vec<u32> = (f.range.r1 + 1..=last).collect();
        let hide: HashSet<u32> = f
            .cols
            .iter()
            .filter(|x| *x.0 != c)
            .flat_map(|(c, by)| self.failing(i, *c, by, &rows))
            .collect();
        let mut map: HashMap<Arc<str>, (Value, usize)> = HashMap::new();
        for r in rows.into_iter().filter(|r| !hide.contains(r)) {
            let e = map
                .entry(self.text(s, r, c).trim().into())
                .or_insert_with(|| (s.value(r, c), 0));
            e.1 += 1;
        }
        let mut v: Vec<_> = map.into_iter().collect();
        v.sort_by(|a, b| line_order(&a.1 .0, &b.1 .0, false).then_with(|| a.0.cmp(&b.0)));
        v.into_iter().map(|(t, (_, n))| (t, n)).collect()
    }
    pub fn hide(&mut self, i: usize, rows: bool, a: u32, b: u32, hidden: bool) {
        let s = self.sheet_mut(i);
        Arc::make_mut(if rows { &mut s.heights } else { &mut s.widths })
            .edit(a..=b, |_, x| x.hidden = hidden);
    }
    pub fn resize(
        &mut self,
        i: usize,
        rows: bool,
        lines: impl IntoIterator<Item = u32>,
        size: f32,
        fixed: bool,
    ) {
        let s = self.sheet_mut(i);
        Arc::make_mut(if rows { &mut s.heights } else { &mut s.widths }).edit(lines, |_, x| {
            x.size = size;
            x.fixed = fixed;
            x.hidden = false;
        });
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub case: bool,
    pub whole: bool,
    pub regex: bool,
    pub formulas: bool,
}
impl Query {
    fn pattern(&self) -> Option<regex::Regex> {
        let p = if self.regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        let p = if self.whole { format!("^(?:{p})$") } else { p };
        regex::RegexBuilder::new(&p)
            .case_insensitive(!self.case)
            .size_limit(1 << 22)
            .build()
            .ok()
            .filter(|_| !self.text.is_empty())
    }
    fn subject(&self, b: &Book, i: usize, r: u32, c: u32) -> String {
        match b.sheets[i].formula(r, c) {
            Some(f) if self.formulas => format!("={}", f.text),
            _ => b.text(&b.sheets[i], r, c),
        }
    }
    /// Matching cells in reading order.
    pub fn find(
        &self,
        b: &Book,
        sheets: impl IntoIterator<Item = usize>,
        scope: Option<&[Range]>,
    ) -> Vec<(usize, Cell)> {
        let Some(re) = self.pattern() else {
            return vec![];
        };
        let mut out = vec![];
        for i in sheets {
            let Some(u) = b.sheets[i].used() else {
                continue;
            };
            let mut v = vec![];
            let mut look = |g: Range| {
                b.sheets[i].each_cell(g, |r, c| {
                    if !b.sheets[i].is_empty_at(r, c) && re.is_match(&self.subject(b, i, r, c)) {
                        v.push((r, c));
                    }
                })
            };
            match scope {
                Some(s) => s.iter().filter_map(|g| u.intersect(g)).for_each(look),
                None => look(u),
            }
            v.sort_unstable();
            v.dedup();
            out.extend(v.into_iter().map(|(r, c)| (i, cell(r, c))));
        }
        out
    }
    /// Replaces the matches in given cells. Spilled results belong to their formula and stay.
    pub fn replace(&self, b: &mut Book, hits: &[(usize, Cell)], with: &str) -> usize {
        let Some(re) = self.pattern() else { return 0 };
        let with = if self.regex {
            super::func::replacement(with)
        } else {
            with.replace('$', "$$")
        };
        let mut n = 0;
        for &(i, x) in hits {
            let s = &b.sheets[i];
            if s.spill_owner(x.r, x.c).is_some() {
                continue;
            }
            let old = match s.formula(x.r, x.c) {
                Some(f) => format!("={}", f.text),
                None => self.subject(b, i, x.r, x.c),
            };
            let new = re.replace_all(&old, with.as_str());
            if new != old && b.put(i, x.r, x.c, &new).is_ok() {
                n += 1;
            }
        }
        n
    }
}

/// Copied cells. They can be pasted into any open workbook.
#[derive(Clone, Debug)]
pub struct Clip {
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<ClipCell>,
    pub merges: Vec<Range>,
    pub widths: Vec<f32>,
    pub from: Range,
    pub sheet: u32,
}
#[derive(Clone, Debug)]
pub struct ClipCell {
    pub at: Cell,
    pub value: Value,
    pub formula: Option<Arc<Formula>>,
    pub style: Arc<Style>,
    pub link: Option<Link>,
    pub note: Option<Note>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Paste {
    #[default]
    All,
    Values,
    Formulas,
    Formats,
    Widths,
    ValuesFormats,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteOp {
    Add,
    Sub,
    Mul,
    Div,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PasteHow {
    pub what: Paste,
    pub op: Option<PasteOp>,
    pub transpose: bool,
    pub skip_blanks: bool,
    pub cut: bool,
}
impl Book {
    pub fn copy(&self, i: usize, g: Range) -> Clip {
        let s = &self.sheets[i];
        let mut rows: BTreeMap<u32, u32> = BTreeMap::new();
        // Rows hidden by a filter are not copied.
        let u = s.clamp(g);
        let last = u.map_or(g.r1, |u| u.r2);
        let mut n = 0;
        for r in g.r1..=last {
            if !s.heights.full(r).filtered {
                rows.insert(r, n);
                n += 1;
            }
        }
        let total = n + (g.r2 - last.min(g.r2));
        let mut cells = vec![];
        let styled = !s.col_styles.is_empty() || !s.row_styles.is_empty();
        let area = if g.area() <= 100_000 && styled {
            Some(g)
        } else {
            u
        };
        let mut add = |r: u32, c: u32| {
            let Some(&k) = rows.get(&r) else { return };
            let x = cell(r, c);
            let owner = s.spill_owner(r, c).filter(|o| g.has(o.r, o.c));
            let value = if owner.is_some() {
                Value::Empty
            } else {
                s.value(r, c)
            };
            cells.push(ClipCell {
                at: cell(k, c - g.c1),
                value,
                formula: s.formula(r, c).cloned(),
                style: self.styles.get(s.style(r, c)),
                link: s.links.get(&x).cloned(),
                note: s.notes.get(&x).cloned(),
            });
        };
        match area {
            Some(a) if styled => a.cells().for_each(|(r, c)| add(r, c)),
            Some(a) => s.each_cell(a, &mut add),
            None => {}
        }
        for x in s
            .links
            .keys()
            .chain(s.notes.keys())
            .filter(|x| g.has(x.r, x.c))
        {
            if !cells
                .iter()
                .any(|k: &ClipCell| rows.get(&x.r) == Some(&k.at.r) && k.at.c == x.c - g.c1)
            {
                let Some(&k) = rows.get(&x.r) else { continue };
                cells.push(ClipCell {
                    at: cell(k, x.c - g.c1),
                    value: Value::Empty,
                    formula: None,
                    style: self.styles.get(s.style(x.r, x.c)),
                    link: s.links.get(x).cloned(),
                    note: s.notes.get(x).cloned(),
                });
            }
        }
        let same = rows.iter().all(|(r, k)| r - g.r1 == *k);
        Clip {
            rows: total.max(1),
            cols: g.cols(),
            cells,
            merges: s
                .merges
                .iter()
                .filter(|m| same && g.covers(m))
                .map(|m| range(m.r1 - g.r1, m.c1 - g.c1, m.r2 - g.r1, m.c2 - g.c1))
                .collect(),
            widths: (g.c1..=g.c2.min(g.c1 + 512))
                .map(|c| s.widths.full(c).size)
                .collect(),
            from: g,
            sheet: s.id,
        }
    }
    /// Pastes at the start of `dest`, repeating the block when `dest` is a whole multiple of it.
    /// Returns the filled range, or None when it does not fit on the sheet.
    pub fn paste(&mut self, i: usize, dest: Range, clip: &Clip, how: PasteHow) -> Option<Range> {
        let (h, w) = if how.transpose {
            (clip.cols, clip.rows)
        } else {
            (clip.rows, clip.cols)
        };
        let times = |d: u32, n: u32| {
            if d > n && d.is_multiple_of(n) {
                d / n
            } else {
                1
            }
        };
        let (tr, tc) = if how.cut {
            (1, 1)
        } else {
            (times(dest.rows(), h), times(dest.cols(), w))
        };
        let (at, full) = (dest.start(), (h as u64 * tr as u64, w as u64 * tc as u64));
        // A whole column or row can only land at the edge. Its empty tail is dropped elsewhere.
        let used = clip
            .cells
            .iter()
            .fold((0, 0), |a, x| (a.0.max(x.at.r + 1), a.1.max(x.at.c + 1)));
        let used = if how.transpose {
            (used.1, used.0)
        } else {
            used
        };
        if at.r as u64 + (used.0 as u64) > MAX_ROWS as u64
            || at.c as u64 + used.1 as u64 > MAX_COLS as u64
        {
            return None;
        }
        let area = range(
            at.r,
            at.c,
            (at.r as u64 + full.0 - 1).min(MAX_ROWS as u64 - 1) as u32,
            (at.c as u64 + full.1 - 1).min(MAX_COLS as u64 - 1) as u32,
        );
        if how.what == Paste::Widths {
            for (k, v) in clip.widths.iter().enumerate() {
                self.resize(
                    i,
                    false,
                    [at.c + k as u32].into_iter().filter(|c| *c < MAX_COLS),
                    *v,
                    true,
                );
            }
            return Some(area);
        }
        let same_sheet = self.sheets[i].id == clip.sheet;
        if how.cut {
            if let Some(k) = self.by_id(clip.sheet) {
                self.clear(k, &[clip.from], Clear::All);
            }
        }
        let (values, formats) = (
            matches!(
                how.what,
                Paste::All | Paste::Values | Paste::Formulas | Paste::ValuesFormats
            ),
            matches!(how.what, Paste::All | Paste::Formats),
        );
        if !how.skip_blanks && how.op.is_none() {
            let what = match (values, formats) {
                (true, true) => Clear::All,
                (true, false) => Clear::Values,
                _ => Clear::Formats,
            };
            self.clear(i, &[area], what);
        }
        let mut ids: HashMap<*const Style, u32> = HashMap::new();
        for a in 0..tr {
            for b in 0..tc {
                for x in &clip.cells {
                    let (dr, dc) = if how.transpose {
                        (x.at.c, x.at.r)
                    } else {
                        (x.at.r, x.at.c)
                    };
                    let (r, c) = (at.r + a * h + dr, at.c + b * w + dc);
                    if r >= MAX_ROWS
                        || c >= MAX_COLS
                        || (how.skip_blanks && x.value.is_empty() && x.formula.is_none())
                    {
                        continue;
                    }
                    if values {
                        let old = self.sheets[i].value(r, c);
                        let s = self.sheet_mut(i);
                        match (&x.formula, how.op) {
                            (Some(f), None) if matches!(how.what, Paste::All | Paste::Formulas) => {
                                let (mr, mc) = (
                                    r as i64 - (clip.from.r1 + x.at.r) as i64,
                                    c as i64 - (clip.from.c1 + x.at.c) as i64,
                                );
                                let new = if how.cut || how.transpose {
                                    None
                                } else {
                                    f.parsed()
                                        .expr
                                        .as_ref()
                                        .ok()
                                        .and_then(|e| parse::offset(&f.text, e, mr, mc))
                                };
                                s.set_value(r, c, Value::Empty);
                                s.set_formula(
                                    r,
                                    c,
                                    Some(new.map_or_else(|| f.clone(), |t| Formula::new(&t))),
                                );
                            }
                            (_, None) => {
                                s.set_formula(r, c, None);
                                s.set_value(r, c, x.value.clone());
                            }
                            (_, Some(op)) => {
                                if let Some(n) = x.value.num() {
                                    let o = old.num().unwrap_or(0.);
                                    let v = match op {
                                        PasteOp::Add => Value::finite(o + n),
                                        PasteOp::Sub => Value::finite(o - n),
                                        PasteOp::Mul => Value::finite(o * n),
                                        PasteOp::Div if n == 0. => Error::Div0.into(),
                                        PasteOp::Div => Value::finite(o / n),
                                    };
                                    s.set_formula(r, c, None);
                                    s.set_value(r, c, v);
                                }
                            }
                        }
                    }
                    if formats {
                        let id = *ids
                            .entry(Arc::as_ptr(&x.style))
                            .or_insert_with(|| self.styles.intern((*x.style).clone()));
                        self.sheet_mut(i).set_style(r, c, id);
                    } else if how.what == Paste::ValuesFormats {
                        let mut st = (*self.style_at(&self.sheets[i], r, c)).clone();
                        st.format.clone_from(&x.style.format);
                        let id = self.styles.intern(st);
                        self.sheet_mut(i).set_style(r, c, id);
                    }
                    if how.what == Paste::All {
                        if let Some(l) = &x.link {
                            Arc::make_mut(&mut self.sheet_mut(i).links)
                                .insert(cell(r, c), l.clone());
                        }
                        if let Some(n) = &x.note {
                            Arc::make_mut(&mut self.sheet_mut(i).notes)
                                .insert(cell(r, c), n.clone());
                        }
                    }
                }
                if formats && !clip.merges.is_empty() {
                    let m = Arc::make_mut(&mut self.sheet_mut(i).merges);
                    for x in &clip.merges {
                        let x = if how.transpose {
                            range(x.c1, x.r1, x.c2, x.r2)
                        } else {
                            *x
                        };
                        let g = range(
                            at.r + a * h + x.r1,
                            at.c + b * w + x.c1,
                            at.r + a * h + x.r2,
                            at.c + b * w + x.c2,
                        );
                        m.retain(|y| !y.meets(&g));
                        m.push(g);
                    }
                }
            }
        }
        if how.cut {
            let to = self.sheets[i].name.clone();
            if let Some(from) = self.by_id(clip.sheet).map(|k| self.sheets[k].name.clone()) {
                let (dr, dc, src) = (
                    at.r as i64 - clip.from.r1 as i64,
                    at.c as i64 - clip.from.c1 as i64,
                    clip.from,
                );
                self.rewrite_all(|t, e, s| {
                    parse::rewrite(t, e, |x| {
                        // A moved formula sits on its new sheet, so its own references are read there.
                        if !eq_text(x.sheet.as_deref().unwrap_or(&s.name), &from)
                            || !src.covers(&x.range())
                        {
                            return Change::Keep;
                        }
                        let n = |v: u32, d: i64, m: u32| {
                            u32::try_from(v as i64 + d).ok().filter(|v| *v < m)
                        };
                        match (
                            n(x.r1, dr, MAX_ROWS),
                            n(x.r2, dr, MAX_ROWS),
                            n(x.c1, dc, MAX_COLS),
                            n(x.c2, dc, MAX_COLS),
                        ) {
                            (Some(r1), Some(r2), Some(c1), Some(c2)) => Change::To(parse::Ref {
                                r1,
                                r2,
                                c1,
                                c2,
                                sheet: if same_sheet {
                                    x.sheet.clone()
                                } else {
                                    Some(to.clone())
                                },
                                ..x.clone()
                            }),
                            _ => Change::Broken,
                        }
                    })
                });
            }
        }
        Some(area)
    }
}
