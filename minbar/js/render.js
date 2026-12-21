// Drawing a slide as DOM. The same function makes the editing stage, the thumbnails, the presentation and the print pages,
// so what you edit is what you present. A slide is always laid out left to right in physical coordinates; the text inside
// it carries its own direction.
import { resolveColor, fontStack, SHAPES, shapePath, paraDir, hasText, PH_HINT, phHintKind, isText, tableCellFill, tableCellStyle, TABLE_INSETS } from './model.js';
import { renderChartData } from '../../sheets/js/chart-render.js';

const SVG = 'http://www.w3.org/2000/svg';
let seq = 0;
const px = v => Math.round(v * 100) / 100 + 'px';
const svgEl = (name, attrs = {}) => { const n = document.createElementNS(SVG, name); for (const k in attrs) n.setAttribute(k, attrs[k]); return n; };

export const colorOf = (deck, c) => resolveColor(c, deck.colors);
export function fontOf(deck, f) {
  if (!f || f === '@body') return fontStack(deck.body);
  if (f === '@head') return fontStack(deck.head);
  return fontStack(f);
}
export function bgCss(slide, deck) {
  const b = slide.bg;
  if (b && b.g) return `linear-gradient(${b.g[2]}deg, ${colorOf(deck, b.g[0])}, ${colorOf(deck, b.g[1])})`;
  if (b && b.c) return colorOf(deck, b.c);
  return deck.colors.bg;
}

// ---- list markers ----------------------------------------------------------------------------------------------------------------
const ARABIC_LETTERS = 'أبجدهوزحطيكلمنسعفصقرشتثخذضظغ';
const roman = n => { let s = ''; for (const [v, r] of [[1000, 'm'], [900, 'cm'], [500, 'd'], [400, 'cd'], [100, 'c'], [90, 'xc'], [50, 'l'], [40, 'xl'], [10, 'x'], [9, 'ix'], [5, 'v'], [4, 'iv'], [1, 'i']]) while (n >= v) { s += r; n -= v; } return s; };
export function markerFor(bu, n, rtl) {
  switch (bu) {
    case 'dot': return '•';
    case 'dash': return '–';
    case 'num': return (rtl ? n.toLocaleString('ar-EG') : String(n)) + '.';
    case 'anum': return n.toLocaleString('ar-EG') + '.';
    case 'alpha': return (rtl ? ARABIC_LETTERS[(n - 1) % ARABIC_LETTERS.length] : String.fromCharCode(97 + ((n - 1) % 26))) + '.';
    case 'roman': return roman(n) + '.';
    default: return '';
  }
}
// Set each list paragraph's marker. Numbers count up through the paragraphs of one list and restart after a break.
export function renumber(container, deckDir) {
  const counts = [];
  for (const p of container.children) {
    if (p.localName !== 'p') continue;
    const bu = p.getAttribute('data-bu');
    const lv = +p.getAttribute('data-lv') || 0;
    if (!bu) { counts.length = 0; p.removeAttribute('data-m'); continue; }
    counts.length = lv + 1;
    counts[lv] = (counts[lv] || 0) + 1;
    for (let i = 0; i < lv; i++) if (counts[i] == null) counts[i] = 1;
    const d = p.getAttribute('dir');
    const rtl = d === 'rtl' || (d !== 'ltr' && (/^[^A-Za-z\u0590-\u08FF]*[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/.test(p.textContent) || (!/[A-Za-z\u0590-\u08FF]/.test(p.textContent) && deckDir === 'rtl')));
    p.setAttribute('data-m', markerFor(bu, counts[lv], rtl));
  }
}

// ---- paragraphs --------------------------------------------------------------------------------------------------------------------
const fitPx = v => `calc(${Math.round(v * 100) / 100}px * var(--fit, 1))`;
export function runEl(r, tx, deck, tag = 'span') {
  const n = document.createElement(r.a ? 'a' : tag);
  if (r.a) { n.setAttribute('href', r.a); n.setAttribute('target', '_blank'); n.setAttribute('rel', 'noopener noreferrer'); }
  const st = n.style;
  if (r.b != null) st.fontWeight = r.b ? '700' : '400';
  if (r.i != null) st.fontStyle = r.i ? 'italic' : 'normal';
  const dec = [r.u ? 'underline' : '', r.s ? 'line-through' : ''].filter(Boolean).join(' ');
  if (dec) st.textDecoration = dec;
  if (r.c) st.color = colorOf(deck, r.c);
  if (r.h) st.backgroundColor = colorOf(deck, r.h);
  if (r.z) st.fontSize = fitPx(r.z);
  if (r.f) st.fontFamily = fontOf(deck, r.f);
  n.textContent = r.t;
  return n;
}
export function paraEl(p, tx, deck) {
  const n = document.createElement('p');
  n.setAttribute('dir', p.dir === 'rtl' || p.dir === 'ltr' ? p.dir : 'auto');
  const st = n.style;
  st.textAlign = p.al === 'just' ? 'justify' : (p.al || 'start');
  if (p.ls) st.lineHeight = String(Math.round(p.ls * 1.2 * 1000) / 1000);
  if (p.sb) st.marginTop = fitPx(p.sb);
  if (p.sa) st.marginBottom = fitPx(p.sa);
  if (p.bu) { n.setAttribute('data-bu', p.bu); n.setAttribute('data-lv', String(p.lv || 0)); }
  else if (p.lv) { n.setAttribute('data-lv', String(p.lv)); st.paddingInlineStart = (p.lv * 28) + 'px'; }
  if (!p.r.length) n.append(document.createElement('br'));
  for (const r of p.r) n.append(runEl(r, tx, deck));
  return n;
}
// The text of an object as a block of paragraphs, with the object's own defaults on the container.
export function textBlock(tx, deck) {
  const d = document.createElement('div');
  d.className = 'txi';
  const st = d.style;
  st.fontSize = fitPx(tx.z);
  st.color = colorOf(deck, tx.c);
  st.fontFamily = fontOf(deck, tx.f);
  st.fontWeight = tx.b ? '700' : '400';
  if (tx.i) st.fontStyle = 'italic';
  for (const p of tx.p) d.append(paraEl(p, tx, deck));
  renumber(d, deck.dir);
  return d;
}

// ---- objects -----------------------------------------------------------------------------------------------------------------------
function frame(o, deck) {
  const d = document.createElement('div');
  d.className = 'ob ob-' + o.k;
  d.dataset.id = o.id;
  if (o.ph) d.dataset.ph = o.ph;
  const st = d.style;
  st.left = px(o.x); st.top = px(o.y); st.width = px(o.w); st.height = px(o.h);
  if (o.rot) st.transform = `rotate(${o.rot}deg)`;
  if (o.op != null) st.opacity = String(o.op);
  if (o.shd) st.filter = 'drop-shadow(0 3px 6px rgba(0,0,0,.28))';
  if (o.alt) d.setAttribute('aria-label', o.alt);
  void deck;
  return d;
}
const dashOf = (ln, w) => (ln.d === 'dash' ? `${Math.max(4, ln.w * 3)} ${Math.max(3, ln.w * 2)}` : ln.d === 'dot' ? `${Math.max(1, ln.w)} ${Math.max(2, ln.w * 1.6)}` : '');
function shapeSvg(o, deck) {
  const svg = svgEl('svg', { class: 'sv', width: o.w, height: o.h, viewBox: `0 0 ${o.w} ${o.h}`, 'aria-hidden': 'true' });
  svg.setAttribute('preserveAspectRatio', 'none');
  const id = o.k === 'shape' ? o.shape : 'rect';
  const path = svgEl('path', { d: shapePath(id, o.w, o.h, o.adj) });
  if (SHAPES[id] && SHAPES[id].evenodd) path.setAttribute('fill-rule', 'evenodd');
  path.setAttribute('fill', o.fill ? colorOf(deck, o.fill) : 'none');
  if (o.gradient) {
    const { angle, stops } = o.gradient;
    const radians = angle * Math.PI / 180;
    const dx = Math.cos(radians), dy = Math.sin(radians);
    const reach = (Math.abs(o.w * dx) + Math.abs(o.h * dy)) / 2;
    const id = 'grad' + (seq++);
    const gradient = svgEl('linearGradient', {
      id, gradientUnits: 'userSpaceOnUse',
      x1: o.w / 2 - dx * reach, y1: o.h / 2 - dy * reach,
      x2: o.w / 2 + dx * reach, y2: o.h / 2 + dy * reach,
    });
    for (const stop of stops) gradient.append(svgEl('stop', { offset: stop.p, 'stop-color': colorOf(deck, stop.c), 'stop-opacity': stop.a }));
    const defs = svgEl('defs'); defs.append(gradient); svg.append(defs);
    path.setAttribute('fill', 'url(#' + id + ')');
  } else if (o.fa != null) path.setAttribute('fill-opacity', o.fa);
  if (o.fx || o.fy) path.setAttribute('transform', `translate(${o.fx ? o.w : 0} ${o.fy ? o.h : 0}) scale(${o.fx ? -1 : 1} ${o.fy ? -1 : 1})`);
  if (o.ln) {
    path.setAttribute('stroke', colorOf(deck, o.ln.c));
    path.setAttribute('stroke-width', String(o.ln.w));
    path.setAttribute('stroke-linejoin', 'round');
    const da = dashOf(o.ln, o.w); if (da) path.setAttribute('stroke-dasharray', da);
  }
  svg.append(path);
  return svg;
}
function textLayer(o, deck, ctx) {
  const tx = document.createElement('div');
  tx.className = 'tx';
  const st = tx.style;
  const [l, t, r, b] = o.tx.ins;
  st.padding = `${t}px ${r}px ${b}px ${l}px`;
  st.justifyContent = o.tx.va === 'm' ? 'center' : o.tx.va === 'b' ? 'flex-end' : 'flex-start';
  const block = textBlock(o.tx, deck);
  tx.append(block);
  const empty = !hasText(o.tx);
  if (o.tx.fit && !(ctx && ctx.editing === o.id)) tx.setAttribute('data-fit', '1');
  if (empty && ctx && ctx.mode === 'edit' && o.ph && !(ctx.editing === o.id)) {
    const [en, ar] = PH_HINT[phHintKind(o.ph)];
    const p = block.firstElementChild;
    if (p && !p.textContent) {
      p.replaceChildren();
      const h = document.createElement('span');
      h.className = 'hint';
      h.textContent = ctx.lang === 'ar' ? ar : en;
      h.setAttribute('aria-hidden', 'true');
      p.append(h);
    }
  }
  return tx;
}
function drawText(o, deck, ctx) {
  const d = frame(o, deck);
  if (o.fill || o.ln) d.append(shapeSvg(o, deck));
  const empty = !hasText(o.tx);
  if (empty) d.setAttribute('data-empty', '1');
  d.append(textLayer(o, deck, ctx));
  return d;
}
function drawShape(o, deck, ctx) {
  const d = frame(o, deck);
  if (o.ph === 'pic' && ctx.mode !== 'edit') { d.hidden = true; return d; }
  d.append(shapeSvg(o, deck));
  if (o.ph === 'pic') {
    const icon = document.createElement('div');
    icon.className = 'pic-hint'; icon.setAttribute('aria-hidden', 'true');
    icon.innerHTML = '<svg viewBox="0 0 48 48" width="48" height="48" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="9" width="36" height="30" rx="4"/><circle cx="17" cy="20" r="3.5"/><path d="M6 34l10-9 8 7 7-6 11 9"/></svg>';
    const [en, ar] = PH_HINT.pic; const tx = document.createElement('span'); tx.textContent = ctx.lang === 'ar' ? ar : en; icon.append(tx);
    d.append(icon);
    return d;
  }
  if (isText(o)) { if (!hasText(o.tx)) d.setAttribute('data-empty', '1'); d.append(textLayer(o, deck, ctx)); }
  return d;
}
function drawImage(o, deck, ctx) {
  const d = frame(o, deck);
  const url = ctx.images ? ctx.images.url(o.img) : '';
  d.style.borderRadius = o.mask === 'ellipse' ? '50%' : o.mask === 'round' ? Math.min(o.w, o.h) * 0.1 + 'px' : '';
  if (o.ln) d.style.boxShadow = `inset 0 0 0 ${o.ln.w}px ${colorOf(deck, o.ln.c)}`;
  if (!url) { d.classList.add('missing'); const m = document.createElement('div'); m.className = 'pic-hint'; m.textContent = '▨'; d.append(m); return d; }
  const img = document.createElement('img');
  img.src = url; img.alt = o.alt || ''; img.draggable = false;
  const c = o.crop;
  if (c) {
    const kw = 1 - c.l - c.r, kh = 1 - c.t - c.b;
    Object.assign(img.style, { position: 'absolute', width: 100 / kw + '%', height: 100 / kh + '%', left: -c.l / kw * 100 + '%', top: -c.t / kh * 100 + '%', maxWidth: 'none' });
  }
  if (o.fx || o.fy) {
    // Reflect the cropped region about the frame, not the full image's centre.
    if (c) {
      const kw = 1 - c.l - c.r, kh = 1 - c.t - c.b;
      if (o.fx) img.style.left = -c.r / kw * 100 + '%';
      if (o.fy) img.style.top = -c.b / kh * 100 + '%';
    }
    img.style.transform = `scale(${o.fx ? -1 : 1},${o.fy ? -1 : 1})`;
  }
  d.append(img);
  return d;
}
function drawLine(o, deck) {
  const d = frame(o, deck);
  const w = Math.max(o.w, 0.01), h = Math.max(o.h, 0.01);
  const svg = svgEl('svg', { class: 'sv', width: w, height: h, viewBox: `0 0 ${w} ${h}`, 'aria-hidden': 'true' });
  svg.style.overflow = 'visible';
  const color = colorOf(deck, o.ln.c), sw = o.ln.w;
  const id = 'mk' + (seq++);
  const defs = svgEl('defs');
  const marker = (name, kind) => {
    const m = svgEl('marker', { id: id + name, orient: 'auto-start-reverse', markerUnits: 'strokeWidth', markerWidth: kind === 'dot' ? 3 : 4, markerHeight: kind === 'dot' ? 3 : 4, refX: kind === 'dot' ? 1.5 : 3.2, refY: kind === 'dot' ? 1.5 : 2 });
    m.append(kind === 'dot' ? svgEl('circle', { cx: 1.5, cy: 1.5, r: 1.4, fill: color }) : svgEl('path', { d: 'M0 0L4 2L0 4Z', fill: color }));
    defs.append(m);
  };
  const x1 = o.fx ? w : 0, x2 = o.fx ? 0 : w, y1 = o.fy ? h : 0, y2 = o.fy ? 0 : h;
  const line = svgEl('line', { x1, y1, x2, y2, stroke: color, 'stroke-width': sw, 'stroke-linecap': 'round' });
  const da = dashOf(o.ln, w); if (da) line.setAttribute('stroke-dasharray', da);
  if (o.hd !== 'none') { marker('s', o.hd); line.setAttribute('marker-start', `url(#${id}s)`); }
  if (o.tl !== 'none') { marker('e', o.tl); line.setAttribute('marker-end', `url(#${id}e)`); }
  const hit = svgEl('line', { x1, y1, x2, y2, stroke: 'transparent', 'stroke-width': Math.max(14, sw + 8), class: 'hit' });
  svg.append(defs, line, hit);
  d.append(svg);
  return d;
}
function drawTable(o, deck, ctx) {
  const d = frame(o, deck);
  const tb = document.createElement('table');
  tb.className = 'tbl';
  const cg = document.createElement('colgroup');
  for (const w of o.cw) { const c = document.createElement('col'); c.style.width = px(w); cg.append(c); }
  tb.append(cg);
  const line = colorOf(deck, '@line');
  o.rows.forEach((row, ri) => {
    const tr = document.createElement('tr');
    tr.style.height = px(o.rh[ri]);
    row.forEach((cell, ci) => {
      if (cell.merged) return;
      const td = document.createElement('td');
      td.dataset.r = ri; td.dataset.c = ci;
      if (cell.cs > 1) td.colSpan = cell.cs;
      if (cell.rs > 1) td.rowSpan = cell.rs;
      const fill = tableCellFill(o, cell, ri);
      const bg = fill && colorOf(deck, fill);
      if (bg) td.style.background = bg;
      td.style.borderColor = line;
      td.style.verticalAlign = cell.va === 'm' ? 'middle' : cell.va === 'b' ? 'bottom' : 'top';
      const block = textBlock({ ...tableCellStyle(o, cell, ri), p: cell.p }, deck);
      const [l, t, r, b] = cell.ins || TABLE_INSETS;
      block.style.padding = `${t}px ${r}px ${b}px ${l}px`;
      if (cell.al) for (const p of block.children) if (!p.style.textAlign || p.style.textAlign === 'start') p.style.textAlign = cell.al === 'just' ? 'justify' : cell.al;
      td.append(block);
      tr.append(td);
    });
    tb.append(tr);
  });
  d.append(tb);
  void ctx;
  return d;
}
function drawChart(o, deck) {
  const d = frame(o, deck), chart = o.chart;
  const series = chart.series.map(s => ({
    name: s.name, vals: s.values, cats: chart.categories, color: colorOf(deck, s.color),
  }));
  const w = Math.max(280, o.w), h = Math.max(200, o.h);
  const rendering = { ...chart, pointColors: chart.pointColors?.map(c => colorOf(deck, c)) };
  d.innerHTML = renderChartData(rendering, series, w, h, {
    C: { text: '#20242A', muted: '#58616D', grid: '#E1E5EA', bg: '#FFFFFF' },
    forceLegend: true,
  });
  const svg = d.firstElementChild;
  svg.style.width = '100%'; svg.style.height = '100%';
  if (!chart.title) svg.setAttribute('aria-label', document.documentElement.lang === 'ar' ? 'مخطط' : 'Chart');
  return d;
}
export function objEl(o, deck, ctx) {
  switch (o.k) {
    case 'text': return drawText(o, deck, ctx);
    case 'shape': return drawShape(o, deck, ctx);
    case 'image': return drawImage(o, deck, ctx);
    case 'line': return drawLine(o, deck);
    case 'table': return drawTable(o, deck, ctx);
    case 'chart': return drawChart(o, deck);
    default: return document.createElement('div');
  }
}

// ---- the slide ---------------------------------------------------------------------------------------------------------------------
function deco(deck) {
  const [W, H] = deck.size, rtl = deck.dir === 'rtl', c = deck.colors.accent;
  const mk = (x, y, w, h, bg) => { const d = document.createElement('div'); d.className = 'deco'; Object.assign(d.style, { left: px(x), top: px(y), width: px(w), height: px(h), background: bg }); return d; };
  switch (deck.deco) {
    case 'side': return [mk(rtl ? W - 16 : 0, 0, 16, H, c)];
    case 'top': return [mk(0, 0, W, 12, c)];
    case 'band': return [mk(0, H - 14, W, 14, c)];
    default: return [];
  }
}
function footer(deck, index, total) {
  const f = deck.footer;
  if (!f || (!f.num && !f.text) || (index === 0 && !f.first)) return [];
  const [W, H] = deck.size, rtl = deck.dir === 'rtl', m = Math.round(W * 0.0667);
  const out = [];
  const box = (cls, x, w, text, align) => { const d = document.createElement('div'); d.className = 'ft ' + cls; Object.assign(d.style, { left: px(x), top: px(H - 38), width: px(w), height: '24px', color: colorOf(deck, '@muted'), fontFamily: fontOf(deck, '@body'), textAlign: align }); d.setAttribute('dir', 'auto'); d.textContent = text; return d; };
  if (f.text) out.push(box('ft-text', rtl ? W - m - 520 : m, 520, f.text, 'start'));
  if (f.num) out.push(box('ft-num', rtl ? m : W - m - 120, 120, (rtl ? (index + 1).toLocaleString('ar-EG') : String(index + 1)), 'end'));
  void total;
  return out;
}
// ctx: { images, mode: 'edit' | 'thumb' | 'view' | 'print', editing: object id, index, total, lang }
export function renderSlide(slide, deck, ctx = {}) {
  const [W, H] = deck.size;
  const root = document.createElement('div');
  root.className = 'slide' + (ctx.mode ? ' ' + ctx.mode : '');
  root.dataset.dir = deck.dir;
  const st = root.style;
  st.width = px(W); st.height = px(H);
  st.background = bgCss(slide, deck);
  st.color = deck.colors.ink;
  st.fontFamily = fontOf(deck, '@body');
  for (const d of deco(deck)) root.append(d);
  for (const o of slide.objs) root.append(objEl(o, deck, ctx));
  for (const f of footer(deck, ctx.index || 0, ctx.total || 1)) root.append(f);
  return root;
}
// Shrink the text of objects that ask for it until it fits its box. Call after the slide is in the document.
export function fitAll(root) {
  for (const tx of root.querySelectorAll('.tx[data-fit]')) fitOne(tx);
}
export function fitOne(tx) {
  const inner = tx.firstElementChild;
  if (!inner) return;
  const cs = getComputedStyle(tx);
  const room = tx.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
  tx.style.setProperty('--fit', '1');
  if (room <= 0 || inner.offsetHeight <= room + 0.5) return;
  let lo = 0.3, hi = 1;
  for (let i = 0; i < 8; i++) {
    const mid = (lo + hi) / 2;
    tx.style.setProperty('--fit', String(mid));
    if (inner.offsetHeight <= room + 0.5) lo = mid; else hi = mid;
  }
  tx.style.setProperty('--fit', String(lo));
}
// Parse the paragraphs a contenteditable block holds back into the model. Styles are read from the browser's own computed
// values, so whatever markup the editing commands left (b, i, font, spans with styles) all reduce to the same runs.
export function readParas(container, tx, deck, readStyle) {
  const out = [];
  for (const p of container.children) {
    if (p.localName !== 'p' && p.localName !== 'div') continue;
    const para = { r: [] };
    const d = p.getAttribute('dir');
    if (d === 'rtl' || d === 'ltr') para.dir = d;
    const al = p.style.textAlign;
    if (al === 'center' || al === 'end' || al === 'justify') para.al = al === 'justify' ? 'just' : al; else if (al === 'left' || al === 'right') {
      const rtl = (para.dir || paraDir({ r: [{ t: p.textContent }] }, deck.dir)) === 'rtl';
      para.al = (al === 'right') === rtl ? undefined : 'end';
      if (!para.al) delete para.al;
    }
    const bu = p.getAttribute('data-bu'); if (bu) para.bu = bu;
    const lv = +p.getAttribute('data-lv') || 0; if (lv) para.lv = lv;
    const ls = parseFloat(p.style.lineHeight) / 1.2; if (ls > 0.3 && ls < 7) para.ls = Math.round(ls * 100) / 100;
    const mt = parseFloat(p.style.marginTop), mb = parseFloat(p.style.marginBottom);
    const unfit = s => { const m = /calc\(([\d.]+)px/.exec(s); return m ? +m[1] : parseFloat(s); };
    const sb = unfit(p.style.marginTop || ''), sa = unfit(p.style.marginBottom || '');
    void mt; void mb;
    if (sb > 0) para.sb = sb; if (sa > 0) para.sa = sa;
    const walk = node => {
      for (const n of node.childNodes) {
        if (n.nodeType === 3) {
          if (!n.nodeValue) continue;
          const st = readStyle(n.parentElement);
          pushRun(para.r, n.nodeValue.replace(/\u200B/g, ''), st);
        } else if (n.nodeType === 1) {
          if (n.localName === 'br') { if (n.nextSibling || n.previousSibling) { if (!(n.parentElement === p && !n.nextSibling && !n.previousSibling)) pushRun(para.r, '\n', readStyle(n.parentElement)); } continue; }
          if (n.classList && n.classList.contains('hint')) continue;
          walk(n);
        }
      }
    };
    walk(p);
    // a trailing placeholder break after text is not a line break
    const last = para.r[para.r.length - 1];
    if (last && /\n$/.test(last.t) && p.lastChild && p.lastChild.localName === 'br') { last.t = last.t.slice(0, -1); if (!last.t) para.r.pop(); }
    out.push(para);
  }
  return out.length ? out : [{ r: [] }];
}
function pushRun(runs, t, st) {
  if (!t) return;
  const prev = runs[runs.length - 1];
  const same = prev && ['b', 'i', 'u', 's', 'c', 'h', 'z', 'f', 'a'].every(k => (prev[k] ?? null) === (st[k] ?? null));
  if (same) prev.t += t; else runs.push({ t, ...st });
}
