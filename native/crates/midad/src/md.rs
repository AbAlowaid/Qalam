//! Markdown. Blocks that were not edited are written back byte for byte.
use crate::{build::*, model::*};
use std::{fmt::Write as _, sync::Arc};
use warraq_ui::{text::Align, theme::*};
#[derive(Clone, Default)]
struct Look {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<Arc<str>>,
}
struct Reader<'a> {
    d: Doc,
    out: Vec<Block>,
    literal: u32,
    lines: Vec<&'a str>,
}
fn keep(b: &mut Block, src: String) {
    if let Block::Para(p) = b {
        let p = Arc::make_mut(p);
        p.fmt.src = Some(Arc::new(Src {
            hash: para_hash(p),
            xml: src.into(),
        }))
    }
}
fn indent(l: &str) -> usize {
    l.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}
fn rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && ["-", "*", "_"].iter().any(|m| t.replace(m, "").is_empty())
}
/// Marker of a list item: ordered start or none, and the length up to the text.
fn item(l: &str) -> Option<(Option<u32>, usize)> {
    let t = l.trim_start();
    let pad = l.len() - t.len();
    let b = t.as_bytes();
    let after = |n: usize| {
        let rest = &t[n..];
        let sp = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        (sp > 0 || rest.is_empty()).then_some(pad + n + sp.min(4))
    };
    match b.first()? {
        b'-' | b'*' | b'+' if !rule(l) => Some((None, after(1)?)),
        b'0'..=b'9' => {
            let n = b.iter().take(9).take_while(|c| c.is_ascii_digit()).count();
            matches!(b.get(n), Some(b'.' | b')')).then_some(())?;
            Some((Some(t[..n].parse().ok()?), after(n + 1)?))
        }
        _ => None,
    }
}
fn heading(l: &str) -> Option<(u8, &str)> {
    let t = l.trim_start();
    let n = t.bytes().take_while(|b| *b == b'#').count();
    let rest = &t[n..];
    ((1..=6).contains(&n) && (rest.is_empty() || rest.starts_with([' ', '\t'])) && indent(l) < 4)
        .then(|| {
            let r = rest.trim();
            let cut = r.trim_end_matches('#');
            (
                n as u8,
                if cut.is_empty() || cut.ends_with(' ') {
                    cut.trim_end()
                } else {
                    r
                },
            )
        })
}
fn cells(l: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut esc = false;
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    for c in t.chars() {
        match c {
            '|' if !esc => v.push(String::new()),
            '|' => {
                let s = v.last_mut().unwrap();
                s.pop();
                s.push('|')
            }
            c => v.last_mut().unwrap().push(c),
        }
        esc = c == '\\' && !esc
    }
    if v.len() > 1 && v.last().is_some_and(|s| s.trim().is_empty()) {
        v.pop();
    }
    v.into_iter().map(|s| s.trim().to_owned()).collect()
}
fn delims(l: &str) -> Option<Vec<Option<Align>>> {
    if !l.contains('-') || !(l.contains('|') || l.contains(':')) {
        return None;
    }
    cells(l)
        .iter()
        .map(|c| {
            let inner = c.trim_matches(':');
            (!inner.is_empty() && inner.bytes().all(|b| b == b'-')).then(|| {
                match (c.starts_with(':'), c.ends_with(':')) {
                    (true, true) => Some(Align::Center),
                    (false, true) => Some(Align::End),
                    _ => None,
                }
            })
        })
        .collect()
}
pub fn read(text: &str, mut d: Doc) -> Doc {
    let literal = d.intern(Obj::Ext {
        rpr: String::new(),
        caps: false,
        hidden: false,
        change: None,
    });
    let mut r = Reader {
        d,
        out: vec![],
        literal,
        lines: text.split('\n').collect(),
    };
    if text.ends_with('\n') {
        r.lines.pop();
    }
    r.run();
    if r.out.is_empty() {
        r.out.push(text_para(&r.d, PFmt::default(), ""))
    }
    r.d.body = Arc::new(r.out);
    r.d
}
impl Reader<'_> {
    fn run(&mut self) {
        let n = self.lines.len();
        let mut i = 0;
        // Open list levels: indent of the marker and of the text, definition.
        let mut lists: Vec<(usize, usize, u32)> = vec![];
        while i < n && self.lines[i].trim().is_empty() {
            i += 1
        }
        let mut from = 0;
        while i < n {
            let l = self.lines[i];
            let mut j = i + 1;
            let ind = indent(l);
            let li = item(l);
            if li.is_none() && ind == 0 {
                lists.clear()
            }
            let first = self.out.len();
            let fence = ["```", "~~~"]
                .into_iter()
                .find(|f| l.trim_start().starts_with(f));
            if i == 0 && l == "---" && self.lines[1..].contains(&"---") {
                while self.lines[j] != "---" {
                    j += 1
                }
                j += 1;
                self.code(&self.lines[1..j - 1].join("\u{2028}"))
            } else if let Some(f) = fence {
                while j < n && !self.lines[j].trim_start().starts_with(f) {
                    j += 1
                }
                let text = self.lines[i + 1..j].join("\u{2028}");
                j = (j + 1).min(n);
                self.code(&text)
            } else if let Some((k, t)) = heading(l) {
                let id = format!("Heading{}", k.min(3));
                let mut f = styled(&id);
                if k > 3 {
                    f.outline = Some(k - 1)
                }
                self.para(f, t)
            } else if rule(l) && ind < 4 {
                let mut b = [NO_EDGE; 4];
                b[2] = edge(0.75, rgb(0x999999));
                self.para(
                    PFmt {
                        borders: Some(Arc::new(b)),
                        ..Default::default()
                    },
                    "",
                )
            } else if let (Some(a), true) =
                (self.lines.get(j).and_then(|l| delims(l)), l.contains('|'))
            {
                j += 1;
                while j < n && !self.lines[j].trim().is_empty() && self.lines[j].contains('|') {
                    j += 1
                }
                self.table(i, j, &a)
            } else if let Some((start, text_at)) = li.filter(|_| ind < 4 || !lists.is_empty()) {
                while lists
                    .last()
                    .is_some_and(|x| ind < x.1.min(x.0 + 4) && x.0 != ind)
                    && lists.len() > 1
                {
                    lists.pop();
                }
                let ordered = start.is_some();
                let same = lists.last().is_some_and(|x| ind < x.1 || x.0 == ind);
                if !same {
                    let id = add_list(&mut self.d, if ordered { "number" } else { "bullet" });
                    lists.push((ind, text_at, id))
                }
                let lvl = (lists.len() - 1).min(8) as u8;
                let id = lists.last().map_or(0, |x| x.2);
                let fits = self
                    .d
                    .num(id)
                    .and_then(|n| n.levels.get(lvl as usize))
                    .is_some_and(|l| (&*l.fmt != "bullet") == ordered);
                let id = if fits {
                    id
                } else {
                    let id = add_list(&mut self.d, if ordered { "number" } else { "bullet" });
                    lists.last_mut().unwrap().2 = id;
                    id
                };
                if let (false, Some(s)) = (same && fits, start) {
                    let nums = Arc::make_mut(&mut self.d.nums);
                    if let Some(l) = nums
                        .iter_mut()
                        .find(|n| n.id == id)
                        .and_then(|n| n.levels.get_mut(lvl as usize))
                    {
                        l.start = s;
                        if &*l.fmt != "bullet" {
                            l.fmt = "decimal".into()
                        }
                    }
                }
                j = self.wrap(j);
                let mut t = l.get(text_at..).unwrap_or("").to_owned();
                for (a, b) in [("[ ] ", "☐ "), ("[x] ", "☑ "), ("[X] ", "☑ ")] {
                    if let Some(r) = t.strip_prefix(a) {
                        t = format!("{b}{r}");
                        break;
                    }
                }
                for l in &self.lines[i + 1..j] {
                    t.push('\n');
                    t.push_str(l.trim_start())
                }
                self.para(
                    PFmt {
                        list: Some(ListRef { num: id, lvl }),
                        after: Some(3. * PT),
                        ..Default::default()
                    },
                    &t,
                )
            } else if l.trim_start().starts_with('>') {
                let inner = |l: &str| {
                    let t = l.trim_start().trim_start_matches(['>', ' ']);
                    t.to_owned()
                };
                let mut t = inner(l);
                while j < n
                    && self.lines[j].trim_start().starts_with('>')
                    && !inner(self.lines[j]).is_empty()
                {
                    t.push('\n');
                    t.push_str(&inner(self.lines[j]));
                    j += 1
                }
                while j < n
                    && self.lines[j].trim_start().starts_with('>')
                    && inner(self.lines[j]).is_empty()
                {
                    j += 1
                }
                self.para(styled("Quote"), &t)
            } else if ind >= 4 && lists.is_empty() {
                while j < n && (indent(self.lines[j]) >= 4) {
                    j += 1
                }
                let t: Vec<String> = self.lines[i..j]
                    .iter()
                    .map(|l| l.replacen('\t', "    ", 1).chars().skip(4).collect())
                    .collect();
                self.code(&t.join("\u{2028}"))
            } else {
                // Continuations of a list item keep its indent.
                let mut f = PFmt::default();
                if !lists.is_empty() && ind > 0 {
                    f.start = Some(lists.len().min(9) as f32 * 48.)
                }
                j = self.wrap(j);
                let mut t: Vec<&str> = self.lines[i..j].iter().map(|l| l.trim_start()).collect();
                let under = |l: &str| {
                    let l = l.trim_end();
                    (!l.is_empty()).then_some(())?;
                    if l.bytes().all(|b| b == b'=') {
                        Some("Heading1")
                    } else if l.bytes().all(|b| b == b'-') {
                        Some("Heading2")
                    } else {
                        None
                    }
                };
                match t.last().and_then(|l| under(l)).filter(|_| t.len() > 1) {
                    Some(id) => {
                        t.pop();
                        self.para(styled(id), &t.join("\n"))
                    }
                    None => match self.lines.get(j).and_then(|l| under(l)) {
                        Some(id) if f.start.is_none() => {
                            j += 1;
                            self.para(styled(id), &t.join("\n"))
                        }
                        _ => self.para(f, &t.join("\n")),
                    },
                }
            }
            while j < n && self.lines[j].trim().is_empty() {
                j += 1
            }
            // The position tells later whether two kept blocks were neighbours.
            let mut src = format!("{from}\0{j}\0{}", self.lines[from..j].join("\n"));
            src.push('\n');
            if self.out.len() == first + 1 {
                keep(&mut self.out[first], src)
            }
            i = j;
            from = j
        }
    }
    /// End of a paragraph that starts on the line before `j`.
    fn wrap(&self, mut j: usize) -> usize {
        while j < self.lines.len() {
            let l = self.lines[j];
            let t = l.trim_start();
            if t.is_empty()
                || heading(l).is_some()
                || rule(l)
                || item(l).is_some()
                || t.starts_with(['>'])
                || t.starts_with("```")
                || t.starts_with("~~~")
            {
                break;
            }
            j += 1
        }
        j
    }
    fn code(&mut self, t: &str) {
        let mut p = empty(
            &self.d,
            PFmt {
                shade: Some(Some(rgb(CODE_SHADE))),
                rtl: Some(false),
                line: Some(Spacing::Times(1.15)),
                ..Default::default()
            },
        );
        let size = self.d.styles.fallback.latin.size * 0.9;
        put(&self.d, &mut p, t, |s| {
            s.family = MONO.into();
            s.size = size
        });
        self.out.push(Block::Para(Arc::new(p)))
    }
    fn para(&mut self, f: PFmt, t: &str) {
        let p = self.rich(f, t);
        self.out.push(Block::Para(Arc::new(p)))
    }
    fn rich(&mut self, f: PFmt, t: &str) -> Para {
        let mut p = empty(&self.d, f);
        if t.len() > 100_000 {
            put(&self.d, &mut p, &t.replace('\n', " "), |_| {})
        } else {
            self.inline(t, &Look::default(), &mut p, 0)
        }
        p
    }
    fn say(&self, p: &mut Para, t: &str, l: &Look, literal: bool) {
        let o = if literal { self.literal } else { 0 };
        put(&self.d, p, t, |s| {
            if l.bold {
                s.weight = 700
            }
            s.italic |= l.italic;
            s.strike |= l.strike;
            if l.code {
                s.family = MONO.into()
            }
            if l.link.is_some() {
                s.link = l.link.clone();
                s.color = Some(rgb(LINK));
                s.underline = true
            }
            s.object = o
        })
    }
    fn inline(&mut self, t: &str, l: &Look, p: &mut Para, depth: u8) {
        let mut buf = String::new();
        let mut i = 0;
        let b = t.as_bytes();
        macro_rules! flush {
            () => {
                if !buf.is_empty() {
                    self.say(p, &std::mem::take(&mut buf), l, false)
                }
            };
        }
        while i < t.len() {
            let r = &t[i..];
            let c = r.chars().next().unwrap_or(' ');
            match c {
                '\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                    buf.push(b[i + 1] as char);
                    i += 2;
                    continue;
                }
                '\\' if b.get(i + 1) == Some(&b'\n') => {
                    buf.push(LINE_BREAK);
                    i += 2;
                    continue;
                }
                '\n' => {
                    if buf.ends_with("  ") {
                        buf.truncate(buf.trim_end_matches(' ').len());
                        buf.push(LINE_BREAK)
                    } else {
                        buf.push(' ')
                    }
                    i += 1;
                    continue;
                }
                '`' => {
                    let n = r.bytes().take_while(|b| *b == b'`').count();
                    let q = &r[..n];
                    if let Some(e) = r[n..].find(q) {
                        flush!();
                        let mut k = l.clone();
                        k.code = true;
                        let inner = r[n..n + e].replace('\n', " ");
                        let inner = match inner.strip_prefix(' ').and_then(|s| s.strip_suffix(' '))
                        {
                            Some(s) if !s.trim().is_empty() => s,
                            _ => &inner,
                        };
                        self.say(p, inner, &k, false);
                        i += 2 * n + e;
                        continue;
                    }
                    buf.push_str(q);
                    i += n;
                    continue;
                }
                '*' | '_' | '~' if depth < 12 => {
                    let n = r.chars().take_while(|x| *x == c).count();
                    let k = if c == '~' { 2 } else { n.min(3) };
                    let q = &r[..k.min(n)];
                    let before = t[..i].chars().next_back();
                    let opens = n >= k
                        && r[k..].starts_with(|c: char| !c.is_whitespace())
                        && (c != '_' || !before.is_some_and(char::is_alphanumeric));
                    if let Some(e) = opens.then(|| close(&r[k..], q)).flatten() {
                        flush!();
                        let mut look = l.clone();
                        match (c, k) {
                            ('~', _) => look.strike = true,
                            (_, 1) => look.italic = true,
                            (_, 2) => look.bold = true,
                            _ => {
                                look.bold = true;
                                look.italic = true
                            }
                        }
                        self.inline(&r[k..k + e], &look, p, depth + 1);
                        i += 2 * k + e;
                        continue;
                    }
                    buf.push_str(&r[..n]);
                    i += n;
                    continue;
                }
                '[' | '!' => {
                    let img = c == '!';
                    let at = img as usize;
                    if b.get(i + at) == Some(&b'[') {
                        if let Some((text, url, len)) = link(&r[at..]) {
                            let len = len + at;
                            if img {
                                flush!();
                                self.image(text, url, &r[..len], l, p);
                                i += len;
                                continue;
                            }
                            if let Some(u) = safe_href(url) {
                                flush!();
                                let look = Look {
                                    link: Some(u.into()),
                                    ..l.clone()
                                };
                                self.inline(text, &look, p, depth + 1);
                                i += len;
                                continue;
                            }
                            flush!();
                            self.say(p, &r[..len], l, true);
                            i += len;
                            continue;
                        }
                    }
                }
                '<' => {
                    if let Some(e) = r.find('>').filter(|e| *e < 400) {
                        let inner = &r[1..e];
                        flush!();
                        match safe_href(inner) {
                            Some(u) if !inner.contains(' ') => {
                                let look = Look {
                                    link: Some(u.into()),
                                    ..l.clone()
                                };
                                self.say(p, inner, &look, false)
                            }
                            _ if inner.starts_with(|c: char| {
                                c.is_ascii_alphabetic() || c == '/' || c == '!'
                            }) =>
                            {
                                if inner
                                    .trim_end_matches(['/', ' '])
                                    .eq_ignore_ascii_case("br")
                                {
                                    self.say(p, "\u{2028}", l, false)
                                } else {
                                    self.say(p, &r[..=e], l, true)
                                }
                            }
                            _ => {
                                buf.push('<');
                                i += 1;
                                continue;
                            }
                        }
                        i += e + 1;
                        continue;
                    }
                }
                '&' => {
                    if let Some(e) = r.find(';').filter(|e| *e < 12) {
                        let u = crate::html::unescape(&r[..=e]);
                        if u.chars().count() == 1 {
                            buf.push_str(&u);
                            i += e + 1;
                            continue;
                        }
                    }
                }
                OBJ => {
                    i += 3;
                    continue;
                }
                _ => {}
            }
            buf.push(c);
            i += c.len_utf8()
        }
        flush!()
    }
    fn image(&mut self, alt: &str, url: &str, src: &str, l: &Look, p: &mut Para) {
        let pic = url
            .strip_prefix("data:image/")
            .and_then(|s| s.split_once(";base64,"))
            .and_then(|(_, d)| picture(unbase64(d), self.d.section.text_width(), None, alt));
        match pic {
            Some(x) => put_picture(&mut self.d, p, x),
            // Files beside the document are not read; the reference stays as text.
            None => self.say(p, src, l, true),
        }
    }
    fn table(&mut self, i: usize, j: usize, a: &[Option<Align>]) {
        let mut rows = vec![];
        for (k, l) in self.lines[i..j].to_vec().iter().copied().enumerate() {
            if k == 1 {
                continue;
            }
            let mut row = vec![];
            for (c, t) in cells(l).into_iter().enumerate().take(a.len().max(1)) {
                let f = PFmt {
                    after: Some(0.),
                    align: a.get(c).copied().flatten(),
                    ..Default::default()
                };
                let mut p = self.rich(f, &t);
                if k == 0 {
                    let n = p.len();
                    p.apply(0..n, |s| s.weight = 700)
                }
                row.push(RawCell {
                    cols: 1,
                    rows: 1,
                    blocks: vec![Block::Para(Arc::new(p))],
                    shade: None,
                })
            }
            rows.push(row)
        }
        let w = self.d.section.text_width();
        if let Some(mut t) = table_from(&self.d, rows, &[], w) {
            t.rows[0].header = true;
            self.out.push(Block::Table(Arc::new(t)))
        }
    }
}
fn close(s: &str, q: &str) -> Option<usize> {
    let c = q.chars().next()?;
    let b = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == b'`' {
            let n = s[i..].bytes().take_while(|b| *b == b'`').count();
            i += n + s[i + n..].find(&s[i..i + n]).map_or(0, |e| e + n);
            continue;
        }
        if b[i] == c as u8 {
            let n = s[i..].bytes().take_while(|b| *b == c as u8).count();
            let spaced = i == 0 || b[i - 1].is_ascii_whitespace();
            let inside = c == '_' && s[i + n..].starts_with(char::is_alphanumeric);
            if n >= q.len() && !spaced && !inside && (n == q.len() || n == 3 || q.len() == 3) {
                return Some(i + n - q.len());
            }
            i += n;
            continue;
        }
        i += 1
    }
    None
}
/// `[text](url "title")` at the start of `s`: text, target and total length.
fn link(s: &str) -> Option<(&str, &str, usize)> {
    let mut deep = 0;
    let mut end = None;
    let mut esc = false;
    for (i, c) in s.char_indices().take(4000) {
        if esc {
            esc = false;
            continue;
        }
        match c {
            '\\' => esc = true,
            '[' => deep += 1,
            ']' => {
                deep -= 1;
                if deep == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let e = end?;
    let r = s[e + 1..].strip_prefix('(')?;
    let mut deep = 1;
    let z = r.char_indices().find_map(|(i, c)| {
        match c {
            '(' => deep += 1,
            ')' => deep -= 1,
            _ => {}
        }
        (deep == 0).then_some(i)
    })?;
    let url = r[..z].trim();
    let url = url.split([' ', '\n']).next().unwrap_or("");
    Some((
        &s[1..e],
        url.trim_start_matches('<').trim_end_matches('>'),
        e + 2 + z + 1,
    ))
}
// ---- writing ----
pub fn is_code(p: &Para) -> bool {
    p.fmt.shade.flatten().is_some()
        && !p.is_empty()
        && p.runs_in(0..p.len()).all(|r| &*r.1.family == MONO)
}
pub fn write(d: &Doc) -> String {
    let mut out = String::new();
    let mut count = Counter::default();
    let mut tight = false;
    let mut last = "";
    for b in d.body.iter() {
        let list = match b {
            Block::Para(p) => d.resolve(p).list,
            _ => None,
        };
        let label = list.map(|l| (count.next(d, l), l));
        if let Block::Para(p) = b {
            if let Some(s) = p.fmt.src.as_ref().filter(|s| s.hash == para_hash(p)) {
                let mut it = s.xml.splitn(3, '\0');
                let (from, to) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                if from != last {
                    gap(&mut out, tight && list.is_some())
                }
                out.push_str(it.next().unwrap_or(""));
                last = to;
                tight = list.is_some();
                continue;
            }
        }
        last = "";
        gap(&mut out, tight && list.is_some());
        tight = list.is_some();
        match b {
            Block::Para(p) => {
                if is_code(p) {
                    let _ = writeln!(out, "```\n{}\n```", p.text.replace(LINE_BREAK, "\n"));
                    continue;
                }
                let r = d.resolve(p);
                let mut t = inline(d, p, false);
                if let Some((n, l)) = label {
                    let mark = if n.chars().any(char::is_numeric) || n.ends_with('.') {
                        let v: String = n
                            .chars()
                            .filter_map(|c| c.to_digit(10))
                            .filter_map(|v| char::from_digit(v, 10))
                            .collect();
                        format!("{}.", if v.is_empty() { "1".into() } else { v })
                    } else {
                        "-".into()
                    };
                    for (a, b) in [("☐ ", "[ ] "), ("☑ ", "[x] ")] {
                        if let Some(r) = t.strip_prefix(a) {
                            t = format!("{b}{r}");
                            break;
                        }
                    }
                    let _ = writeln!(out, "{}{mark} {t}", "    ".repeat(l.lvl as usize));
                } else if p.is_empty()
                    && r.borders
                        .as_ref()
                        .is_some_and(|b| b[2].kind != LineKind::None)
                {
                    out.push_str("---\n")
                } else if p.fmt.style_id() == "Quote" {
                    let _ = writeln!(out, "> {}", t.replace('\n', "\n> "));
                } else if p.fmt.style_id() == "Title" {
                    let _ = writeln!(out, "# {}", t.replace('\n', " "));
                } else if let Some(o) = r.outline {
                    let _ = writeln!(
                        out,
                        "{} {}",
                        "#".repeat(o as usize % 6 + 1),
                        t.replace("\\\n", " ")
                    );
                } else {
                    if t.starts_with(['#', '>', '+', '-', '='])
                        || item(&t).is_some()
                        || t.starts_with("~~~")
                    {
                        let n = t.bytes().take_while(u8::is_ascii_digit).count();
                        t.insert(n, '\\')
                    }
                    let _ = writeln!(out, "{t}");
                }
            }
            Block::Table(t) => {
                for (i, row) in t.rows.iter().enumerate() {
                    out.push('|');
                    for c in &row.cells {
                        let mut s = String::new();
                        each_para(&c.blocks, &mut vec![], &mut |_, p| {
                            if !s.is_empty() {
                                s.push_str("<br>")
                            }
                            s.push_str(&inline(d, p, i == 0).replace("\\\n", "<br>"))
                        });
                        let _ = write!(out, " {} |", s.replace('|', "\\|"));
                        for _ in 1..c.span {
                            out.push_str("  |")
                        }
                    }
                    out.push('\n');
                    if i == 0 {
                        out.push('|');
                        for c in 0..t.cols.len() {
                            let al = row.cells.get(c).and_then(|c| match c.blocks.first() {
                                Some(Block::Para(p)) => p.fmt.align,
                                _ => None,
                            });
                            out.push_str(match al {
                                Some(Align::Center) => " :-: |",
                                Some(Align::End | Align::Right) => " --: |",
                                _ => " --- |",
                            })
                        }
                        out.push('\n')
                    }
                }
            }
            Block::Raw(r) => {
                let _ = writeln!(out, "{}", r.text);
            }
        }
    }
    while out.ends_with('\n') && !d.text_file.last_newline {
        out.pop();
    }
    out
}
/// Separates a block from what is written already.
fn gap(out: &mut String, tight: bool) {
    if out.is_empty() {
        return;
    }
    if !out.ends_with('\n') {
        out.push('\n')
    }
    if !tight && !out.ends_with("\n\n") {
        out.push('\n')
    }
}
fn inline(d: &Doc, p: &Para, plain_bold: bool) -> String {
    let mut out = String::new();
    let base = d.styles.get(p.fmt.style_id()).latin.clone();
    let mut link: Option<Arc<str>> = None;
    let end = |out: &mut String, l: &Option<Arc<str>>| {
        if let Some(l) = l {
            let _ = write!(out, "]({l})");
        }
    };
    for (r, s) in p.runs_in(0..p.len()) {
        let t = &p.text[r];
        if s.link != link {
            end(&mut out, &link);
            if s.link.is_some() {
                out.push('[')
            }
            link = s.link.clone()
        }
        if t.starts_with(OBJ) {
            if let Some(Obj::Picture(x)) = d.obj(s.object).map(|o| &**o) {
                let _ = write!(
                    out,
                    "![{}](data:image/{};base64,{})",
                    x.alt.replace(['[', ']', '\n'], " "),
                    x.ext,
                    base64(&x.data)
                );
            }
            continue;
        }
        if s.object != 0 {
            out.push_str(t);
            continue;
        }
        let code = &*s.family == MONO && s.family != base.family;
        let core = t.trim_matches([' ', LINE_BREAK]);
        if core.is_empty() {
            out.push_str(&t.replace(LINE_BREAK, "\\\n"));
            continue;
        }
        let a = t.find(core).unwrap_or(0);
        out.push_str(&t[..a].replace(LINE_BREAK, "\\\n"));
        let mut q = String::new();
        if s.strike {
            q.push_str("~~")
        }
        if s.weight >= 600 && base.weight < 600 && !plain_bold {
            q.push_str("**")
        }
        if s.italic && !base.italic {
            q.push('*')
        }
        out.push_str(&q);
        if code {
            let f = if core.contains('`') { "``" } else { "`" };
            let _ = write!(out, "{f}{core}{f}");
        } else {
            let mut last = ' ';
            let mut it = core.chars().peekable();
            while let Some(c) = it.next() {
                match c {
                    LINE_BREAK => out.push_str("\\\n"),
                    '\\' | '*' | '`' | '[' | ']' => {
                        out.push('\\');
                        out.push(c)
                    }
                    '<' if it
                        .peek()
                        .is_some_and(|c| c.is_ascii_alphabetic() || "/!".contains(*c)) =>
                    {
                        out.push_str("\\<")
                    }
                    '_' if !(last.is_alphanumeric()
                        && it.peek().is_some_and(|c| c.is_alphanumeric())) =>
                    {
                        out.push_str("\\_")
                    }
                    PAGE_BREAK => {}
                    c => out.push(c),
                }
                last = c
            }
        }
        out.extend(q.chars().rev());
        out.push_str(&t[a + core.len()..].replace(LINE_BREAK, "\\\n"))
    }
    end(&mut out, &link);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops;
    const S: &str = "\n---\ntitle: x\n---\n\n# Title #\n\nSome *it* and **bold _both_** with `code` and\na [link](https://a.b/c_d \"t\") snake_case.  \nNext\n\nSetext\n------\n\n- one\n- two\n  - deep\n  wrapped\n\n3. three\n4) four\n\n> quote\n> more\n\n```rust\nfn x() {}\n\nlet a;\n```\n\n| A | B |\n|---|:-:|\n| 1 | x\\|y |\n\n![pic](a.png) <sub>x</sub>\n***\nEnd &amp; نص **عريض**";
    #[test]
    fn markdown_round_trip() {
        for s in [
            S.to_owned(),
            format!("{}\n", &S[1..]),
            String::new(),
            "a".into(),
        ] {
            let (t, f) = decode(s.as_bytes());
            let mut d = Doc::blank(false);
            d.text_file = f;
            let mut d = read(&t, d);
            // Only the table is normalized.
            let table = "|---|:-:|";
            assert_eq!(write(&d), s.replace(table, "| --- | :-: |"), "{s}");
            if s.len() < 50 {
                continue;
            }
            let p = d.plain();
            assert!(
                p.contains("Some it and bold both with code and a link snake_case.\nNext"),
                "{p}"
            );
            assert!(p.contains("End & نص عريض"));
            // Editing one block leaves the others alone.
            let i = d
                .body
                .iter()
                .position(|b| matches!(b, Block::Para(p) if p.text.starts_with("Some")))
                .unwrap();
            let st = d.styles.fallback.latin.clone();
            ops::insert_text(d.story_mut(Story::Body), &at(i, 0), "1. *New* ", &st);
            let w = write(&d);
            assert!(
                w.contains(r"1\. \*New\* Some *it* and **bold** ***both***"),
                "{w}"
            );
            assert!(w.contains("```rust\nfn x() {}"), "{w}");
            let again = read(&w, Doc::blank(false));
            assert_eq!(again.plain(), d.plain());
        }
    }
}
