// Text matching for Find. Matching ignores what readers ignore: Arabic vowel marks and
// stretching, the different shapes of alef, ya and kaf, Arabic-Indic versus Western digits,
// case, and the shaped letter forms some PDFs store. Offsets are mapped back to the original
// text so highlights land on the right letters.

const IGNORE = /[ً-ٰٟۖ-ۭـ​-‏‪-‮⁦-⁩﻿­]/;
const FOLD = {
  'آ': 'ا', 'أ': 'ا', 'إ': 'ا', 'ٱ': 'ا', // alef forms -> alef
  'ى': 'ي', 'ی': 'ي', 'ے': 'ي',                      // alef maqsura, Persian ya -> ya
  'ک': 'ك',                                                              // Persian kaf -> kaf
  'ھ': 'ه', 'ہ': 'ه',                                          // heh forms -> heh
};

function foldOne(ch) {
  const base = ch.normalize('NFKC');
  let out = '';
  for (const c of base) {
    if (IGNORE.test(c)) continue;
    const cp = c.codePointAt(0);
    if (cp >= 0x660 && cp <= 0x669) out += String(cp - 0x660);
    else if (cp >= 0x6F0 && cp <= 0x6F9) out += String(cp - 0x6F0);
    else if (/\s/.test(c)) out += ' ';
    else out += (FOLD[c] || c).toLowerCase();
  }
  return out;
}

// Returns { s, map } where map[i] is the index in the original text of normalized char i.
export function normalize(text) {
  let s = '';
  const map = [];
  let i = 0;
  for (const ch of text) {
    const n = foldOne(ch);
    for (const c of n) {
      if (c === ' ' && (s.endsWith(' ') || s === '')) continue; // collapse runs of spaces
      s += c;
      for (let unit = 0; unit < c.length; unit++) map.push(i);
    }
    i += ch.length;
  }
  return { s, map, len: text.length };
}

// All matches of query in text: [{ start, end }] in original text offsets.
export function findAll(text, query) {
  const q = normalize(query).s.trim();
  if (!q) return [];
  const { s, map, len } = normalize(text);
  const hits = [];
  let from = 0;
  for (;;) {
    const at = s.indexOf(q, from);
    if (at < 0) break;
    const last = at + q.length - 1;
    // Never split an expanded ligature or a supplementary code point.
    if (map[at] === map[at - 1] || map[last] === map[last + 1]) { from = at + 1; continue; }
    const start = map[at];
    // end: just past the original character that produced the last matched letter
    const nextStart = map[last + 1] !== undefined ? map[last + 1] : len;
    let end = nextStart;
    // trailing ignorable marks (vowels) belong to the match, spaces do not
    while (end > start + 1 && /\s/.test(text[end - 1])) end--;
    hits.push({ start, end });
    from = at + Math.max(1, q.length);
  }
  return hits;
}
