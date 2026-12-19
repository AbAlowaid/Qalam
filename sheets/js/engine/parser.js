// Formula tokenizer + parser. Produces an AST in which every reference keeps its source position,
// so formulas can be rewritten in place (copy, fill, insert/delete rows and columns, sheet rename).

import { MAXR, MAXC, colIndex, colName, quoteSheet, errFromCode } from './values.js';

export class ParseError extends Error { constructor(msg, pos) { super(msg); this.pos = pos; } }

const ERR_RE = /^#(?:N\/A|REF!|VALUE!|DIV\/0!|NAME\?|NUM!|NULL!|SPILL!|CALC!|CIRC!)/i;
const SHEET = "(?:'(?:[^']|'')+'|[A-Za-z_\\u0600-\\u06FF\\u00C0-\\u024F][\\w.\\u0600-\\u06FF\\u00C0-\\u024F]*)!";
const REF_SRC = `(${SHEET})?(\\$?[A-Za-z]{1,3}\\$?\\d+(?::\\$?[A-Za-z]{1,3}\\$?\\d+)?|\\$?[A-Za-z]{1,3}:\\$?[A-Za-z]{1,3}|\\$?\\d+:\\$?\\d+)(?![\\w.\\u0600-\\u06FF(!])`;
const REF_RE = new RegExp(REF_SRC, 'y');
const IDENT_RE = /[A-Za-z_\\؀-ۿÀ-ɏ][\w.؀-ۿÀ-ɏ]*/y;
const NUM_RE = /(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?/y;

function unquoteSheet(s) { return s[0] === "'" ? s.slice(1, -1).replace(/''/g, "'") : s; }

// Parse the text of one reference ("$A$1:B7", "A:C", "3:5") into numbers and absolute flags.
function parseRefBody(body) {
  let m = /^(\$?)([A-Za-z]{1,3})(\$?)(\d+)(?::(\$?)([A-Za-z]{1,3})(\$?)(\d+))?$/.exec(body);
  if (m) {
    const c1 = colIndex(m[2].toUpperCase()), r1 = +m[4] - 1;
    if (c1 >= MAXC || r1 >= MAXR || r1 < 0) return null;
    const o = { kind: m[6] ? 'range' : 'cell', r1, c1, r2: r1, c2: c1, ac1: !!m[1], ar1: !!m[3], ac2: !!m[1], ar2: !!m[3] };
    if (m[6]) {
      const c2 = colIndex(m[6].toUpperCase()), r2 = +m[8] - 1;
      if (c2 >= MAXC || r2 >= MAXR || r2 < 0) return null;
      o.r2 = r2; o.c2 = c2; o.ac2 = !!m[5]; o.ar2 = !!m[7];
    }
    return o;
  }
  m = /^(\$?)([A-Za-z]{1,3}):(\$?)([A-Za-z]{1,3})$/.exec(body);
  if (m) { const a = colIndex(m[2].toUpperCase()), b = colIndex(m[4].toUpperCase()); if (a >= MAXC || b >= MAXC) return null; return { kind: 'col', r1: 0, r2: MAXR - 1, c1: a, c2: b, ac1: !!m[1], ac2: !!m[3], ar1: true, ar2: true }; }
  m = /^(\$?)(\d+):(\$?)(\d+)$/.exec(body);
  if (m) { const a = +m[2] - 1, b = +m[4] - 1; if (a < 0 || b < 0 || a >= MAXR || b >= MAXR) return null; return { kind: 'row', r1: a, r2: b, c1: 0, c2: MAXC - 1, ar1: !!m[1], ar2: !!m[3], ac1: true, ac2: true }; }
  return null;
}

export function tokenize(src) {
  const out = []; let i = 0; const n = src.length;
  while (i < n) {
    const ch = src[i];
    if (ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r' || ch === ' ') { i++; continue; }
    const start = i;
    if (ch === '"') {
      let s = ''; i++;
      for (;;) {
        if (i >= n) throw new ParseError('Unterminated text', start);
        if (src[i] === '"') { if (src[i + 1] === '"') { s += '"'; i += 2; continue; } i++; break; }
        s += src[i++];
      }
      out.push({ t: 'str', v: s, start, end: i }); continue;
    }
    if (ch === '#') {
      const m = ERR_RE.exec(src.slice(i, i + 9));
      if (m) { out.push({ t: 'err', v: m[0].toUpperCase(), start, end: i + m[0].length }); i += m[0].length; continue; }
      out.push({ t: 'op', v: '#', start, end: ++i }); continue;
    }
    if (/\d/.test(ch) || (ch === '.' && /\d/.test(src[i + 1] || ''))) {
      REF_RE.lastIndex = i; const rm = /\d/.test(ch) ? REF_RE.exec(src) : null;
      if (rm && !rm[1] && /^\$?\d+:\$?\d+$/.test(rm[2])) { const body = parseRefBody(rm[2]); if (body) { out.push({ t: 'ref', sheet: null, ...body, start, end: i + rm[0].length }); i += rm[0].length; continue; } }
      NUM_RE.lastIndex = i; const m = NUM_RE.exec(src);
      out.push({ t: 'num', v: parseFloat(m[0]), start, end: i + m[0].length }); i += m[0].length; continue;
    }
    if (ch === "'" || ch === '$' || /[A-Za-z_؀-ۿÀ-ɏ]/.test(ch)) {
      REF_RE.lastIndex = i; const rm = REF_RE.exec(src);
      if (rm) {
        const body = parseRefBody(rm[2]);
        if (body) { out.push({ t: 'ref', sheet: rm[1] ? unquoteSheet(rm[1].slice(0, -1)) : null, ...body, start, end: i + rm[0].length }); i += rm[0].length; continue; }
      }
      if (ch === "'") {
        // 'Sheet'!Name or invalid
        const m = /'(?:[^']|'')+'!/y; m.lastIndex = i; const sm = m.exec(src);
        if (sm) { // sheet-scoped name: treat as #REF
          IDENT_RE.lastIndex = i + sm[0].length; const im = IDENT_RE.exec(src);
          if (im) { out.push({ t: 'name', v: im[0], sheet: unquoteSheet(sm[0].slice(0, -1)), start, end: i + sm[0].length + im[0].length }); i += sm[0].length + im[0].length; continue; }
        }
        throw new ParseError('Bad sheet name', i);
      }
      IDENT_RE.lastIndex = i; const im = IDENT_RE.exec(src);
      if (!im) throw new ParseError('Unexpected character ' + ch, i);
      let word = im[0]; i += word.length;
      word = word.replace(/^(?:_xlfn\.)?(?:_xlws\.)?/i, '');
      if (src[i] === '(') { out.push({ t: 'func', v: word.toUpperCase(), start, end: i }); continue; }
      if (src[i] === '[') { // structured reference: Table1[Column]
        let depth = 0, j = i; for (; j < n; j++) { if (src[j] === '[') depth++; else if (src[j] === ']') { depth--; if (depth === 0) { j++; break; } } }
        out.push({ t: 'sref', table: word, spec: src.slice(i, j), start, end: j }); i = j; continue;
      }
      const up = word.toUpperCase();
      if (up === 'TRUE' || up === 'FALSE') { out.push({ t: 'bool', v: up === 'TRUE', start, end: i }); continue; }
      out.push({ t: 'name', v: word, start, end: i }); continue;
    }
    if (ch === '[' ) { // [@Col] or [#This Row] without a table name
      let depth = 0, j = i; for (; j < n; j++) { if (src[j] === '[') depth++; else if (src[j] === ']') { depth--; if (depth === 0) { j++; break; } } }
      out.push({ t: 'sref', table: '', spec: src.slice(i, j), start, end: j }); i = j; continue;
    }
    const two = src.slice(i, i + 2);
    if (two === '<=' || two === '>=' || two === '<>') { out.push({ t: 'op', v: two, start, end: i + 2 }); i += 2; continue; }
    if ('+-*/^&=<>%:,;(){}@'.includes(ch)) { out.push({ t: 'op', v: ch, start, end: i + 1 }); i++; continue; }
    throw new ParseError('Unexpected character ' + ch, i);
  }
  return out;
}

const BIN = { '=': [10, 11], '<>': [10, 11], '<': [10, 11], '>': [10, 11], '<=': [10, 11], '>=': [10, 11], '&': [20, 21], '+': [30, 31], '-': [30, 31], '*': [40, 41], '/': [40, 41], '^': [50, 51] };

export function parse(src) {
  const toks = tokenize(src);
  let p = 0;
  const peek = () => toks[p];
  const isOp = (t, v) => t && t.t === 'op' && t.v === v;
  function expect(v) { const t = toks[p]; if (!isOp(t, v)) throw new ParseError(`Expected "${v}"`, t ? t.start : src.length); p++; }

  function primary() {
    const t = toks[p++];
    if (!t) throw new ParseError('Unexpected end of formula', src.length);
    switch (t.t) {
      case 'num': return { t: 'num', v: t.v };
      case 'str': return { t: 'str', v: t.v };
      case 'bool': return { t: 'bool', v: t.v };
      case 'err': return { t: 'err', v: t.v };
      case 'ref': {
        const node = { t: 'ref', sheet: t.sheet, kind: t.kind, r1: t.r1, c1: t.c1, r2: t.r2, c2: t.c2, ar1: t.ar1, ac1: t.ac1, ar2: t.ar2, ac2: t.ac2, start: t.start, end: t.end };
        if (isOp(peek(), '#')) { p++; return { t: 'spill', e: node, end: toks[p - 1].end }; }
        return node;
      }
      case 'name': return { t: 'name', v: t.v, sheet: t.sheet || null, start: t.start, end: t.end };
      case 'sref': return { t: 'sref', table: t.table, spec: t.spec, start: t.start, end: t.end };
      case 'func': {
        expect('(');
        const args = [];
        if (isOp(peek(), ')')) { p++; return { t: 'call', name: t.v, args, start: t.start }; }
        for (;;) {
          const nx = peek();
          if (isOp(nx, ',') || isOp(nx, ')')) args.push({ t: 'empty' }); else args.push(expr(0));
          if (isOp(peek(), ',')) { p++; continue; }
          expect(')'); break;
        }
        let call = { t: 'call', name: t.v, args, start: t.start };
        while (isOp(peek(), '(')) { p++; const a2 = []; if (isOp(peek(), ')')) p++; else for (;;) { a2.push(expr(0)); if (isOp(peek(), ',')) { p++; continue; } expect(')'); break; } call = { t: 'invoke', fn: call, args: a2 }; }
        return call;
      }
      case 'op':
        if (t.v === '(') { const e = expr(0); expect(')'); return { t: 'paren', e }; }
        if (t.v === '-' || t.v === '+') { const e = expr(70); return { t: 'un', op: t.v, e }; }
        if (t.v === '@') { const e = expr(70); return { t: 'implicit', e }; }
        if (t.v === '{') {
          const rows = [[]];
          for (;;) {
            const nx = toks[p++]; if (!nx) throw new ParseError('Unterminated array', src.length);
            let neg = false, tk = nx;
            if (tk.t === 'op' && (tk.v === '-' || tk.v === '+')) { neg = tk.v === '-'; tk = toks[p++]; }
            let v;
            if (!tk) throw new ParseError('Unterminated array', src.length);
            if (tk.t === 'num') v = { t: 'num', v: neg ? -tk.v : tk.v };
            else if (tk.t === 'str') v = { t: 'str', v: tk.v };
            else if (tk.t === 'bool') v = { t: 'bool', v: tk.v };
            else if (tk.t === 'err') v = { t: 'err', v: tk.v };
            else throw new ParseError('Array constants can only contain values', tk.start);
            rows[rows.length - 1].push(v);
            const sep = toks[p++];
            if (isOp(sep, ',')) continue;
            if (isOp(sep, ';')) { rows.push([]); continue; }
            if (isOp(sep, '}')) break;
            throw new ParseError('Bad array constant', sep ? sep.start : src.length);
          }
          return { t: 'arr', rows };
        }
        throw new ParseError('Unexpected "' + t.v + '"', t.start);
      default: throw new ParseError('Unexpected token', t.start);
    }
  }

  function expr(minBp) {
    let left = primary();
    for (;;) {
      const t = peek();
      if (!t || t.t !== 'op') break;
      if (t.v === '%') { if (60 < minBp) break; p++; left = { t: 'post', op: '%', e: left }; continue; }
      if (t.v === ':') { if (80 < minBp) break; p++; const r = expr(81); left = { t: 'range', l: left, r }; continue; }
      const bp = BIN[t.v]; if (!bp) break;
      if (bp[0] < minBp) break;
      p++;
      const right = expr(bp[1]);
      left = { t: 'bin', op: t.v, l: left, r: right };
    }
    return left;
  }

  if (!toks.length) throw new ParseError('Empty formula', 0);
  const ast = expr(0);
  if (p < toks.length) throw new ParseError('Unexpected "' + (toks[p].v ?? toks[p].t) + '"', toks[p].start);
  return ast;
}

export function walk(node, fn) {
  if (!node) return;
  fn(node);
  switch (node.t) {
    case 'call': node.args.forEach(a => walk(a, fn)); break;
    case 'invoke': walk(node.fn, fn); node.args.forEach(a => walk(a, fn)); break;
    case 'un': case 'post': case 'paren': case 'implicit': case 'spill': walk(node.e, fn); break;
    case 'bin': case 'range': walk(node.l, fn); walk(node.r, fn); break;
    default: break;
  }
}

// ---- Reference text and rewriting -------------------------------------------------------------------

export function refText(n, withSheet = true) {
  let body;
  const c1 = (n.ac1 ? '$' : '') + colName(n.c1), c2 = (n.ac2 ? '$' : '') + colName(n.c2);
  if (n.kind === 'col') body = c1 + ':' + c2;
  else if (n.kind === 'row') body = (n.ar1 ? '$' : '') + (n.r1 + 1) + ':' + (n.ar2 ? '$' : '') + (n.r2 + 1);
  else {
    body = c1 + (n.ar1 ? '$' : '') + (n.r1 + 1);
    if (n.kind === 'range' && (n.r1 !== n.r2 || n.c1 !== n.c2 || true)) body += ':' + c2 + (n.ar2 ? '$' : '') + (n.r2 + 1);
  }
  return (withSheet && n.sheet != null ? quoteSheet(n.sheet) + '!' : '') + body;
}

// Rebuild a formula's text, replacing each reference through fn(node) -> replacement node | null (keep) | false (#REF!)
export function rewrite(src, ast, fn) {
  const refs = [];
  walk(ast, n => { if (n.t === 'ref') refs.push(n); });
  refs.sort((a, b) => a.start - b.start);
  let out = '', last = 0, changed = false;
  for (const n of refs) {
    const r = fn(n);
    if (r === null || r === undefined) continue;
    out += src.slice(last, n.start);
    out += r === false ? '#REF!' : refText(r);
    last = n.end; changed = true;
  }
  if (!changed) return src;
  return out + src.slice(last);
}

// Rewrite sheet names inside a formula (when a sheet is renamed).
export function renameSheetInFormula(src, ast, from, to) {
  return rewrite(src, ast, n => (n.sheet && n.sheet.toLowerCase() === from.toLowerCase() ? { ...n, sheet: to } : null));
}

// Move relative references by (dr, dc), as when copying a formula. Absolute parts stay. Out-of-range -> #REF!
export function offsetFormula(src, ast, dr, dc) {
  return rewrite(src, ast, n => {
    const o = { ...n };
    if (!n.ar1) o.r1 += dr; if (!n.ar2) o.r2 += dr; if (!n.ac1) o.c1 += dc; if (!n.ac2) o.c2 += dc;
    if (n.kind === 'col') { o.r1 = 0; o.r2 = MAXR - 1; } if (n.kind === 'row') { o.c1 = 0; o.c2 = MAXC - 1; }
    if (o.r1 < 0 || o.c1 < 0 || o.r2 >= MAXR || o.c2 >= MAXC || o.r2 < 0 || o.c2 < 0 || o.r1 >= MAXR || o.c1 >= MAXC) return false;
    return o;
  });
}

// Adjust references for rows/columns inserted (count > 0) or deleted (count < 0) on `sheetName` at `index`.
// `owner` is the sheet the formula lives on (unqualified references belong to it).
export function shiftFormula(src, ast, owner, sheetName, axis, index, count) {
  const same = n => (n.sheet == null ? owner : n.sheet).toLowerCase() === sheetName.toLowerCase();
  const key1 = axis === 'row' ? 'r1' : 'c1', key2 = axis === 'row' ? 'r2' : 'c2', max = axis === 'row' ? MAXR : MAXC;
  return rewrite(src, ast, n => {
    if (!same(n)) return null;
    if ((axis === 'row' && n.kind === 'col') || (axis === 'col' && n.kind === 'row')) return null;
    let a = n[key1], b = n[key2];
    if (count > 0) {
      if (a >= index) a += count; if (b >= index) b += count;
      if (a >= max) return false; if (b >= max) b = max - 1;
    } else {
      const del = -count, end = index + del - 1; // deleted [index, end]
      if (a >= index && b <= end) return false; // whole reference deleted
      const shift = x => (x > end ? x - del : x);
      if (a >= index && a <= end) a = index; else a = shift(a);
      if (b >= index && b <= end) b = index - 1; else b = shift(b);
      if (b < a) return false;
    }
    if (a === n[key1] && b === n[key2]) return null;
    return { ...n, [key1]: a, [key2]: b };
  });
}

// Does this formula text reference anything that needs recomputing on every change?
export const VOLATILE = new Set(['NOW', 'TODAY', 'RAND', 'RANDBETWEEN', 'RANDARRAY', 'OFFSET', 'INDIRECT', 'INFO', 'CELL']);

const cache = new Map();
export function compile(src) {
  let c = cache.get(src);
  if (c) return c;
  c = { src, ast: null, error: null };
  try { c.ast = parse(src); } catch (e) { if (e instanceof ParseError) c.error = e; else throw e; }
  if (c.ast) { let vol = false; walk(c.ast, n => { if (n.t === 'call' && VOLATILE.has(n.name)) vol = true; }); c.volatile = vol; }
  if (cache.size > 20000) cache.clear();
  cache.set(src, c);
  return c;
}
export { errFromCode };
