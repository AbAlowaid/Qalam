import { markedLines, pageContentBytes } from './pdfops.js';
// Keep PDF font resources scoped to their source. PDF.js generates a private
// character map for painting, so use the original font program for typing.
import { FAMILIES, loadFontBytes, normName, normalizeExtracted, registerEmbedded, resolveFile } from './fonts.js';

const lookup = (dict, key) => dict?.lookup(PDFLib.PDFName.of(key));
const nameOf = obj => obj?.decodeText?.() || '';
const familyKey = name => normName(name).replace(/(?:regular|bolditalic|bold|italic|oblique|roman|book|medium|mt)+$/, '');
const parsed = new WeakMap();
const decoders = new Map();

export function fontResources(page) {
  const resources = new Map();
  const fonts = lookup(page?.node.Resources(), 'Font');
  for (const key of fonts?.keys() || []) {
    try {
      const font = fonts.lookup(key);
      const cid = lookup(font, 'DescendantFonts')?.lookup(0) || font;
      const descriptor = lookup(cid, 'FontDescriptor');
      const stream = lookup(descriptor, 'FontFile2') || lookup(descriptor, 'FontFile3');
      const mapping = lookup(cid, 'CIDToGIDMap');
      const identity = nameOf(lookup(font, 'Encoding')) === 'Identity-H' && (!mapping || nameOf(mapping) === 'Identity');
      const resource = { stream, identity, mapped: !!lookup(font, 'ToUnicode') };
      for (const obj of [lookup(font, 'BaseFont'), lookup(cid, 'BaseFont'), lookup(descriptor, 'FontName')]) {
        const name = nameOf(obj);
        if (!name) continue;
        const prev = resources.get(name);
        resources.set(name, prev === null || (prev && prev.stream !== stream) ? null : resource);
      }
    } catch { /* A malformed resource must not prevent editing the rest. */ }
  }
  return resources;
}

function program(resource) {
  const stream = resource?.stream;
  if (!stream) return null;
  if (!parsed.has(stream)) {
    let result = null;
    try {
      const bytes = PDFLib.decodePDFRawStream(stream).decode().slice();
      if (bytes.length && bytes.length < 32 * 1024 * 1024) {
        const fk = window.fontkit.create(bytes);
        if (fk.directory?.tables.cmap && (fk.directory.tables.glyf || fk.directory.tables['CFF '])) {
          result = { fk, bytes, ids: new Map() };
        }
      }
    } catch { /* Stripped subsets are common. */ }
    parsed.set(stream, result);
  }
  return parsed.get(stream);
}

export async function matchSourceFont(block, resources) {
  const m = block.fontMatch;
  if (m.reason === 'custom') return;
  const exact = familyKey(m.name.replace(/-\d+$/, '')) === familyKey(FAMILIES[m.family].css);
  if (exact) m.reason = 'bundled';
  if (exact && /^[A-Z]{6}\+/.test(block.originalFont)) return;
  let source = program(resources.get(block.originalFont));
  // A new subset can have no Unicode cmap, while the same page still
  // embeds the full face used for the original. Require its PostScript name.
  if (!source && block.verified && !exact) {
    for (const [name, resource] of resources) {
      if (normName(name.replace(/-\d+$/, '')) !== normName(m.name)) continue;
      const candidate = program(resource);
      if (candidate && normName(candidate.fk.postscriptName) === normName(m.name)) {
        source = candidate;
        break;
      }
    }
  }
  if (!source || !block.text) return;
  const { fk, bytes, ids } = source;
  try {
    // A stripped Arabic subset contains pre-shaped glyphs, not the rules
    // for joining new letters. Prefer the complete matching cut in that case.
    const arabic = /\p{Script=Arabic}/u.test(block.text);
    if (arabic && !fk.directory.tables.GSUB) return;
    const missing = [...block.text].some(ch => !/\s/u.test(ch) && !fk.hasGlyphForCodePoint(ch.codePointAt(0)));
    if (missing) return;
    const name = fk.familyName || m.name;
    const cut = [m.family, m.bold, m.italic].join('/');
    if (!ids.has(cut)) ids.set(cut, registerEmbedded(name, bytes, fk, m).catch(() => null));
    const id = await ids.get(cut);
    if (id) Object.assign(m, { family: id, reason: 'embedded' });
  } catch { /* No usable Unicode cmap or layout tables. Keep the matched face. */ }
}

// Build an inverse shaping table for the isolated, initial, medial and
// final forms. In Noto Naskh/Kufi a base plus a separate dot glyph is ONE
// letter. A single glyph's Unicode value cannot identify that letter.
async function decoder(file) {
  if (!decoders.has(file)) decoders.set(file, loadFontBytes(file).then(buf =>
    makeDecoder(window.fontkit.create(new Uint8Array(buf)))));
  return decoders.get(file);
}

function makeDecoder(fk) {
  const pairs = new Map();
  const shape = s => fk.layout(s, {}, 'arab', undefined, 'rtl').glyphs.map(g => g.id);
  const letters = [...'ءآأؤإئابةتثجحخدذرزسشصضطظعغفقكلمنهوىي'];
  // Lateef also combines hamza and short vowels, and shadda plus
  // another vowel. Derive these forms from the actual font tables.
  if (/lateef/i.test(fk.postscriptName)) {
    for (const marks of ['َّ', 'ُّ', 'ِّ']) {
      const [mark] = shape('ب' + marks);
      pairs.set(String(mark), marks);
    }
    letters.push('أَ', 'أُ', 'إِ');
  }
  for (const ch of letters) {
    for (const prefix of ['', 'ـ']) for (const suffix of ['', 'ـ']) {
      const ids = shape(prefix + ch + suffix);
      if (prefix) ids.pop();
      if (suffix) ids.shift();
      if (!ids.length || ids.includes(0)) continue;
      const key = ids.join(',');
      if (!pairs.has(key)) pairs.set(key, ch);
      else if (pairs.get(key) !== ch) pairs.set(key, null);
    }
  }
  contextualForms(fk, pairs);
  return glyphs => {
    const ids = glyphs.map(g => g.originalCharCode);
    const text = [];
    for (let i = 0; i < ids.length;) {
      const pair = pairs.get(ids.slice(i, i + 2).join(','));
      if (pair) { text.push(pair); i += 2; continue; }
      const letter = pairs.get(String(ids[i])) || normalizeExtracted(glyphs[i].unicode || '');
      if (!letter || !/^[\p{Script=Arabic}\p{M}\s.,،؛؟]+$/u.test(letter)) return null;
      text.push(letter);
      i++;
    }
    const candidate = text.reverse().join('').normalize('NFC');
    // Never accept a guess. Re-shaping must produce the exact original
    // glyph sequence, including every vowel, dot and punctuation mark.
    return shape(candidate).join(',') === ids.join(',') ? candidate : null;
  };
}

// Trace single-glyph substitutions back to a Unicode base. Contextual
// alternates in e.g. Amiri can have neither glyph names nor cmap entries.
// This map only proposes letters. The decoder still verifies the full run.
function contextualForms(fk, pairs) {
  try {
    const edges = new Map();
    let budget = 100000;
    for (const lookup of fk.GSUB.lookupList.toArray()) {
      if (lookup.lookupType !== 1) continue;
      for (const table of lookup.subTables) {
        const { coverage } = table;
        const link = (from, index) => {
          const to = table.version === 1 ? (from + table.deltaGlyphID) & 0xffff : table.substitute.get(index);
          if (!to || from === to) return;
          if (!edges.has(from)) edges.set(from, []);
          edges.get(from).push(to);
        };
        if (coverage.version === 1) {
          if ((budget -= coverage.glyphs.length) < 0) return;
          coverage.glyphs.forEach(link);
        } else {
          for (const { start, end, startCoverageIndex } of coverage.rangeRecords) {
            if ((budget -= end - start + 1) < 0) return;
            for (let g = start; g <= end; g++) link(g, startCoverageIndex + g - start);
          }
        }
      }
    }
    // Map iterators visit newly appended entries, including chained forms.
    for (const [key, ch] of pairs) {
      if (!ch || key.includes(',')) continue;
      for (const to of edges.get(Number(key)) || []) {
        if (!pairs.has(String(to))) pairs.set(String(to), ch);
      }
    }
  } catch { /* Unrecognized lookup format. Keep the basic forms. */ }
}

// Replace only the PDF.js items covered by this horizontal run. Leave
// unrelated columns, lines and other fonts alone.
export function restoreRun(tc, an, indices, str, dir, fontName, unreliable = false, marked = false) {
  const shows = indices.map(i => an.shows[i]);
  const first = shows.find(s => s?.bbox.x1 > s?.bbox.x0 && s.size > 0);
  if (!first || shows.some(s => !s || s.vertical)) return;
  const vt = an.vt, scale = vt[0];
  if (!scale || vt[1] || vt[2] || vt[3] !== -scale) return;
  const y = first.origin.y, size = first.size;
  let x = Infinity, end = -Infinity;
  const names = new Set();
  for (const s of shows) {
    if (Math.abs(s.origin.y - y) > size * 0.8) return;
    x = Math.min(x, s.bbox.x0);
    end = Math.max(end, s.bbox.x1);
    names.add(s.fontName);
  }
  if (!(end > x)) return;
  const kept = [];
  for (const it of tc.items) {
    if (!names.has(it.fontName)) { kept.push(it); continue; }
    const a = it.transform[4] * scale + vt[4], b = vt[5] - it.transform[5] * scale;
    const w = it.width * Math.abs(scale);
    if (Math.abs(b - y) > size * 0.8 || a + w < x - 0.5 || a > end + 0.5) { kept.push(it); continue; }
    if (it.str.trim() && w && (a < x - 1 || a + w > end + (marked ? size * 1.5 : 1))) return;
  }
  const fs = size / scale;
  kept.push({ str, dir, width: (end - x) / Math.abs(scale), fontName: fontName || first.fontName,
    transform: [fs, 0, 0, fs, (x - vt[4]) / scale, (vt[5] - y) / scale],
    verified: !unreliable, unreliable });
  tc.items = kept;
}

function latinMap(source) {
  if (!source.reverse) {
    const reverse = new Map();
    for (const cp of source.fk.characterSet) {
      if (cp < 32 || cp > 0x24F) continue;
      const gid = source.fk.glyphForCodePoint(cp).id;
      if (gid && !reverse.has(gid)) reverse.set(gid, String.fromCodePoint(cp));
    }
    source.reverse = reverse;
  }
  return source.reverse;
}

// Some producers map an unencoded stylistic alternate to its numeric
// glyph ID as though that ID were Unicode (e.g. C.ss01 becomes §).
// Verify the proposed reading against the font, including contextual GSUB.
function latinReading(source, glyphs) {
  const { fk } = source;
  const map = latinMap(source);
  const alternate = gid => {
    const name = fk.getGlyph(gid).name || '';
    const match = /^([A-Za-z])(?:\.|$)/.exec(name) || /^(f_f_i|f_f_l|f_i|f_l|f_f|ffi|ffl|fi|fl)(?:\.|$)/.exec(name);
    return match?.[1].replaceAll('_', '');
  };
  const chars = glyphs.map(g => map.get(g.originalCharCode) || alternate(g.originalCharCode));
  if (!chars.every(Boolean) || !chars.some(c => /[A-Za-z]/.test(c))) return null;
  const text = chars.join('');
  if (text === glyphs.map(g => g.unicode).join('')) return null;
  const shaped = fk.layout(text).glyphs;
  return shaped.length === glyphs.length && shaped.every((g, i) => g.id === glyphs[i].originalCharCode) ? text : null;
}

export async function recoverGlyphs(tc, an, fonts, resources, skia) {
  for (const [key, runs] of an.glyphRuns) {
    const name = fonts[key]?.name;
    const resource = resources.get(name);
    if (!resource?.identity) continue;
    const broken = g => !g.unicode || /[\p{Co}\u0000-\u001F\uFFFD]/u.test(g.unicode);
    const needsRepair = runs.some(r => r.glyphs.some(broken));
    if (resource.mapped && !needsRepair && skia) continue;
    try {
      const family = { notonaskharabic: 'naskh', notokufiarabic: 'kufi', lateef: 'lateef' }[familyKey(name)];
      const decode = family && skia && needsRepair ? await decoder(resolveFile(family, /Bold/.test(name), false).file) : null;
      const source = program(resource);
      if (!source && !needsRepair) continue;
      const arabic = source?.fk.directory.tables.GSUB && source.fk.hasGlyphForCodePoint(0x0627);
      const rawId = g => source && g.unicode?.length === 1 && g.unicode.charCodeAt(0) === g.originalCharCode &&
        source.fk.glyphForCodePoint(g.originalCharCode).id !== g.originalCharCode;
      const mismatch = g => source && g.unicode?.length === 1 && g.unicode.charCodeAt(0) <= 0x024f &&
        source.fk.glyphForCodePoint(g.unicode.charCodeAt(0)).id !== g.originalCharCode;
      const groups = [];
      for (const run of runs) {
        const s = an.shows[run.index], last = groups.at(-1);
        if (!last || run.index !== last.end + 1 || Math.abs(last.y - s.origin.y) > s.size * 0.75 ||
            s.bbox.x0 > last.x + s.size * 1.1 || s.bbox.x0 < last.x - s.size * 1.1) {
          groups.push({ y: s.origin.y, indices: [], glyphs: [] });
        }
        const group = groups.at(-1);
        if (s.bbox.x1 > s.bbox.x0) group.y = s.origin.y;
        group.end = run.index;
        group.x = s.bbox.x1;
        group.indices.push(run.index);
        group.glyphs.push(...run.glyphs);
      }
      for (const { indices, glyphs } of groups) {
        const unnamed = glyphs.some(broken) || glyphs.some(rawId);
        const ligature = arabic && glyphs.some(g => g.unicode?.length > 1 && /\p{Script=Arabic}/u.test(g.unicode));
        if (resource.mapped && !unnamed && !ligature && !glyphs.some(mismatch)) continue;
        let text = decode?.(glyphs);
        if (!text && arabic && (unnamed || ligature || !resource.mapped)) {
          source.decode ||= makeDecoder(source.fk);
          text = source.decode(glyphs);
        }
        if (text) { restoreRun(tc, an, indices, text, 'rtl', key); continue; }
        if (source) text = latinReading(source, glyphs);
        if (text) restoreRun(tc, an, indices, text, 'ltr', key);
        else if (unnamed) {
          // Keep all the ink selectable even if the extractor dropped
          // entire words, or split a line at a series of unnamed glyphs.
          restoreRun(tc, an, indices, '', family || arabic || /[\u0600-\u06ff\ufb50-\ufeff]/.test(glyphs.map(g => g.unicode).join('')) ? 'rtl' : 'ltr', key, true);
        }
      }
    } catch { /* Unknown mapping: the normal extraction safety checks apply. */ }
  }
}

// PDF.js exposes painted glyphs even for marked content. On files saved by
// Warraq prefer the whole logical line over a second bidi transformation.
export function restoreMarkedText(page, tc, an) {
  if (!page) return;
  try {
    const fonts = lookup(page.node.Resources(), 'Font');
    if (!fonts?.keys().some(k => /^EF\d+/.test(nameOf(k)))) return;
    const { lines, count } = markedLines(pageContentBytes(page));
    if (count !== an.shows.length) return;
    for (const line of lines) {
      if (!line.dir) continue;
      const text = PDFLib.PDFHexString.of(line.hex).decodeText();
      const ids = Array.from({ length: line.stop - line.first }, (_, i) => line.first + i);
      const main = ids.reduce((best, i) => an.shows[i].letters > an.shows[best].letters ? i : best);
      restoreRun(tc, an, ids, text, line.dir, an.shows[main].fontName, false, true);
    }
  } catch { /* An unreadable stream still has the PDF.js text layer. */ }
}
