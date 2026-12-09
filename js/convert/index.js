// Open other kinds of files as editable pages. Everything runs in the browser.
//   Word (.docx), PowerPoint (.pptx), Excel (.xlsx), CSV, plain text and Markdown, pictures.
// The result is { pages: [{ w, h, objs }], assets: [{ bytes, mime, w, h }], name }; the caller turns that
// into a document, so converted files are edited and saved like any other.

import { Assets, toPicture, flowParagraphs, placePara, splitText, shapeRect, pictureObj, resolveFont } from './core.js';
import { detectDir } from '../fonts.js';

const ext = name => (/\.([a-z0-9]+)$/i.exec(name) || [, ''])[1].toLowerCase();

export const OFFICE = ['docx', 'dotx', 'pptx', 'xlsx', 'csv', 'tsv', 'txt', 'md', 'markdown', 'text', 'log', 'png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'svg', 'avif'];
export const LEGACY = ['doc', 'ppt', 'xls', 'rtf', 'odt', 'odp', 'ods', 'pages', 'key', 'numbers', 'docm', 'pptm', 'xlsm'];
export const kindOf = file => {
  const e = ext(file.name);
  if (e === 'pdf' || file.type === 'application/pdf') return 'pdf';
  if (['docx', 'dotx'].includes(e)) return 'docx';
  if (e === 'pptx') return 'pptx';
  if (e === 'xlsx') return 'xlsx';
  if (['csv', 'tsv'].includes(e)) return 'csv';
  if (['txt', 'md', 'markdown', 'text', 'log'].includes(e)) return 'text';
  if (file.type.startsWith('image/') || ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'svg', 'avif'].includes(e)) return 'image';
  if (LEGACY.includes(e)) return 'legacy';
  return null;
};
export const baseName = name => name.replace(/\.[^.]+$/, '');

export async function convertFile(file, { onProgress } = {}) {
  const kind = kindOf(file);
  let out;
  if (kind === 'docx' || kind === 'pptx' || kind === 'xlsx') {
    const zip = await window.JSZip.loadAsync(await file.arrayBuffer());
    if (kind === 'docx') out = await (await import('./docx.js')).convertDocx(zip, { onProgress });
    else if (kind === 'pptx') out = await (await import('./pptx.js')).convertPptx(zip, { onProgress });
    else out = await (await import('./xlsx.js')).convertXlsx(zip);
  } else if (kind === 'csv') {
    const x = await import('./xlsx.js');
    out = await x.convertTable(x.parseDelimited(await file.text()));
  } else if (kind === 'text') out = await convertText(await file.text(), ext(file.name));
  else if (kind === 'image') out = await convertImage(file);
  else throw new Error('unsupported');
  out.name = baseName(file.name) + '.pdf';
  return out;
}

// ---- Pictures: one page that fits the picture ----------------------------------------------------

async function convertImage(file) {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const pic = await toPicture(bytes);
  if (!pic) throw new Error('image');
  const w = 595.28, h = Math.max(120, Math.round(w * pic.h / pic.w * 100) / 100);
  return { pages: [{ w, h, objs: [pictureObj('@0', 0, 0, w, h)] }], assets: [pic], warnings: {} };
}

// ---- Plain text and Markdown ---------------------------------------------------------------------

async function convertText(text, extension) {
  const md = extension === 'md' || extension === 'markdown';
  const W = 595.28, H = 841.89, M = 56;
  const lines = text.replace(/\r\n?/g, '\n').split('\n');
  const paras = [];
  let buf = [];
  const flush = () => { if (buf.length) { paras.push({ text: buf.join(md ? ' ' : '\n') }); buf = []; } };
  for (const ln of lines) {
    if (md && /^#{1,6}\s/.test(ln)) { flush(); const lvl = /^#+/.exec(ln)[0].length; paras.push({ text: ln.replace(/^#+\s*/, ''), heading: lvl }); continue; }
    if (md && /^\s*([-*+]|\d+\.)\s+/.test(ln)) { flush(); paras.push({ text: ln.replace(/^\s*([-*+]|\d+\.)\s+/, ''), bullet: true }); continue; }
    if (!ln.trim()) { flush(); continue; }
    buf.push(md ? ln.trim() : ln);
  }
  flush();
  const pages = [{ w: W, h: H, objs: [] }];
  let y = M;
  const pushPara = async p => {
    const rtl = detectDir(p.text, 'ltr') === 'rtl';
    const size = p.heading ? [0, 24, 20, 17, 15, 13, 12][p.heading] : 12;
    const para = { text: p.text.replace(/^\n+|\n+$/g, ''), size, bold: !!p.heading, dir: rtl ? 'rtl' : 'ltr', align: rtl ? 'right' : 'left', lineMul: rtl ? 1.45 : 1.4, before: p.heading ? 8 : 0, after: p.heading ? 6 : 8, indL: p.bullet && !rtl ? 18 : 0, indR: p.bullet && rtl ? 18 : 0, bullet: p.bullet ? { text: '•', at: 14 } : null, fontName: '' };
    const r = await placePara(para, M, y, W - 2 * M);
    if (r.empty) { y = r.bottom; if (y > H - M) { pages.push({ w: W, h: H, objs: [] }); y = M; } return; }
    let cur = r.main, marks = r.objs.filter(o => o !== r.main), top = r.top;
    for (let g = 0; g < 200; g++) {
      const fit = H - M - top;
      const [a, b] = cur.h <= fit + 0.5 ? [cur, null] : await splitText(cur, fit);
      if (a) {
        a.y = top; marks.forEach(m => { m.y = top; });
        pages[pages.length - 1].objs.push(a, ...marks); marks = [];
        y = top + a.h + para.after;
        if (!b) return;
        cur = b; pages.push({ w: W, h: H, objs: [] }); top = M; cur.y = M;
      } else { pages.push({ w: W, h: H, objs: [] }); top = M; cur.y = M; }
    }
  };
  for (const p of paras) await pushPara(p);
  return { pages, assets: [], warnings: {} };
}
