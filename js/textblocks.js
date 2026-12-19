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
    const suspect = it.unreliable || /[\u0001-\u0008\u000B-\u001F\u007F-\u009F\uFFFD\uFFFE\uFFFF\p{Co}]/u.test(raw)
      || /(?:Ã[\u0080-\u00BF]|[ØÙ][\u0080-\u00BF]){2,}/u.test(raw);
    const m = mul(vt, it.transform);
    const size = Math.hypot(m[2], m[3]);
    if (!(size > 0.5)) continue;
    const width = Math.abs(it.width * Math.hypot(vt[0], vt[1]));
    const lost = suspect || (nul && width > 0.35 * size); // a narrow NUL is just a space
    // Some producers (Chrome, Skia) emit vowel signs and other combining marks as items of their own.
    // They are kept and put back after their base letter below, so editing a line does not strip them.
    if (str.trim() && /^[\p{M}\s]+$/u.test(str) && Math.abs(m[1]) <= 0.02 * Math.abs(m[0])) {
      pieces.marks = pieces.marks || [];
      pieces.marks.push({ str: str.trim(), x: m[0] >= 0 ? m[4] + width / 2 : m[4] - width / 2, y: m[5], size, at: pieces.length });
      continue;
    }
    // Whitespace-only items only mark gaps; gaps are measured from the real pieces.
    if (!str.trim() || /^[\p{M}\s]+$/u.test(str)) {
      if (lost && Math.abs(m[1]) <= 0.02 * Math.abs(m[0])) {
        const dx = m[0] >= 0 ? 1 : -1;
        pieces.push({ str: '', x: dx > 0 ? m[4] : m[4] - width, w: width, y: m[5], size, fontName: it.fontName, dir: it.dir || 'ltr', blank: true, lost: true });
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
      lost, verified: it.verified,
    });
  }

  if (pieces.marks) attachMarks(pieces, pieces.marks);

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

  // Separate an inline bold word, or an Arabic span in an English
  // sentence, so changing it doesn't flatten the surrounding typography.
  const styled = [];
  for (const ln of lines) {
    ln.pieces.sort((a, b) => a.x - b.x);
    const runs = [];
    for (const piece of ln.pieces) {
      const key = fontKey(piece.fontName, getFontInfo);
      const prev = runs.at(-1);
      if (!prev || prev.key !== key || Math.abs(prev.size - piece.size) > piece.size * 0.1) {
        runs.push({ key, y: piece.y, size: piece.size, pieces: [], inline: true });
      }
      runs.at(-1).pieces.push(piece);
    }
    if (!ln.lost && runs.length > 1 && runs.every(r => r.pieces.some(p => /\p{L}/u.test(p.str)))) styled.push(...runs);
    else styled.push(ln);
  }

  const out = [];
  for (const ln of styled) {
    const real = ln.pieces.filter(p => !p.blank);
    if (!real.length && ln.lost) real.push(...ln.pieces);
    if (!real.length) continue;
    // Direction of the line: the right-most meaningful piece leads in RTL text.
    const hasRtl = real.some(p => p.dir === 'rtl' && (p.blank || ARABIC_RE.test(p.str)));
    const rightmost = real.findLast(p => /\p{L}/u.test(p.str)) || real.at(-1);
    const paraDir = hasRtl && (rightmost.dir === 'rtl' || real.every(p => p.dir === 'rtl' || !ARABIC_RE.test(p.str) && /^[\s\d.,:;()%/-]*$/.test(p.str))) ? 'rtl' : 'ltr';
    // Visual -> logical order of pieces.
    let seq = ln.pieces.slice();
    if (paraDir === 'rtl') {
      // A detached colon belongs to the preceding label, not the number.
      // Brackets painted as individual glyphs are visually mirrored.
      const mirror = { '(': ')', ')': '(', '[': ']', ']': '[', '{': '}', '}': '{' };
      seq = seq.map((p, i) => {
        if (!/^[.:;!?،؛؟()[\]{}]+$/.test(p.str) || p.verified) return p;
        if (seq[i - 1]?.dir === 'ltr' && seq[i + 1]?.dir === 'ltr' && /^[.:]$/.test(p.str)) return p;
        return { ...p, str: mirror[p.str] || p.str, dir: 'rtl' };
      });
    }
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
    out.push({ text: text.trim(), x: x0, w: x1 - x0, y: ln.y, size: real.reduce((s, p) => Math.max(s, p.size), 0), fontName, dir: paraDir, lost: !!ln.lost, inline: ln.inline, verified: real.every(p => p.verified) });
  }

  // 3. blocks (paragraphs)
  out.sort((a, b) => a.y - b.y || a.x - b.x);
  const blocks = [];
  for (const ln of out) {
    let best = null;
    for (let k = blocks.length - 1; k >= 0 && k >= blocks.length - 12; k--) {
      const b = blocks[k];
      const last = b.lines[b.lines.length - 1];
      if (ln.inline || last.inline) continue;
      const dy = ln.y - last.y;
      if (dy <= 0.5 * ln.size || dy > 1.75 * Math.max(ln.size, last.size)) continue;
      if (Math.abs(ln.size - last.size) > 0.12 * last.size) continue;
      if (ln.dir !== last.dir || ln.lost || last.lost) continue;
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

// Put each detached mark back on its base letter. The content stream draws a mark just before the
// glyph it belongs to (producers write right-to-left lines in visual order), so the next real piece
// is the base; it is the piece's last letter in reading order, which is its left-most glyph.
// For left-to-right bases the mark follows its letter instead. Position is only the fallback.
function attachMarks(pieces, marks) {
  const real = p => !p.blank && !p.lost && p.str;
  for (const mk of marks) {
    const near = p => Math.abs(p.y - mk.y) <= 0.6 * Math.max(p.size, mk.size);
    let target = null;
    for (let i = mk.at; i < pieces.length && i < mk.at + 4; i++) {
      const p = pieces[i];
      if (!real(p)) continue;
      if (near(p) && p.dir === 'rtl') target = p;
      break;
    }
    if (!target) {
      for (let i = Math.min(mk.at, pieces.length) - 1; i >= 0 && i >= mk.at - 4; i--) {
        const p = pieces[i];
        if (!real(p)) continue;
        if (near(p)) target = p;
        break;
      }
    }
    if (target) {
      const d = mk.x < target.x ? target.x - mk.x : mk.x > target.x + target.w ? mk.x - (target.x + target.w) : 0;
      if (d > 1.6 * mk.size) target = null;
    }
    if (!target) {
      // fall back on position: the piece whose span holds the mark, else the closest one
      let bd = Infinity;
      for (const p of pieces) {
        if (!real(p) || !near(p)) continue;
        const d = mk.x < p.x ? p.x - mk.x : mk.x > p.x + p.w ? mk.x - (p.x + p.w) : 0;
        if (d < bd) { bd = d; target = p; }
      }
      if (!target || bd > 0.9 * mk.size) continue;
    }
    const chars = [...target.str];
    let at = chars.length;
    // after the last base letter and any marks already on it
    chars.splice(at, 0, ...mk.str);
    target.str = chars.join('');
  }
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
  const text = lines.map(l => l.text).join(' ');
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
    verified: lines.every(l => l.verified),
    fontName,
    fontMatch,
    originalFont: info.name || fontName,
    regions: lines.map(l => ({ x: l.x - 0.5, y: l.y - asc, w: l.w + 1, h: asc + desc })),
  };
}
