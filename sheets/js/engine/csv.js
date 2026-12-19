// CSV / TSV: parsing with delimiter and encoding detection (UTF-8, UTF-16, Windows-1256 Arabic), and export.
import { MAXC } from './values.js';

export function decodeBytes(u8) {
  if (u8.length >= 3 && u8[0] === 0xEF && u8[1] === 0xBB && u8[2] === 0xBF) return new TextDecoder('utf-8').decode(u8.subarray(3));
  if (u8.length >= 2 && u8[0] === 0xFF && u8[1] === 0xFE) return new TextDecoder('utf-16le').decode(u8.subarray(2));
  if (u8.length >= 2 && u8[0] === 0xFE && u8[1] === 0xFF) return new TextDecoder('utf-16be').decode(u8.subarray(2));
  try { return new TextDecoder('utf-8', { fatal: true }).decode(u8); } catch { /* not UTF-8 */ }
  // Arabic Windows exports are usually windows-1256; fall back to 1252 for Latin text.
  let hi = 0; for (let i = 0; i < Math.min(u8.length, 4000); i++) if (u8[i] >= 0xC1 && u8[i] <= 0xED) hi++;
  try { return new TextDecoder(hi > 8 ? 'windows-1256' : 'windows-1252').decode(u8); } catch { return new TextDecoder('latin1').decode(u8); }
}

export function detectDelimiter(text) {
  const sample = text.slice(0, 5000).split(/\r?\n/).slice(0, 8);
  const cands = [',', ';', '\t', '|']; let best = ',', score = -1;
  for (const d of cands) {
    const counts = sample.filter(Boolean).map(l => { let n = 0, q = false; for (const ch of l) { if (ch === '"') q = !q; else if (ch === d && !q) n++; } return n; });
    if (!counts.length || counts[0] === 0) continue;
    const consistent = counts.every(n => n === counts[0]);
    const s = counts[0] * (consistent ? 10 : 1);
    if (s > score) { score = s; best = d; }
  }
  return best;
}

export function parseCsv(text, delimiter) {
  const d = delimiter || detectDelimiter(text);
  const rows = []; let row = [], field = '', i = 0, q = false; const n = text.length;
  while (i < n) {
    const ch = text[i];
    if (q) {
      if (ch === '"') { if (text[i + 1] === '"') { field += '"'; i += 2; continue; } q = false; i++; continue; }
      field += ch; i++; continue;
    }
    if (ch === '"' && field === '') { q = true; i++; continue; }
    if (ch === d) { row.push(field); field = ''; i++; continue; }
    if (ch === '\r') { i++; continue; }
    if (ch === '\n') { row.push(field); rows.push(row); row = []; field = ''; i++; continue; }
    field += ch; i++;
  }
  if (field !== '' || row.length) { row.push(field); rows.push(row); }
  const w = Math.min(MAXC, Math.max(0, ...rows.map(r => r.length)));
  for (const r of rows) if (r.length > w) r.length = w;
  return { rows, delimiter: d };
}

export function toCsv(doc, sheet, { delimiter = ',', formatted = true, bom = true } = {}) {
  const ex = sheet.extent(); if (ex.r < 0) return bom ? '﻿' : '';
  const out = [];
  const quote = s => (/["\n\r]/.test(s) || s.includes(delimiter) || /^\s|\s$/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s);
  for (let r = 0; r <= ex.r; r++) {
    const line = [];
    for (let c = 0; c <= ex.c; c++) {
      const cell = sheet.getCell(r, c);
      let s = '';
      if (cell && cell.v !== null && cell.v !== undefined) {
        const v = cell.v;
        if (formatted) s = doc.display(sheet, r, c, { maxLen: 40 }).text;
        else s = typeof v === 'boolean' ? (v ? 'TRUE' : 'FALSE') : typeof v === 'object' ? v.code : String(v);
      }
      line.push(quote(s));
    }
    out.push(line.join(delimiter));
  }
  return (bom ? '﻿' : '') + out.join('\r\n');
}
