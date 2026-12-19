// Content stream tools used when existing text is edited.
//   scanOps:       finds every operator in a page's content stream with byte offsets
//   analyzePage:   replays pdf.js's operator list to learn where each text-showing
//                  operator lands on the page, how far it advances, and its fill color
//   rewriteStream: replaces chosen text-showing operators by a plain advance, so the
//                  old text is gone but everything after it keeps its position
// The two views are matched by order. If their counts differ, the caller falls
// back to covering the old text instead of removing it.

const isWS = c => c === 0 || c === 9 || c === 10 || c === 12 || c === 13 || c === 32;
const isDelim = c => c === 0x28 || c === 0x29 || c === 0x3C || c === 0x3E || c === 0x5B || c === 0x5D || c === 0x7B || c === 0x7D || c === 0x2F || c === 0x25;

function skipString(b, i) { // b[i] === '('
  let depth = 0;
  for (; i < b.length; i++) {
    const c = b[i];
    if (c === 0x5C) { i++; continue; }
    if (c === 0x28) depth++;
    else if (c === 0x29) { depth--; if (depth === 0) return i + 1; }
  }
  return b.length;
}

function skipArray(b, i) { // b[i] === '['
  let depth = 0;
  for (; i < b.length; i++) {
    const c = b[i];
    if (c === 0x28) { i = skipString(b, i) - 1; continue; }
    if (c === 0x25) { while (i < b.length && b[i] !== 10 && b[i] !== 13) i++; continue; }
    if (c === 0x5B) depth++;
    else if (c === 0x5D) { depth--; if (depth === 0) return i + 1; }
  }
  return b.length;
}

// Returns [{ op, start, end, argStart }] for every operator.
export function scanOps(b) {
  const ops = [];
  const n = b.length;
  let i = 0;
  let argStart = -1;
  const mark = pos => { if (argStart < 0) argStart = pos; };
  while (i < n) {
    const c = b[i];
    if (isWS(c)) { i++; continue; }
    if (c === 0x25) { while (i < n && b[i] !== 10 && b[i] !== 13) i++; continue; }
    if (c === 0x28) { mark(i); i = skipString(b, i); continue; }
    if (c === 0x5B) { mark(i); i = skipArray(b, i); continue; }
    if (c === 0x3C) {
      mark(i);
      if (b[i + 1] === 0x3C) { // dictionary: skip to the matching >>
        let depth = 0;
        while (i < n) {
          if (b[i] === 0x3C && b[i + 1] === 0x3C) { depth++; i += 2; }
          else if (b[i] === 0x3E && b[i + 1] === 0x3E) { depth--; i += 2; if (depth === 0) break; }
          else if (b[i] === 0x28) i = skipString(b, i);
          else i++;
        }
      } else {
        while (i < n && b[i] !== 0x3E) i++;
        i++;
      }
      continue;
    }
    if (c === 0x2F) { mark(i); i++; while (i < n && !isWS(b[i]) && !isDelim(b[i])) i++; continue; }
    if (isDelim(c)) { i++; continue; }
    // regular token: number or operator
    const s = i;
    while (i < n && !isWS(b[i]) && !isDelim(b[i])) i++;
    const first = b[s];
    const isNum = (first >= 0x30 && first <= 0x39) || first === 0x2B || first === 0x2D || first === 0x2E;
    if (isNum) { mark(s); continue; }
    let op = '';
    for (let k = s; k < i; k++) op += String.fromCharCode(b[k]);
    if (op === 'BI') {
      // Inline image: skip the dictionary, then the binary data up to EI.
      let j = i;
      while (j < n) {
        while (j < n && isWS(b[j])) j++;
        if (b[j] === 0x49 && b[j + 1] === 0x44 && (isWS(b[j + 2]) || j + 2 >= n)) { j += 3; break; }
        j++;
      }
      let end = n;
      for (let k = j; k < n - 1; k++) {
        if (b[k] === 0x45 && b[k + 1] === 0x49 && (k === 0 || isWS(b[k - 1])) && (k + 2 >= n || isWS(b[k + 2]))) { end = k + 2; break; }
      }
      i = end;
      argStart = -1;
      continue;
    }
    ops.push({ op, start: s, end: i, argStart: argStart < 0 ? s : argStart });
    argStart = -1;
  }
  return ops;
}

const SHOW_OPS = new Set(['Tj', 'TJ', "'", '"']);

export function showOps(b) {
  return scanOps(b).filter(o => SHOW_OPS.has(o.op));
}

// ---- Replay of pdf.js operator list -------------------------------------

const mul = (m1, m2) => [
  m1[0] * m2[0] + m1[2] * m2[1], m1[1] * m2[0] + m1[3] * m2[1],
  m1[0] * m2[2] + m1[2] * m2[3], m1[1] * m2[2] + m1[3] * m2[3],
  m1[0] * m2[4] + m1[2] * m2[5] + m1[4], m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
];
const apply = (m, x, y) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
const hex = (r, g, b) => '#' + [r, g, b].map(v => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');

export async function analyzePage(page, pdfjs, collectGlyphs = true) {
  const OPS = pdfjs.OPS;
  const list = await page.getOperatorList();
  const vt = page.getViewport({ scale: 1 }).transform;
  const shows = [];
  const glyphRuns = new Map();

  let ctm = [1, 0, 0, 1, 0, 0];
  const stack = [];
  let tm = [1, 0, 0, 1, 0, 0], lm = [1, 0, 0, 1, 0, 0];
  let fs = 0, fm0 = 0.001, fontDir = 1, fontName = null, fontObj = null;
  let cs = 0, ws = 0, th = 1, leading = 0, rise = 0, vertical = false;
  let fill = null;
  let formDepth = 0;
  const textStack = [];

  const getFont = id => {
    try { return page.commonObjs.has(id) ? page.commonObjs.get(id) : null; } catch { return null; }
  };

  const doShow = glyphs => {
    let adv = 0;
    let count = 0;
    for (const g of glyphs) {
      if (typeof g === 'number') { adv += -g * fs / 1000; continue; }
      if (g == null) continue;
      count++;
      const spacing = (g.isSpace ? ws : 0) + cs;
      adv += (g.width || 0) * fs * fm0 + spacing * fontDir;
    }
    const advTotal = adv * th;
    if (formDepth === 0) {
      const asc = Math.abs(fontObj && fontObj.ascent ? fontObj.ascent : 0.9);
      const desc = Math.abs(fontObj && fontObj.descent ? fontObj.descent : 0.25);
      const full = mul(vt, mul(ctm, tm));
      const xs = [0, advTotal], pts = [];
      for (const x of xs) {
        pts.push(apply(full, x, rise - desc * fs));
        pts.push(apply(full, x, rise + asc * fs));
      }
      const x0 = Math.min(...pts.map(p => p[0])), x1 = Math.max(...pts.map(p => p[0]));
      const y0 = Math.min(...pts.map(p => p[1])), y1 = Math.max(...pts.map(p => p[1]));
      const origin = apply(full, 0, rise);
      // The glyph characters of an Arabic-only run (or spaces), in drawing order (see repairRuns in viewer.js).
      let vis = null;
      if (collectGlyphs && count >= 1) {
        const u = glyphs.filter(g => g && typeof g !== 'number').map(g => g.unicode || '');
        if (u.every(x => /^[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF ]+$/.test(x))) vis = u;
      }
      // Save the character codes separately from PDF.js's normalized text.
      // Composite Identity-H fonts use these codes to address glyphs.
      if (collectGlyphs && count && fontName) {
        if (!glyphRuns.has(fontName)) glyphRuns.set(fontName, []);
        glyphRuns.get(fontName).push({ index: shows.length, glyphs: glyphs.filter(g => g && typeof g !== 'number') });
      }
      shows.push({
        index: shows.length,
        vis,
        bbox: { x0, y0, x1, y1 },
        origin: { x: origin[0], y: origin[1] },
        size: fs * Math.hypot(full[2], full[3]),
        color: fill,
        fontName,
        vertical,
        glyphCount: count,
        letters: glyphs.reduce((n, g) => n + (g && typeof g !== 'number' && !g.isSpace && g.unicode !== ' ' && g.unicode !== '\u00a0' ? 1 : 0), 0),
        // number for a TJ array that moves the pen by the same distance
        skip: fs !== 0 ? -adv * 1000 / fs : null,
      });
    }
    tm = mul(tm, [1, 0, 0, 1, advTotal, 0]);
  };

  const moveText = (x, y) => { lm = mul(lm, [1, 0, 0, 1, x, y]); tm = lm.slice(); };

  for (let i = 0; i < list.fnArray.length; i++) {
    const fn = list.fnArray[i];
    const a = list.argsArray[i];
    switch (fn) {
      case OPS.save: stack.push({ ctm: ctm.slice(), fs, fm0, fontDir, fontName, fontObj, cs, ws, th, leading, rise, fill, vertical }); break;
      case OPS.restore: { const s = stack.pop(); if (s) ({ fs, fm0, fontDir, fontName, fontObj, cs, ws, th, leading, rise, fill, vertical } = s, ctm = s.ctm); break; }
      case OPS.transform: ctm = mul(ctm, a); break;
      case OPS.paintFormXObjectBegin:
        stack.push({ ctm: ctm.slice(), fs, fm0, fontDir, fontName, fontObj, cs, ws, th, leading, rise, fill, vertical });
        if (a && a[0]) ctm = mul(ctm, a[0]);
        formDepth++;
        break;
      case OPS.paintFormXObjectEnd: {
        formDepth = Math.max(0, formDepth - 1);
        const s = stack.pop(); if (s) ({ fs, fm0, fontDir, fontName, fontObj, cs, ws, th, leading, rise, fill, vertical } = s, ctm = s.ctm);
        break;
      }
      case OPS.beginText: tm = [1, 0, 0, 1, 0, 0]; lm = [1, 0, 0, 1, 0, 0]; break;
      case OPS.endText: break;
      case OPS.setCharSpacing: cs = a[0]; break;
      case OPS.setWordSpacing: ws = a[0]; break;
      case OPS.setHScale: th = a[0] / 100; break;
      case OPS.setLeading: leading = a[0]; break;
      case OPS.setTextRise: rise = a[0]; break;
      case OPS.setFont: {
        fontName = a[0];
        fontObj = getFont(a[0]);
        fs = Math.abs(a[1]); fontDir = a[1] < 0 ? -1 : 1;
        fm0 = fontObj && fontObj.fontMatrix ? fontObj.fontMatrix[0] : 0.001;
        vertical = !!(fontObj && fontObj.vertical);
        break;
      }
      case OPS.moveText: moveText(a[0], a[1]); break;
      case OPS.setLeadingMoveText: leading = -a[1]; moveText(a[0], a[1]); break;
      case OPS.setTextMatrix: tm = a.slice(0, 6); lm = a.slice(0, 6); break;
      case OPS.nextLine: moveText(0, -leading); break;
      case OPS.showText: doShow(a[0]); break;
      case OPS.showSpacedText: doShow(a[0]); break;
      case OPS.nextLineShowText: moveText(0, -leading); doShow(a[0]); break;
      case OPS.nextLineSetSpacingShowText: ws = a[0]; cs = a[1]; moveText(0, -leading); doShow(a[2]); break;
      case OPS.setFillRGBColor: fill = typeof a[0] === 'string' ? a[0] : hex(a[0], a[1], a[2]); break;
      case OPS.setFillGray: fill = hex(a[0], a[0], a[0]); break;
      case OPS.setFillCMYKColor: {
        const [c, m, y, k] = a;
        fill = hex(255 * (1 - Math.min(1, c + k)), 255 * (1 - Math.min(1, m + k)), 255 * (1 - Math.min(1, y + k)));
        break;
      }
      default: break;
    }
  }
  return { shows, vt, glyphRuns };
}

export function pageContentBytes(page) {
  const { PDFArray, PDFRawStream, decodePDFRawStream } = PDFLib;
  const c = page.node.Contents();
  const streams = [];
  if (c instanceof PDFArray) { for (let i = 0; i < c.size(); i++) streams.push(c.lookup(i)); }
  else if (c) streams.push(c);
  const chunks = streams.map(s => (s instanceof PDFRawStream ? decodePDFRawStream(s).decode() : s.getUnencodedContents()));
  const len = chunks.reduce((a, b) => a + b.length + 1, 0);
  const out = new Uint8Array(len);
  let o = 0;
  for (const ch of chunks) { out.set(ch, o); o += ch.length; out[o++] = 10; }
  return out;
}

// Match marked content against the same operator indices used for removal.
// Discard the logical string too when its visible text is rewritten.
export function markedLines(bytes, ops = scanOps(bytes)) {
  const lines = [], stack = [];
  let count = 0;
  const decode = new TextDecoder('latin1');
  for (const op of ops) {
    if (SHOW_OPS.has(op.op)) count++;
    if (op.op === 'BDC' || op.op === 'BMC') {
      const args = decode.decode(bytes.subarray(op.argStart, op.start));
      const match = /\/ActualText\s*<([\da-f]+)>/i.exec(args);
      const dir = /\/WarraqDir\s*\/(ltr|rtl)/.exec(args)?.[1];
      stack.push(match && { start: op.argStart, end: op.end, first: count, dir, hex: match[1] });
    } else if (op.op === 'EMC') {
      const line = stack.pop();
      if (line && count > line.first) lines.push({ ...line, stop: count });
    }
  }
  return { lines, count };
}

// ---- Rewrite -------------------------------------------------------------

const num = n => (Math.round(n * 1000) / 1000).toString();

// removals: Map<showIndex, skipNumber>. Returns { bytes, removed: Set<showIndex> }.
export function rewriteStream(bytes, removals) {
  const ops = scanOps(bytes);
  const shows = ops.filter(o => SHOW_OPS.has(o.op));
  const changed = markedLines(bytes, ops).lines.filter(l => {
    if (!l.dir) return false;
    for (let i = l.first; i < l.stop; i++) if (removals.has(i)) return true;
    return false;
  });
  const edits = changed.map(l => ({ ...l, replacement: '/Span BMC' }));
  const pieces = [];
  const removed = new Set();
  let cursor = 0;
  const enc = s => Uint8Array.from(s, ch => ch.charCodeAt(0));
  shows.forEach((s, idx) => {
    if (!removals.has(idx)) return;
    if (s.op === '"') return; // rare; handled by the cover fallback
    const skip = removals.get(idx);
    if (skip == null || !isFinite(skip)) return;
    edits.push({ start: s.argStart, end: s.end, replacement: (s.op === "'" ? 'T* ' : '') + `[${num(skip)}] TJ` });
    removed.add(idx);
  });
  for (const edit of edits.sort((a, b) => a.start - b.start)) {
    pieces.push(bytes.subarray(cursor, edit.start), enc(edit.replacement));
    cursor = edit.end;
  }
  pieces.push(bytes.subarray(cursor));
  let len = 0; for (const p of pieces) len += p.length;
  const out = new Uint8Array(len);
  let o = 0; for (const p of pieces) { out.set(p, o); o += p.length; }
  return { bytes: out, removed };
}
