//! Keeps formula results up to date. Every formula registers what it reads, so an edit recalculates only what
//! depends on it, in order. A range read by many formulas is one node of the graph.
use super::book::Book;
use super::eval::{run, table_area, Array, Cache, Cx, V};
use super::parse::{parse, Expr};
use super::sheet::{Formula, Sheet};
use super::value::*;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

/// A quick hash for keys made of small numbers.
#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, b: &[u8]) {
        for x in b {
            self.write_u64(*x as u64);
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64);
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}
type Map<K, T> = HashMap<K, T, BuildHasherDefault<Quick>>;

fn key(sheet: u32, r: u32, c: u32) -> u64 {
    ((sheet as u64) << 34) | ((r as u64) << 14) | c as u64
}

struct Entry {
    sheet: u32,
    at: Cell,
    formula: Arc<Formula>,
    points: Vec<u64>,
    groups: Vec<u32>,
    /// Uses a name, a table or a sheet that is not there.
    named: bool,
}
struct Group {
    sheet: u32,
    range: Range,
    users: Vec<u32>,
}
/// Wider ranges are kept in one list per sheet.
const WIDE: u32 = 64;
/// More changed formulas than this rebuild the graph, which is faster than editing it.
const REBUILD: usize = 2000;

#[derive(Default)]
pub struct Calc {
    entries: Vec<Option<Entry>>,
    free: Vec<u32>,
    at: Map<u64, u32>,
    points: Map<u64, Vec<u32>>,
    groups: Vec<Group>,
    group_ids: Map<(u32, u32, u32, u32, u32), u32>,
    /// Groups by sheet, column, size level and place, so a cell finds its ranges without reading them all.
    places: Map<(u32, u32, u32), Vec<u32>>,
    levels: Map<u64, u32>,
    wide: Map<u32, Vec<u32>>,
    volatile: BTreeSet<u32>,
    dynamic: BTreeSet<u32>,
    totals: BTreeSet<u32>,
    // Working marks, valid when they hold the current pass number.
    pass: u32,
    seen: Vec<u32>,
    live: Vec<u32>,
    degree: Vec<u32>,
}

fn level(g: &Range) -> u32 {
    (32 - (g.rows() - 1).leading_zeros()).min(20)
}
const fn entry_node(i: u32) -> u32 {
    i * 2
}
const fn group_node(i: u32) -> u32 {
    i * 2 + 1
}

/// A result ready to be written: one value or a block.
enum Out {
    One(Value),
    Many(Arc<Array>),
}
fn evaluate(book: &Book, cache: &RefCell<Cache>, sheet: usize, at: Cell, f: &Formula) -> Out {
    let Ok(e) = &f.parsed().expr else {
        return Out::One(Error::Name.into());
    };
    let filled = |v: Value| if v.is_empty() { Value::Num(0.) } else { v };
    run(book, cache, sheet, at, |cx| match cx.eval(e) {
        v @ (V::Arr(_) | V::Ref(_)) => {
            let a = match v {
                V::Ref(a) if a.range.is_cell() => {
                    return Out::One(filled(cx.cell(a.sheet, a.range.r1, a.range.c1)))
                }
                v => cx.array(&v),
            };
            if a.data.len() == 1 {
                Out::One(filled(a.data[0].clone()))
            } else if a.data.is_empty() {
                Out::One(Error::Calc.into())
            } else {
                Out::Many(a)
            }
        }
        v => Out::One(filled(cx.scalar(&v))),
    })
}
/// Evaluates a formula that is not in a cell, such as a conditional format.
pub fn once(book: &Book, cache: &RefCell<Cache>, sheet: usize, at: Cell, e: &Expr) -> Value {
    run(book, cache, sheet, at, |cx| cx.scalar(&cx.eval(e)))
}
pub fn with_cx<T>(book: &Book, sheet: usize, at: Cell, f: impl FnOnce(&Cx) -> T) -> T {
    run(book, &RefCell::default(), sheet, at, f)
}

impl Calc {
    pub fn new(book: &Book) -> Calc {
        let mut c = Calc::default();
        c.rebuild(book);
        c
    }
    fn rebuild(&mut self, book: &Book) {
        *self = Calc {
            pass: 0,
            ..Default::default()
        };
        for (i, s) in book.sheets.iter().enumerate() {
            s.each_formula(|r, c, f| self.register(book, i, cell(r, c), f.clone()));
        }
    }
    pub fn formulas(&self) -> usize {
        self.at.len()
    }

    // Registration

    fn register(&mut self, book: &Book, sheet: usize, at: Cell, formula: Arc<Formula>) {
        let id = book.sheets[sheet].id;
        let mut e = Entry {
            sheet: id,
            at,
            formula: formula.clone(),
            points: vec![],
            groups: vec![],
            named: false,
        };
        let i = self.free.pop().unwrap_or(self.entries.len() as u32);
        let p = formula.parsed();
        if let Ok(x) = &p.expr {
            self.collect(book, sheet, i, &mut e, x, 0);
        }
        for (on, set) in [
            (p.volatile, &mut self.volatile),
            (p.dynamic, &mut self.dynamic),
            (p.totals, &mut self.totals),
        ] {
            if on {
                set.insert(i);
            }
        }
        self.at.insert(key(id, at.r, at.c), i);
        if i as usize == self.entries.len() {
            self.entries.push(Some(e))
        } else {
            self.entries[i as usize] = Some(e)
        }
    }
    fn collect(&mut self, book: &Book, owner: usize, i: u32, e: &mut Entry, x: &Expr, depth: u8) {
        let mut found: Vec<(usize, Range)> = vec![];
        let mut names = vec![];
        x.walk(&mut |x| match x {
            Expr::Ref(r) => match r.sheet.as_ref().map_or(Some(owner), |n| book.find(n)) {
                Some(s) => found.push((s, r.range())),
                None => e.named = true,
            },
            Expr::Name { name, sheet } => {
                e.named = true;
                names.push((name.clone(), sheet.clone()));
            }
            Expr::Call {
                name, func: None, ..
            } => {
                e.named = true;
                names.push((name.clone(), None));
            }
            Expr::Table { table, spec } => {
                e.named = true;
                if let Some(a) = table_area(book, owner, e.at, table, spec) {
                    found.push((a.sheet, a.range));
                }
            }
            _ => {}
        });
        for (s, g) in found {
            self.depend(book.sheets[s].id, i, e, g);
        }
        if depth < 4 {
            for (n, s) in names {
                let Some(from) = s.map_or(Some(owner), |s| book.find(&s)) else {
                    continue;
                };
                let Some(d) = book.name(&n, book.sheets[from].id) else {
                    continue;
                };
                if let Ok(x) = parse(&d.text) {
                    let own = d.scope.and_then(|id| book.by_id(id)).unwrap_or(from);
                    self.collect(book, own, i, e, &x, depth + 1);
                }
            }
        }
    }
    fn depend(&mut self, sheet: u32, i: u32, e: &mut Entry, g: Range) {
        if g.is_cell() {
            let k = key(sheet, g.r1, g.c1);
            if !e.points.contains(&k) {
                e.points.push(k);
                self.points.entry(k).or_default().push(i);
            }
            return;
        }
        let id = *self
            .group_ids
            .entry((sheet, g.r1, g.c1, g.r2, g.c2))
            .or_insert_with(|| {
                let id = self.groups.len() as u32;
                self.groups.push(Group {
                    sheet,
                    range: g,
                    users: vec![],
                });
                if g.cols() > WIDE {
                    self.wide.entry(sheet).or_default().push(id);
                } else {
                    let l = level(&g);
                    for c in g.c1..=g.c2 {
                        *self.levels.entry(key(sheet, 0, c)).or_default() |= 1 << l;
                        for p in g.r1 >> l..=g.r2 >> l {
                            self.places
                                .entry((sheet, (c << 5) | l, p))
                                .or_default()
                                .push(id);
                        }
                    }
                }
                id
            });
        if !e.groups.contains(&id) {
            e.groups.push(id);
            self.groups[id as usize].users.push(i);
        }
    }
    fn unregister(&mut self, k: u64) {
        let Some(i) = self.at.remove(&k) else { return };
        let Some(e) = self.entries[i as usize].take() else {
            return;
        };
        let drop = |v: &mut Vec<u32>| {
            if let Some(p) = v.iter().position(|x| *x == i) {
                v.swap_remove(p);
            }
        };
        for p in e.points {
            if let Some(v) = self.points.get_mut(&p) {
                drop(v);
                if v.is_empty() {
                    self.points.remove(&p);
                }
            }
        }
        // Empty groups stay in place. The next rebuild drops them.
        for g in e.groups {
            drop(&mut self.groups[g as usize].users);
        }
        self.volatile.remove(&i);
        self.dynamic.remove(&i);
        self.totals.remove(&i);
        self.free.push(i);
    }

    // The graph

    /// Visits the nodes that read one cell.
    fn readers(&self, sheet: u32, r: u32, c: u32, f: &mut impl FnMut(u32)) {
        if let Some(v) = self.points.get(&key(sheet, r, c)) {
            v.iter().for_each(|i| f(entry_node(*i)));
        }
        if let Some(&mask) = self.levels.get(&key(sheet, 0, c)) {
            for l in (0..=20).filter(|l| mask & (1 << l) != 0) {
                for &g in self
                    .places
                    .get(&(sheet, (c << 5) | l, r >> l))
                    .into_iter()
                    .flatten()
                {
                    if self.groups[g as usize].range.has(r, c) {
                        f(group_node(g));
                    }
                }
            }
        }
        for &g in self.wide.get(&sheet).into_iter().flatten() {
            if self.groups[g as usize].range.has(r, c) {
                f(group_node(g));
            }
        }
    }
    /// Visits the nodes that follow a node.
    fn next(&self, book: &Book, node: u32, f: &mut impl FnMut(u32)) {
        if node & 1 == 1 {
            return self.groups[node as usize / 2]
                .users
                .iter()
                .for_each(|i| f(entry_node(*i)));
        }
        let Some(e) = &self.entries[node as usize / 2] else {
            return;
        };
        self.readers(e.sheet, e.at.r, e.at.c, f);
        let Some(s) = book.by_id(e.sheet).map(|i| &book.sheets[i]) else {
            return;
        };
        if let Some(&(rows, cols, false)) = s.spills.anchors.get(&e.at) {
            for (r, c) in range(e.at.r, e.at.c, e.at.r + rows - 1, e.at.c + cols - 1).cells() {
                if (r, c) != (e.at.r, e.at.c) {
                    self.readers(e.sheet, r, c, f);
                }
            }
        }
    }
    fn begin(&mut self) {
        let n = (self.entries.len().max(self.groups.len()) + 1) * 2;
        self.pass = self.pass.wrapping_add(1);
        if self.pass == 0 {
            self.seen.clear();
            self.live.clear();
            self.pass = 1;
        }
        self.seen.resize(n.max(self.seen.len()), 0);
        self.live.resize(n.max(self.live.len()), 0);
        self.degree.resize(n.max(self.degree.len()), 0);
    }
    /// Recalculates the formulas in `starts`, those that read `cells`, and everything after them.
    fn recalc(
        &mut self,
        book: &mut Book,
        mut starts: Vec<u32>,
        mut cells: Vec<(u32, Cell)>,
        user: &HashSet<u64>,
    ) {
        let cache = RefCell::new(Cache::default());
        for round in 0..12 {
            cache.borrow_mut().clear();
            self.begin();
            let pass = self.pass;
            let mut queue: Vec<u32> = vec![];
            for i in starts.drain(..).chain(if round == 0 {
                self.volatile.iter().copied().collect()
            } else {
                vec![]
            }) {
                let n = entry_node(i);
                self.live[n as usize] = pass;
                if self.seen[n as usize] != pass {
                    self.seen[n as usize] = pass;
                    self.degree[n as usize] = 0;
                    queue.push(n);
                }
            }
            let mut hit = vec![];
            for (s, x) in cells.drain(..) {
                self.readers(s, x.r, x.c, &mut |n| hit.push(n));
                for n in hit.drain(..) {
                    self.live[n as usize] = pass;
                    if self.seen[n as usize] != pass {
                        self.seen[n as usize] = pass;
                        self.degree[n as usize] = 0;
                        queue.push(n);
                    }
                }
            }
            if queue.is_empty() {
                break;
            }
            let mut i = 0;
            while i < queue.len() {
                self.next(book, queue[i], &mut |n| hit.push(n));
                for n in hit.drain(..) {
                    if self.seen[n as usize] != pass {
                        self.seen[n as usize] = pass;
                        self.degree[n as usize] = 0;
                        queue.push(n);
                    }
                    self.degree[n as usize] += 1;
                }
                i += 1;
            }
            let mut ready: Vec<u32> = queue
                .iter()
                .copied()
                .filter(|n| self.degree[*n as usize] == 0)
                .collect();
            let (mut done, mut spilled) = (0, vec![]);
            loop {
                while done < ready.len() {
                    let n = ready[done];
                    done += 1;
                    let mut live = self.live[n as usize] == pass;
                    // Followers are read first: a spill that grows must not count edges that were not counted before.
                    self.next(book, n, &mut |n| hit.push(n));
                    if live && n & 1 == 0 {
                        live = self.settle(book, &cache, n / 2, user, &mut spilled);
                    }
                    for n in hit.drain(..) {
                        if live {
                            self.live[n as usize] = pass;
                        }
                        let d = &mut self.degree[n as usize];
                        *d -= 1;
                        if *d == 0 {
                            ready.push(n);
                        }
                    }
                }
                if done >= queue.len() {
                    break;
                }
                self.break_cycles(book, &queue, &mut ready);
                if done == ready.len() {
                    break;
                }
            }
            // Formulas that find their cells while calculating may have read some too early.
            for &i in &self.dynamic {
                let Some(e) = &self.entries[i as usize] else {
                    continue;
                };
                let Some(s) = book.by_id(e.sheet) else {
                    continue;
                };
                cache.borrow_mut().clear();
                if write(
                    book,
                    s,
                    e.at,
                    evaluate(book, &cache, s, e.at, &e.formula),
                    user,
                    &mut spilled,
                ) {
                    spilled.push((e.sheet, e.at));
                }
            }
            if spilled.is_empty() {
                break;
            }
            cells = spilled;
        }
    }
    /// Evaluates one formula and says whether its result changed.
    fn settle(
        &self,
        book: &mut Book,
        cache: &RefCell<Cache>,
        i: u32,
        user: &HashSet<u64>,
        spilled: &mut Vec<(u32, Cell)>,
    ) -> bool {
        let Some(e) = &self.entries[i as usize] else {
            return false;
        };
        let Some(s) = book.by_id(e.sheet) else {
            return false;
        };
        let out = if e.formula.parsed().dynamic {
            evaluate(book, &RefCell::default(), s, e.at, &e.formula)
        } else {
            evaluate(book, cache, s, e.at, &e.formula)
        };
        write(book, s, e.at, out, user, spilled)
    }
    /// Marks formulas that depend on themselves, then lets their readers continue.
    fn break_cycles(&mut self, book: &mut Book, queue: &[u32], ready: &mut Vec<u32>) {
        let left: HashSet<u32> = queue
            .iter()
            .copied()
            .filter(|n| self.degree[*n as usize] > 0)
            .collect();
        let (mut back, mut out): (HashMap<u32, Vec<u32>>, HashMap<u32, u32>) = Default::default();
        for &u in &left {
            self.next(book, u, &mut |v| {
                if left.contains(&v) {
                    back.entry(v).or_default().push(u);
                    *out.entry(u).or_default() += 1;
                }
            });
        }
        // Nodes that lead nowhere are only readers of the cycle, not part of it.
        let mut core = left.clone();
        let mut ends: Vec<u32> = left
            .iter()
            .copied()
            .filter(|n| !out.contains_key(n))
            .collect();
        while let Some(n) = ends.pop() {
            core.remove(&n);
            for u in back.get(&n).into_iter().flatten() {
                if let Some(d) = out.get_mut(u) {
                    *d -= 1;
                    if *d == 0 {
                        ends.push(*u);
                    }
                }
            }
        }
        let mut hit = vec![];
        for &n in &core {
            self.next(book, n, &mut |v| hit.push(v));
            self.degree[n as usize] = 0;
            if n & 1 == 0 {
                if let Some(e) = &self.entries[n as usize / 2] {
                    if let Some(s) = book.by_id(e.sheet) {
                        write(
                            book,
                            s,
                            e.at,
                            Out::One(Error::Circ.into()),
                            &HashSet::new(),
                            &mut vec![],
                        );
                    }
                }
            }
        }
        for v in hit {
            if !core.contains(&v) {
                self.live[v as usize] = self.pass;
                let d = &mut self.degree[v as usize];
                *d -= 1;
                if *d == 0 {
                    ready.push(v);
                }
            }
        }
    }

    // Entry points

    /// Follows an edit: `before` is the workbook as it was when results were last right.
    pub fn update(&mut self, before: &Book, book: &mut Book) {
        let (mut starts, mut cells, user) = self.follow(before, book);
        self.recalc(
            book,
            std::mem::take(&mut starts),
            std::mem::take(&mut cells),
            &user,
        );
    }
    /// Follows a step to another finished state, such as undo. Results are already right there.
    pub fn sync(&mut self, before: &Book, book: &Book) {
        let mut copy = book.clone();
        self.follow(before, &mut copy);
    }
    fn follow(
        &mut self,
        before: &Book,
        book: &mut Book,
    ) -> (Vec<u32>, Vec<(u32, Cell)>, HashSet<u64>) {
        let old: HashMap<u32, &Arc<Sheet>> = before.sheets.iter().map(|s| (s.id, s)).collect();
        let mut whole = before.sheets.len() != book.sheets.len()
            || before
                .sheets
                .iter()
                .zip(&book.sheets)
                .any(|(a, b)| a.id != b.id || a.name != b.name)
            || !Arc::ptr_eq(&before.names, &book.names)
            || !Arc::ptr_eq(&before.tables, &book.tables);
        let blank = Sheet::new(0, "");
        let mut cells: Vec<(u32, Cell)> = vec![];
        let mut resized = false;
        for s in &book.sheets {
            let was = old.get(&s.id);
            if was.is_some_and(|w| Arc::ptr_eq(w, s)) {
                continue;
            }
            resized |= was.is_none_or(|w| !Arc::ptr_eq(&w.heights, &s.heights));
            s.changes(was.map_or(&blank, |w| w), |r, c| {
                cells.push((s.id, cell(r, c)))
            });
        }
        let mut user = HashSet::new();
        let mut anchors = vec![];
        for i in 0..book.sheets.len() {
            let s = &book.sheets[i];
            if s.spills.anchors.is_empty() || !old.contains_key(&s.id) {
                continue;
            }
            let id = s.id;
            for &(_, x) in cells.iter().filter(|x| x.0 == id) {
                user.insert(key(id, x.r, x.c));
            }
            let mut gone = vec![];
            for (at, &(rows, cols, blocked)) in &s.spills.anchors {
                if s.formula(at.r, at.c).is_none() {
                    gone.push((*at, rows, cols, blocked));
                } else if cells.iter().any(|(k, x)| {
                    *k == id
                        && (at.r..at.r + rows).contains(&x.r)
                        && (at.c..at.c + cols).contains(&x.c)
                }) {
                    anchors.push(key(id, at.r, at.c));
                }
            }
            for (at, rows, cols, blocked) in gone {
                let s = book.sheet_mut(i);
                if !blocked {
                    for (r, c) in range(at.r, at.c, at.r + rows - 1, at.c + cols - 1).cells() {
                        if !user.contains(&key(id, r, c)) {
                            s.set_value(r, c, Value::Empty);
                            cells.push((id, cell(r, c)));
                        }
                    }
                }
                Arc::make_mut(&mut s.spills).anchors.remove(&at);
            }
        }
        // Table columns are found by their headings.
        whole |= book.tables.iter().any(|t| {
            cells
                .iter()
                .any(|(s, x)| *s == t.sheet && x.r == t.range.r1 && t.range.has(x.r, x.c))
        });
        let index: HashMap<u32, usize> = book
            .sheets
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        let mut starts = vec![];
        let touched: Vec<(u32, Cell)> = cells
            .iter()
            .copied()
            .filter(|(s, x)| {
                self.at.contains_key(&key(*s, x.r, x.c))
                    || book.sheets[index[s]].formula(x.r, x.c).is_some()
            })
            .collect();
        if whole || touched.len() > REBUILD {
            self.rebuild(book);
        } else {
            for &(s, x) in &touched {
                self.unregister(key(s, x.r, x.c));
                if let Some(f) = book.sheets[index[&s]].formula(x.r, x.c).cloned() {
                    self.register(book, index[&s], x, f);
                }
            }
        }
        starts.extend(
            touched
                .iter()
                .filter_map(|(s, x)| self.at.get(&key(*s, x.r, x.c))),
        );
        starts.extend(anchors.iter().filter_map(|k| self.at.get(k)));
        if whole {
            starts.extend(
                self.entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.as_ref().is_some_and(|e| e.named))
                    .map(|(i, _)| i as u32),
            );
        }
        if resized {
            starts.extend(self.totals.iter());
        }
        (starts, cells, user)
    }
    /// Calculates every formula.
    pub fn all(&mut self, book: &mut Book) {
        let starts = self.at.values().copied().collect();
        self.recalc(book, starts, vec![], &HashSet::new());
    }
    /// Calculates chosen formulas and whatever follows them, as when a file leaves some results out.
    pub fn some(&mut self, book: &mut Book, list: &[(u32, Cell)]) {
        let starts = list
            .iter()
            .filter_map(|(s, x)| self.at.get(&key(*s, x.r, x.c)).copied())
            .collect();
        self.recalc(book, starts, vec![], &HashSet::new());
    }
    /// Cells that read a cell directly, and the ranges a formula reads, for tracing.
    pub fn dependents(&self, sheet: u32, at: Cell) -> Vec<(u32, Cell)> {
        let mut out = vec![];
        let mut add = |i: u32| {
            if let Some(e) = &self.entries[i as usize] {
                if !out.contains(&(e.sheet, e.at)) {
                    out.push((e.sheet, e.at));
                }
            }
        };
        self.readers(sheet, at.r, at.c, &mut |n| {
            if n & 1 == 0 {
                add(n / 2)
            } else {
                self.groups[n as usize / 2]
                    .users
                    .iter()
                    .for_each(|i| add(*i))
            }
        });
        out
    }
    pub fn precedents(&self, sheet: u32, at: Cell) -> Vec<(u32, Range)> {
        let Some(e) = self
            .at
            .get(&key(sheet, at.r, at.c))
            .and_then(|i| self.entries[*i as usize].as_ref())
        else {
            return vec![];
        };
        let points = e.points.iter().map(|k| {
            let (r, c) = ((k >> 14) as u32 & 0xF_FFFF, *k as u32 & 0x3FFF);
            ((k >> 34) as u32, range(r, c, r, c))
        });
        points
            .chain(e.groups.iter().map(|g| {
                (
                    self.groups[*g as usize].sheet,
                    self.groups[*g as usize].range,
                )
            }))
            .collect()
    }
}

/// Writes a result and its spill. Returns true when anything changed.
fn write(
    book: &mut Book,
    sheet: usize,
    at: Cell,
    out: Out,
    user: &HashSet<u64>,
    spilled: &mut Vec<(u32, Cell)>,
) -> bool {
    let s = &book.sheets[sheet];
    let id = s.id;
    let old = s.spills.anchors.get(&at).copied();
    let area =
        |(rows, cols, _): (u32, u32, bool)| range(at.r, at.c, at.r + rows - 1, at.c + cols - 1);
    let owned = old.filter(|o| !o.2).map(area);
    let (first, new, block) = match out {
        Out::One(v) => (v, None, None),
        Out::Many(a) if at.r + a.rows > MAX_ROWS || at.c + a.cols > MAX_COLS => {
            (Error::Spill.into(), None, None)
        }
        Out::Many(a) => {
            let g = area((a.rows, a.cols, false));
            let mut free = !s.merges.iter().any(|m| m.meets(&g));
            if free {
                s.each_cell(g, |r, c| {
                    if (r, c) != (at.r, at.c) && !s.is_empty_at(r, c) {
                        let mine =
                            owned.is_some_and(|o| o.has(r, c)) && !user.contains(&key(id, r, c));
                        free &= mine && s.formula(r, c).is_none();
                    }
                });
            }
            if free {
                (a.data[0].clone(), Some((a.rows, a.cols, false)), Some(a))
            } else {
                (Error::Spill.into(), Some((a.rows, a.cols, true)), None)
            }
        }
    };
    let first = if first.is_empty() {
        Value::Num(0.)
    } else {
        first
    };
    let before = s.value(at.r, at.c);
    let mut changed = before != first;
    if !changed && old.is_none() && new.is_none() {
        return false;
    }
    let s = book.sheet_mut(sheet);
    if changed {
        s.set_value(at.r, at.c, first);
    }
    if let Some(o) = owned {
        let keep = block.as_ref().map(|a| area((a.rows, a.cols, false)));
        for (r, c) in o.cells() {
            if (r, c) != (at.r, at.c)
                && !keep.is_some_and(|k| k.has(r, c))
                && !user.contains(&key(id, r, c))
                && !s.value(r, c).is_empty()
            {
                s.set_value(r, c, Value::Empty);
                spilled.push((id, cell(r, c)));
                changed = true;
            }
        }
    }
    if let Some(a) = block {
        for (k, v) in a.data.iter().enumerate().skip(1) {
            let (r, c) = (at.r + k as u32 / a.cols, at.c + k as u32 % a.cols);
            let v = if v.is_empty() {
                Value::Num(0.)
            } else {
                v.clone()
            };
            if s.value(r, c) != v {
                s.set_value(r, c, v);
                spilled.push((id, cell(r, c)));
                changed = true;
            }
        }
    }
    if new != old {
        let m = &mut Arc::make_mut(&mut s.spills).anchors;
        match new {
            Some(n) => m.insert(at, n),
            None => m.remove(&at),
        };
        changed = true;
    }
    changed
}
