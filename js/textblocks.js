// Turns pdf.js text items into editable lines and paragraphs.
// All coordinates are in "base space": the page as displayed at its natural
// rotation, in points, origin top left, y pointing down.

import { matchPdfFont, normalizeExtracted, ARABIC_RE } from './fonts.js';

const mul = (m1, m2) => [
  m1[0] * m2[0] + m1[2] * m2[1], m1[1] * m2[0] + m1[3] * m2[1],
  m1[0] * m2[2] + m1[2] * m2[3], m1[1] * m2[2] + m1[3] * m2[3],
  m1[0] * m2[4] + m1[2] * m2[5] + m1[4], m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
];

let uid = 0;

export function buildBlocks(textContent, vt, getFontInfo) {
  // 1. pieces
  const pieces = [];
  for (const it of textContent.items) {
    // Some producers leave glyphs without a Unicode mapping; extractors then return NUL.
    // Those letters are not recoverable, so the piece is flagged instead of guessed.
    const raw = it.str || '';
    const str = normalizeExtracted(raw.replace(/\u0000/g, ''));
    const nul = raw.includes('\u0000');
    const m = mul(vt, it.transform);
    const size = Math.hypot(m[2], m[3]);
    if (!(size > 0.5)) continue;
    const width = Math.abs(it.width * Math.hypot(vt[0], vt[1]));
    const lost = nul && width > 0.35 * size; // a narrow NUL is just a space
    // Whitespace-only items only mark gaps; gaps are measured from the real pieces.
    if (!str.trim() || /^[\p{M}\s]+$/u.test(str)) {
      if (lost && Math.abs(m[1]) <= 0.02 * Math.abs(m[0])) {
        const dx = m[0] >= 0 ? 1 : -1;
        pieces.push({ str: '', x: dx > 0 ? m[4] : m[4] - width, w: width, y: m[5], size, fontName: it.fontName, dir: 'ltr', blank: true, lost: true });
      }
      continue;
    }
    // Only horizontal text is editable.
    if (Math.abs(m[1]) > 0.02 * Math.abs(m[0]) || Math.abs(m[2]) > 0.2 * size) continue;
    const dirx = m[0] >= 0 ? 1 : -1;
    const w = Math.abs(it.width * Math.hypot(vt[0], vt[1]));
    pieces.push({
      str,
      x: dirx > 0 ? m[4] : m[4] - w,
      w,
      y: m[5],
      size,
      fontName: it.fontName,
      dir: it.dir === 'rtl' ? 'rtl' : 'ltr',
      blank: false,
      lost,
    });
  }

  // 2. lines
  pieces.sort((a, b) => a.y - b.y || a.x - b.x);
  const lines = [];
  for (const p of pieces) {
    let target = null;
    for (const ln of lines) {
      const tol = 0.3 * Math.min(ln.size, p.size);
      if (Math.abs(ln.y - p.y) > tol) continue;
      const gap = p.x > ln.x1 ? p.x - ln.x1 : ln.x0 > p.x + p.w ? ln.x0 - (p.x + p.w) : 0;
      if (gap <= 1.3 * Math.max(ln.size, p.size)) { target = ln; break; }
    }
    if (!target) {
      target = { pieces: [], x0: p.x, x1: p.x + p.w, y: p.y, size: p.size };
      lines.push(target);
    }
    target.pieces.push(p);
    if (p.lost) target.lost = true;
    target.x0 = Math.min(target.x0, p.x);
    target.x1 = Math.max(target.x1, p.x + p.w);
    if (!p.blank) target.size = Math.max(target.size, p.size);
  }

  const out = [];
  for (const ln of lines) {
    ln.pieces.sort((a, b) => a.x - b.x);
    const real = ln.pieces.filter(p => !p.blank);
    if (!real.length) continue;
    // Direction of the line: the right-most meaningful piece leads in RTL text.
    const hasRtl = real.some(p => p.dir === 'rtl' && ARABIC_RE.test(p.str));
    const rightmost = real[real.length - 1];
    const paraDir = hasRtl && (rightmost.dir === 'rtl' || real.every(p => p.dir === 'rtl' || !ARABIC_RE.test(p.str) && /^[\s\d.,:;()%/-]*$/.test(p.str))) ? 'rtl' : 'ltr';
    // Visual -> logical order of pieces.
    let seq = ln.pieces.slice();
    const reverseRuns = (arr, dir) => {
      const res = [];
      for (let i = 0; i < arr.length;) {
        if (arr[i].dir === dir) {
          let j = i;
          while (j < arr.length && (arr[j].dir === dir)) j++;
          res.push(...arr.slice(i, j).reverse());
          i = j;
        } else { res.push(arr[i]); i++; }
      }
      return res;
    };
    if (paraDir === 'ltr') seq = reverseRuns(seq, 'rtl');
    else seq = reverseRuns(seq.slice().reverse(), 'ltr');
    let text = '';
    let prev = null;
    for (const p of seq) {
      if (prev && !/\s$/.test(text) && !/^\s/.test(p.str)) {
        const left = p.x < prev.x ? p : prev, right = p.x < prev.x ? prev : p;
        if (right.x - (left.x + left.w) > 0.12 * ln.size) text += ' ';
      }
      text += p.str;
      prev = p;
    }
    // dominant font = the one covering most characters
    const tally = new Map();
    for (const p of real) tally.set(p.fontName, (tally.get(p.fontName) || 0) + p.str.length);
    const fontName = [...tally.entries()].sort((a, b) => b[1] - a[1])[0][0];
    const x0 = Math.min(...real.map(p => p.x));
    const x1 = Math.max(...real.map(p => p.x + p.w));
    out.push({ text: text.trim(), x: x0, w: x1 - x0, y: ln.y, size: real.reduce((s, p) => Math.max(s, p.size), 0), fontName, dir: paraDir, lost: !!ln.lost });
  }

  // 3. blocks (paragraphs)
  out.sort((a, b) => a.y - b.y || a.x - b.x);
  const blocks = [];
  for (const ln of out) {
    let best = null;
    for (let k = blocks.length - 1; k >= 0 && k >= blocks.length - 12; k--) {
      const b = blocks[k];
      const last = b.lines[b.lines.length - 1];
      if (b.closed) continue;
      const dy = ln.y - last.y;
      if (dy <= 0.5 * ln.size || dy > 1.75 * Math.max(ln.size, last.size)) continue;
      if (Math.abs(ln.size - last.size) > 0.12 * last.size) continue;
      if (ln.dir !== last.dir) continue;
      if (ln.fontName !== last.fontName && fontKey(ln.fontName, getFontInfo) !== fontKey(last.fontName, getFontInfo)) continue;
      if (b.lines.length >= 2) {
        const pitch = (last.y - b.lines[0].y) / (b.lines.length - 1);
        if (Math.abs(dy - pitch) > 0.28 * pitch) continue;
      } else if (dy < 0.95 * last.size || last.w < 7 * last.size) continue;
      const tol = 0.7 * ln.size;
      const left = Math.abs(ln.x - last.x) <= tol;
      const right = Math.abs((ln.x + ln.w) - (last.x + last.w)) <= tol;
      const center = Math.abs((ln.x + ln.w / 2) - (last.x + last.w / 2)) <= tol;
      const colW = Math.max(ln.w, ...b.lines.map(l => l.w));
      // The previous line must reach close to the column edge, otherwise it ended a paragraph.
      const prevFull = last.w >= 0.74 * colW;
      let align = null;
      if (ln.dir === 'ltr' ? left && prevFull : right && prevFull) align = ln.dir === 'ltr' ? 'left' : 'right';
      else if (center && !left && !right && b.lines.length >= 1 && Math.abs(ln.w - last.w) < 0.45 * colW) align = 'center';
      else if (left && right && prevFull) align = ln.dir === 'ltr' ? 'left' : 'right';
      if (!align) continue;
      if (b.align && b.align !== align && !(left && right)) continue;
      best = { b, align };
      break;
    }
    if (best) { best.b.lines.push(ln); best.b.align = best.b.align || best.align; }
    else blocks.push({ lines: [ln], align: null });
  }

  return blocks.map(b => finishBlock(b, getFontInfo));
}

function fontKey(name, getFontInfo) {
  const i = getFontInfo(name) || {};
  return `${i.name || name}|${i.bold ? 1 : 0}|${i.italic ? 1 : 0}`.toLowerCase();
}

function finishBlock(b, getFontInfo) {
  const lines = b.lines;
  const x0 = Math.min(...lines.map(l => l.x));
  const x1 = Math.max(...lines.map(l => l.x + l.w));
  const size = lines.reduce((s, l) => s + l.size, 0) / lines.length;
  const dir = lines[0].dir;
  const text = lines.map(l => l.text).join(' ').replace(/ +/g, ' ');
  let pitch = size * 1.2;
  if (lines.length > 1) pitch = (lines[lines.length - 1].y - lines[0].y) / (lines.length - 1);
  const align = b.align || (dir === 'rtl' ? 'right' : 'left');
  const tally = new Map();
  for (const l of lines) tally.set(l.fontName, (tally.get(l.fontName) || 0) + l.text.length);
  const fontName = [...tally.entries()].sort((a, c) => c[1] - a[1])[0][0];
  const info = getFontInfo(fontName) || {};
  const fontMatch = matchPdfFont(info.name || fontName, info, text);
  const first = lines[0];
  const asc = 0.92 * size, desc = 0.28 * size;
  return {
    id: 'b' + (++uid),
    text,
    lines: lines.map(l => ({ text: l.text, x: l.x, w: l.w, y: l.y, size: l.size })),
    x: x0, w: x1 - x0,
    y: first.y - asc,
    h: (lines[lines.length - 1].y + desc) - (first.y - asc),
    baseline: first.y,
    size, dir, align, pitch,
    lineHeight: lines.length > 1 ? Math.max(1, pitch / size) : 1.2,
    multiline: lines.length > 1,
    corrupt: lines.some(l => l.lost),
    fontName,
    fontMatch,
    originalFont: info.name || fontName,
    regions: lines.map(l => ({ x: l.x - 0.5, y: l.y - asc, w: l.w + 1, h: asc + desc })),
  };
}
