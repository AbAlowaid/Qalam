// Text engine for the PDF export.
//   - splits a line by direction (UAX #9, via bidi-js) and by the font that has each glyph
//   - shapes every run with fontkit (Arabic joining, ligatures, mark placement)
//   - embeds subsetted TrueType and CFF fonts as Type0/Identity-H with a ToUnicode map
//   - writes the text operators for one line
// Layout (where lines break, where each line starts) comes from the browser
// at commit time, so the PDF matches what the user saw on screen.

import bidiFactory from '../vendor/bidi.min.mjs';
import { fallbackChain, resolveFile, loadFontBytes } from './fonts.js';

const bidi = bidiFactory();
const fontkit = window.fontkit;

const fkCache = new Map(); // file -> Promise<fontkit font>
function getFk(file) {
  if (!fkCache.has(file)) {
    fkCache.set(file, loadFontBytes(file).then(buf => fontkit.create(new Uint8Array(buf))));
  }
  return fkCache.get(file);
}

const IGNORABLE = /[​-‏‪-‮⁠-⁩﻿؜]/;

export async function loadChain(family, bold, italic) {
  const out = [];
  for (const id of fallbackChain(family)) {
    const r = resolveFile(id, bold, italic);
    out.push({ file: r.file, synthItalic: r.synthItalic, synthBold: r.synthBold, fk: await getFk(r.file), id });
  }
  return out;
}

// Shape one visual line. Returns glyph runs in left-to-right visual order.
//   text: logical text of the line
//   style: { family, bold, italic, size, dir: 'ltr'|'rtl' }
export async function shapeLine(text, style, chain = null) {
  chain ||= await loadChain(style.family, style.bold, style.italic);
  const size = style.size;
  const unsupported = new Set();
  if (!text) return { runs: [], width: 0, unsupported };

  const levelsInfo = bidi.getEmbeddingLevels(text, style.dir === 'rtl' ? 'rtl' : 'ltr');
  const levels = levelsInfo.levels;

  // Per code point: level + font index. Walk by UTF-16 index because bidi-js does.
  const cells = [];
  for (let i = 0; i < text.length;) {
    const cp = text.codePointAt(i);
    const ch = String.fromCodePoint(cp);
    const len = ch.length;
    const level = levels[i];
    if (IGNORABLE.test(ch)) { i += len; continue; }
    let fi = -1;
    // Combining marks follow the font of their base letter.
    const isMark = /\p{M}/u.test(ch) && cells.length && cells[cells.length - 1].fi >= 0;
    if (isMark && chain[cells[cells.length - 1].fi].fk.hasGlyphForCodePoint(cp)) {
      fi = cells[cells.length - 1].fi;
    } else {
      for (let k = 0; k < chain.length; k++) {
        if (chain[k].fk.hasGlyphForCodePoint(cp)) { fi = k; break; }
      }
    }
    if (fi < 0) {
      if (cp > 0x20) unsupported.add(ch);
      i += len; continue;
    }
    cells.push({ ch, cp, level, fi });
    i += len;
  }

  // Group into segments with the same level and font.
  const segs = [];
  for (const c of cells) {
    const last = segs[segs.length - 1];
    if (last && last.level === c.level && last.fi === c.fi) last.cells.push(c);
    else segs.push({ level: c.level, fi: c.fi, cells: [c] });
  }

  // Shape each segment.
  for (const s of segs) {
    const rtl = (s.level & 1) === 1;
    let str = s.cells.map(c => {
      if (rtl) {
        const m = bidi.getMirroredCharacter(c.ch);
        // Only mirror when this font actually has the mirrored character.
        if (m && chain[s.fi].fk.hasGlyphForCodePoint(m.codePointAt(0))) return m;
      }
      return c.ch;
    }).join('');
    const fk = chain[s.fi].fk;
    // rtlm is switched off because mirroring was done above; keeping both would flip twice.
    const run = fk.layout(str, { rtlm: false, rtla: false }, undefined, undefined, rtl ? 'rtl' : 'ltr');
    const scale = size / fk.unitsPerEm;
    s.rtl = rtl;
    s.text = s.cells.map(c => c.ch).join('');
    s.font = chain[s.fi];
    s.glyphs = run.glyphs.map((g, idx) => {
      const p = run.positions[idx];
      return {
        g,
        adv: p.xAdvance * scale,
        defAdv: g.advanceWidth * scale,
        xo: p.xOffset * scale,
        yo: p.yOffset * scale,
      };
    });
    s.width = s.glyphs.reduce((a, g) => a + g.adv, 0);
  }

  // L2: reverse runs of segments from the highest level down to the lowest odd level.
  let order = segs.slice();
  const maxLevel = Math.max(0, ...segs.map(s => s.level));
  const minOdd = Math.min(...segs.filter(s => s.level & 1).map(s => s.level), Infinity);
  if (isFinite(minOdd)) {
    for (let lv = maxLevel; lv >= minOdd; lv--) {
      for (let i = 0; i < order.length;) {
        if (order[i].level >= lv) {
          let j = i;
          while (j < order.length && order[j].level >= lv) j++;
          const part = order.slice(i, j).reverse();
          order.splice(i, j - i, ...part);
          i = j;
        } else i++;
      }
    }
  }

  const width = order.reduce((a, s) => a + s.width, 0);
  return { runs: order, width, unsupported };
}

export async function measureLine(text, style) {
  return (await shapeLine(text, style)).width;
}

// ---- Font embedding -------------------------------------------------------

function hex16(n) { return n.toString(16).padStart(4, '0'); }
function utf16hex(str) {
  let out = '';
  for (let i = 0; i < str.length; i++) out += hex16(str.charCodeAt(i));
  return out;
}

function collect(stream) {
  return new Promise((resolve, reject) => {
    const parts = [];
    stream.on('data', b => parts.push(b));
    stream.on('end', () => {
      let len = 0; for (const p of parts) len += p.length;
      const out = new Uint8Array(len); let o = 0;
      for (const p of parts) { out.set(p, o); o += p.length; }
      resolve(out);
    });
    stream.on('error', reject);
  });
}

// fontkit's TrueType subsetter writes glyph data without padding but stores the
// offsets in the short `loca` format (offset / 2). Odd lengths then corrupt the
// glyph boundaries and glyphs vanish in viewers. This version pads every glyph
// to a 4 byte boundary, which keeps both loca formats valid.
function createSafeSubset(fk) {
  const sub = fk.createSubset();
  if (fk.directory.tables['CFF ']) return sub;
  sub._addGlyph = function (gid) {
    const glyph = this.font.getGlyph(gid);
    const glyf = glyph._decode();
    const cur = this.font.loca.offsets[gid];
    const next = this.font.loca.offsets[gid + 1];
    const stream = this.font._getTableStream('glyf');
    stream.pos += cur;
    const raw = stream.readBuffer(next - cur);
    const len = next - cur;
    // raw is fontkit's own Buffer type; the encoder only accepts that type.
    const padded = raw.constructor.alloc((len + 3) & ~3);
    for (let i = 0; i < len; i++) padded[i] = raw[i];
    if (glyf && glyf.numberOfContours < 0) {
      for (const comp of glyf.components) {
        padded.writeUInt16BE(this.includeGlyph(comp.glyphID), comp.pos);
      }
    }
    this.glyf.push(padded);
    this.loca.offsets.push(this.offset);
    this.hmtx.metrics.push({ advance: glyph.advanceWidth, bearing: glyph._getMetrics().leftBearing });
    this.offset += padded.length;
    return this.glyf.length - 1;
  };
  return sub;
}

export class FontEmbedder {
  constructor(pdfDoc) {
    this.doc = pdfDoc;
    this.entries = new Map(); // file -> entry
    this.n = 0;
  }

  entryFor(font) {
    let e = this.entries.get(font.file);
    if (!e) {
      e = {
        file: font.file,
        fk: font.fk,
        subset: createSafeSubset(font.fk),
        glyphs: [],          // subset gid - 1 -> glyph
        byId: new Map(),     // glyph id -> subset gid
        ref: this.doc.context.nextRef(),
        tag: 'EF' + (++this.n),
      };
      this.entries.set(font.file, e);
    }
    return e;
  }

  gid(entry, glyph) {
    let gid = entry.byId.get(glyph.id);
    if (gid === undefined) {
      gid = entry.subset.includeGlyph(glyph);
      entry.glyphs[gid - 1] = glyph;
      entry.byId.set(glyph.id, gid);
    }
    return gid;
  }

  // Name a font on a page's resources (once per page) and return the name.
  nameOnPage(page, entry) {
    page.__fontNames = page.__fontNames || new Map();
    if (!page.__fontNames.has(entry.file)) {
      page.__fontNames.set(entry.file, page.node.newFontDictionary(entry.tag, entry.ref));
    }
    return page.__fontNames.get(entry.file);
  }

  async finish() {
    const ctx = this.doc.context;
    for (const e of this.entries.values()) {
      const fk = e.fk;
      const k = 1000 / fk.unitsPerEm;
      const subsetBytes = await collect(e.subset.encodeStream());
      const cff = !!fk.directory.tables['CFF '];
      // fontkit writes the source table length into the CFF1 header's
      // offSize byte. CFF readers only accept offset sizes from 1 to 4.
      if (cff && subsetBytes[0] === 1) subsetBytes[3] = 4;
      const fileRef = ctx.register(ctx.flateStream(subsetBytes, cff ? { Subtype: 'CIDFontType0C' } : { Length1: subsetBytes.length }));
      const baseName = (fk.postscriptName || fk.familyName || 'Font').replace(/[^A-Za-z0-9-]/g, '');
      const tagPrefix = 'AAAAAA'.split('').map((_, i) => String.fromCharCode(65 + ((e.ref.objectNumber * 7 + i * 3) % 26))).join('');
      const baseFont = `${tagPrefix}+${baseName}`;
      const descriptor = ctx.register(ctx.obj({
        Type: 'FontDescriptor',
        FontName: baseFont,
        Flags: 4,
        FontBBox: [fk.bbox.minX * k, fk.bbox.minY * k, fk.bbox.maxX * k, fk.bbox.maxY * k],
        ItalicAngle: fk.italicAngle || 0,
        Ascent: fk.ascent * k,
        Descent: fk.descent * k,
        CapHeight: (fk.capHeight || fk.ascent) * k,
        XHeight: (fk.xHeight || 0) * k,
        StemV: 80,
        [cff ? 'FontFile3' : 'FontFile2']: fileRef,
      }));
      const widths = e.glyphs.map(g => Math.round(g.advanceWidth * k));
      const cid = ctx.register(ctx.obj({
        Type: 'Font',
        Subtype: cff ? 'CIDFontType0' : 'CIDFontType2',
        BaseFont: baseFont,
        ...(!cff && { CIDToGIDMap: 'Identity' }),
        CIDSystemInfo: { Registry: PDFLib.PDFString.of('Adobe'), Ordering: PDFLib.PDFString.of('Identity'), Supplement: 0 },
        FontDescriptor: descriptor,
        DW: 1000,
        W: [1, widths],
      }));
      const toUni = ctx.register(ctx.flateStream(this.cmap(e)));
      ctx.assign(e.ref, ctx.obj({
        Type: 'Font',
        Subtype: 'Type0',
        BaseFont: baseFont,
        Encoding: 'Identity-H',
        DescendantFonts: [cid],
        ToUnicode: toUni,
      }));
    }
  }

  cmap(e) {
    const lines = [];
    e.glyphs.forEach((g, i) => {
      if (!g) return;
      let cps = (g.codePoints && g.codePoints.length) ? g.codePoints : null;
      if (!cps) {
        // Substituted forms (initial, medial, ligature parts) can lose their code
        // points; recover them from names like "uni0644.medi.rlig".
        const m = /^uni([0-9A-Fa-f]{4,6})/.exec(g.name || '') || /^u([0-9A-Fa-f]{4,6})/.exec(g.name || '');
        if (m) cps = [parseInt(m[1], 16)];
      }
      // Parts without a character of their own (separate dot or mark glyphs) map
      // to an empty string so they add nothing when text is copied or searched.
      const str = cps ? String.fromCodePoint(...cps) : '\u0000';
      lines.push(`<${hex16(i + 1)}> <${utf16hex(str)}>`);
    });
    const blocks = [];
    for (let i = 0; i < lines.length; i += 100) {
      const part = lines.slice(i, i + 100);
      blocks.push(`${part.length} beginbfchar\n${part.join('\n')}\nendbfchar`);
    }
    return [
      '/CIDInit /ProcSet findresource begin', '12 dict begin', 'begincmap',
      '/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def',
      '/CMapName /Adobe-Identity-UCS def', '/CMapType 2 def',
      '1 begincodespacerange', '<0000> <FFFF>', 'endcodespacerange',
      ...blocks, 'endcmap', 'CMapName currentdict /CMap defineresource pop', 'end', 'end',
    ].join('\n');
  }
}

// ---- Content stream output -------------------------------------------------

const num = n => {
  if (!isFinite(n)) return '0';
  const s = (Math.round(n * 1000) / 1000).toString();
  return s === '-0' ? '0' : s;
};

// Emit the text operators for one shaped line. The caller has already set up a
// local coordinate system with y pointing down (the page matrix does the flip);
// here a flipped text matrix keeps glyphs upright.
//   x: left edge of the line, y: baseline
export function lineOps(shaped, embedder, page, x, y, size) {
  const ops = [];
  let pen = x;
  for (const run of shaped.runs) {
    const entry = embedder.entryFor(run.font);
    const fname = embedder.nameOnPage(page, entry);
    const shear = run.font.synthItalic ? 0.25 : 0;
    const k = 1000 / size;
    ops.push(`BT`, `${fname.toString()} ${num(size)} Tf`);
    // A bold cut that the font family lacks is drawn as fill plus a thin stroke, as the browser shows it.
    if (run.font.synthBold) ops.push('2 Tr', `${num(size / 28)} w`, '1 j');
    let group = null; // { x, items: [] }
    const flush = () => {
      if (!group) return;
      ops.push(`1 0 ${num(shear)} -1 ${num(group.x)} ${num(y)} Tm`);
      ops.push(`[${group.items.join(' ')}] TJ`);
      group = null;
    };
    for (const g of run.glyphs) {
      const gid = embedder.gid(entry, g.g);
      const hasOffset = Math.abs(g.xo) > 0.001 || Math.abs(g.yo) > 0.001;
      if (hasOffset) {
        flush();
        ops.push(`1 0 ${num(shear)} -1 ${num(pen + g.xo)} ${num(y - g.yo)} Tm`);
        ops.push(`[<${hex16(gid)}>] TJ`);
      } else {
        if (!group) group = { x: pen, items: [] };
        group.items.push(`<${hex16(gid)}>`);
        const diff = g.adv - g.defAdv; // kerning or other advance adjustment
        if (Math.abs(diff) > 0.001) group.items.push(num(-diff * k));
      }
      pen += g.adv;
    }
    flush();
    ops.push('ET');
    if (run.font.synthBold) ops.push('0 Tr');
  }
  return ops;
}
