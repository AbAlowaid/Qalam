// Draws a chart as SVG from its definition and the live cells it points at.
import { parseRange, RangeRef } from './engine/values.js';
import { formatValue } from './engine/numfmt.js';
import { compile } from './engine/parser.js';
import { seriesColor } from './engine/xlsx-charts.js';
import { esc } from './util.js';
import { isAr, sheetIsDark } from './i18n.js';
import { worldIfLoaded, loadWorld, matchCountry } from './geo/match.js';

export function resolveRef(app, ref, homeSheet) {
  if (!ref) return null; const s = String(ref).replace(/^=/, ''); const m = /^(?:('(?:[^']|'')+'|[^!]+)!)?(.+)$/.exec(s); if (!m) return null;
  const nm = m[1] ? (m[1][0] === "'" ? m[1].slice(1, -1).replace(/''/g, "'") : m[1]) : homeSheet.name; const sheet = app.wb.sheetByName(nm); if (!sheet) return null;
  const g = parseRange(m[2].replace(/\$/g, '')); if (!g) return null; return new RangeRef(sheet, g.r1, g.c1, g.r2, g.c2);
}
function valuesOf(app, ref, home, text) {
  const rg = resolveRef(app, ref, home); if (!rg) return [];
  const g = app.doc.calc.clamp(rg);
  if (!g) return [];
  const out = [];
  for (let r = g.r1; r <= g.r2; r++) for (let c = g.c1; c <= g.c2; c++) { const v = app.doc.calc.cellValue(g.sheet, r, c); out.push(text ? (v === null ? '' : app.doc.display(g.sheet, r, c, { maxLen: 20 }).text) : (typeof v === 'number' ? v : (v === null || v === '' ? null : Number(v)))); }
  return out.map(x => (typeof x === 'number' && Number.isNaN(x) ? null : x));
}
const nice = (min, max, n = 5) => {
  if (max - min < 1e-300) { max = min + Math.max(1, Math.abs(min) * 0.05); } const span = max - min; const step0 = span / n; const pow = Math.pow(10, Math.floor(Math.log10(step0))); const err = step0 / pow;
  const step = (err >= 7.5 ? 10 : err >= 3.5 ? 5 : err >= 1.5 ? 2 : 1) * pow; const lo = Math.floor(min / step) * step, hi = Math.ceil(max / step) * step; const ticks = []; for (let i = 0; i < 50 && lo + i * step <= hi + step * 1e-6; i++) ticks.push(+(lo + i * step).toPrecision(13)); return { lo, hi, ticks };
};
const fmtN = (v, nf) => formatValue(v, nf || (Math.abs(v) >= 1000 ? '#,##0.##' : 'General'), { maxLen: 9 }).text;

export function buildChartData(app, ch, home) {
  const series = (ch.series || []).map((s, i) => {
    const vals = valuesOf(app, s.vals, home, false); const cats = s.cats ? valuesOf(app, s.cats, home, true) : vals.map((_, k) => String(k + 1));
    let name = s.name || ''; if (/[!$]/.test(name) || /^[A-Za-z]+\d+$/.test(name)) { const rg = resolveRef(app, name, home); if (rg) name = app.doc.display(rg.sheet, rg.r1, rg.c1).text; }
    const rg = resolveRef(app, s.vals, home); const nf = rg ? app.wb.styles.get(rg.sheet.styleAt(rg.r1, rg.c1)).nf : null;
    return { name: name || (isAr() ? 'سلسلة ' : 'Series ') + (i + 1), vals, cats, color: seriesColor(s.color, i), nf };
  });
  return series;
}

// ---- Map chart: countries shaded by the first series, matched by name or ISO code ----
let gradientCount = 0;
const hexRgb = hex => { const m = /^#?([0-9a-f]{6})$/i.exec(String(hex || '')); const n = m ? parseInt(m[1], 16) : 0x1b7a53; return [n >> 16 & 255, n >> 8 & 255, n & 255]; };
const mixHex = (a, b, t) => { const x = hexRgb(a), y = hexRgb(b); return '#' + x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, '0')).join(''); };
function mapBody(ch, s, w, h, pad, C, dark) {
  const world = worldIfLoaded();
  const msg = text => `<text x="${w / 2}" y="${h / 2}" text-anchor="middle" font-size="13" fill="${C.muted}">${esc(text)}</text>`;
  if (!world) { loadWorld(); return msg(isAr() ? 'جارٍ تحميل الخريطة…' : 'Loading map…'); }
  const values = new Map(); const skipped = [];
  s.cats.forEach((name, i) => {
    const v = s.vals[i]; if (typeof v !== 'number' || !Number.isFinite(v)) return;
    const rec = matchCountry(name);
    if (rec) values.set(rec, (values.get(rec) || 0) + v); else if (String(name).trim()) skipped.push(String(name).trim());
  });
  if (!values.size) return msg(isAr() ? 'لا توجد أسماء دول معروفة في هذا النطاق' : 'No country names found in this range');
  const nums = [...values.values()]; const lo = Math.min(...nums), hi = Math.max(...nums);
  const base = s.color; const floor = mixHex(base, C.bg, dark ? 0.55 : 0.6); const empty = dark ? '#22343B' : '#ECE8DD';
  const barH = 8, legendH = 34, noteH = skipped.length ? 16 : 0;
  const availW = Math.max(40, w - pad.l - pad.r), availH = Math.max(40, h - pad.t - pad.b - legendH - noteH);
  const k = Math.min(availW / world.w, availH / world.h); const ox = pad.l + (availW - world.w * k) / 2, oy = pad.t + (availH - world.h * k) / 2;
  const ar = isAr();
  let paths = '';
  for (const rec of world.countries) {
    const v = values.get(rec); const name = ar && rec[3] ? rec[3] : rec[2];
    const fill = v === undefined ? empty : mixHex(floor, base, hi === lo ? 1 : (v - lo) / (hi - lo));
    paths += `<path d="${rec[4]}" fill="${fill}" stroke="${C.bg}" stroke-width="0.6" vector-effect="non-scaling-stroke" fill-rule="evenodd">${v === undefined ? '' : `<title>${esc(name)}: ${fmtN(v, s.nf)}</title>`}</path>`;
  }
  const gid = 'cmap' + (++gradientCount); const lw = Math.min(220, availW * 0.7), lx = (w - lw) / 2, ly = h - pad.b - noteH - legendH + 14;
  const legend = `<defs><linearGradient id="${gid}"><stop offset="0" stop-color="${floor}"/><stop offset="1" stop-color="${base}"/></linearGradient></defs>`
    + `<rect x="${lx}" y="${ly}" width="${lw}" height="${barH}" rx="4" fill="url(#${gid})"/>`
    + `<text x="${lx}" y="${ly + barH + 13}" font-size="11" fill="${C.muted}" direction="ltr">${esc(fmtN(lo, s.nf))}</text>`
    + `<text x="${lx + lw}" y="${ly + barH + 13}" font-size="11" text-anchor="end" fill="${C.muted}" direction="ltr">${esc(fmtN(hi, s.nf))}</text>`;
  const note = skipped.length ? `<text x="${w / 2}" y="${h - pad.b + 2}" text-anchor="middle" font-size="11" fill="${C.muted}">${esc(ar ? `أسماء غير ظاهرة على الخريطة: ${skipped.length}` : `${skipped.length} name${skipped.length === 1 ? '' : 's'} not shown on the map`)}</text>` : '';
  return `<g transform="translate(${ox} ${oy}) scale(${k})" role="img">${paths}</g>${legend}${note}`;
}

export function renderChart(app, ch, w, h, home, { animate = false } = {}) {
  const dark = sheetIsDark();
  const C = { text: dark ? '#ECE7DA' : '#17262E', muted: dark ? '#9DB0B5' : '#5B6970', grid: dark ? '#2F4249' : '#E3DFD4', bg: dark ? '#142026' : '#FFFFFF' };
  // Avoid allocating a huge SVG for a whole column or an imported oversized range.
  let points = 0;
  for (const s of ch.series || []) {
    for (const ref of [s.vals, s.cats]) {
      const range = resolveRef(app, ref, home);
      const g = range && app.doc.calc.clamp(range);
      if (g) points += g.rows * g.cols;
    }
  }
  if (points > 50000) {
    const msg = isAr() ? 'حدّد نطاقاً أصغر لعرض الرسم' : 'Choose a smaller chart range';
    return `<svg data-range-limit="true" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 160"><text x="160" y="80" text-anchor="middle" fill="${C.muted}">${msg}</text></svg>`;
  }
  return renderChartData(ch, buildChartData(app, ch, home), w, h, { C, rtl: home.rtl, dark, animate });
}

// Shared drawing routine. Callers using in-memory data supply already validated
// numbers, string labels and hex colours, without depending on workbook cells.
export function renderChartData(ch, series, w, h, { C, rtl = false, dark = false, animate = false, forceLegend = false } = {}) {
  const type = ch.type || 'column';
  const font = 'Warraq UI, system-ui, sans-serif';
  const pad = { t: ch.title ? 44 : 16, r: 16, b: 14, l: 12 };
  const legendPos = ch.legend === undefined ? 'bottom' : ch.legend; const showLegend = type !== 'map' && legendPos !== 'none' && (forceLegend || series.length > 1 || type === 'pie' || type === 'donut');
  const cats = (series[0] && series[0].cats) || [];
  const pointColor = i => seriesColor(ch.pointColors?.[i], i);
  const legendItems = type === 'pie' || type === 'donut' ? cats.map((c, i) => ({ name: c, color: pointColor(i) })) : series.map(s => ({ name: s.name, color: s.color }));
  let legendSvg = '';
  if (showLegend) {
    const lh = 20, sw = 10;
    if (legendPos === 'bottom' || legendPos === 'top') {
      let x = 0; const widths = legendItems.map(i => Math.min(150, 26 + i.name.length * 6.6)); const total = widths.reduce((a, b) => a + b, 0); x = Math.max(8, (w - total) / 2);
      const y = legendPos === 'bottom' ? h - 14 : (ch.title ? 40 : 14);
      legendItems.forEach((it, i) => { legendSvg += `<g transform="translate(${x},${y})"><rect y="-9" width="${sw}" height="${sw}" rx="2" fill="${it.color}"/><text x="${sw + 6}" y="1" font-size="12" fill="${C.muted}">${esc(it.name.length > 22 ? it.name.slice(0, 21) + '…' : it.name)}</text></g>`; x += widths[i]; });
      if (legendPos === 'bottom') pad.b += 26; else pad.t += 24;
    } else {
      const lw = Math.min(160, Math.max(...legendItems.map(i => 28 + i.name.length * 6.6), 60)); const x = legendPos === 'right' ? w - lw - 8 : 12; let y = (ch.title ? 56 : 28);
      legendItems.slice(0, Math.max(1, Math.floor((h - y - 10) / 22))).forEach(it => { legendSvg += `<g transform="translate(${x},${y})"><rect y="-9" width="10" height="10" rx="2" fill="${it.color}"/><text x="16" y="1" font-size="12" fill="${C.muted}">${esc(it.name.length > 20 ? it.name.slice(0, 19) + '…' : it.name)}</text></g>`; y += 22; });
      if (legendPos === 'right') pad.r += lw + 8; else pad.l += lw + 8;
    }
  }
  const title = ch.title ? `<text x="${w / 2}" y="26" text-anchor="middle" font-size="15" font-weight="600" fill="${C.text}">${esc(ch.title)}</text>` : '';
  let body = '';
  const empty = !series.length || series.every(s => !s.vals.length);
  if (empty) body = `<text x="${w / 2}" y="${h / 2}" text-anchor="middle" font-size="13" fill="${C.muted}">${esc(isAr() ? 'لا توجد بيانات لعرضها' : 'No data to show')}</text>`;
  else if (type === 'map') body = mapBody(ch, series[0], w, h, pad, C, dark);
  else if (type === 'pie' || type === 'donut') {
    const s = series[0]; const vals = s.vals.map(v => Math.max(0, v || 0)); const tot = vals.reduce((a, b) => a + b, 0) || 1;
    const cx = pad.l + (w - pad.l - pad.r) / 2, cy = pad.t + (h - pad.t - pad.b) / 2, R = Math.max(10, Math.min(w - pad.l - pad.r, h - pad.t - pad.b) / 2 - 6), r0 = type === 'donut' ? R * 0.58 : 0;
    let a0 = -Math.PI / 2;
    vals.forEach((v, i) => {
      const a1 = a0 + (v / tot) * Math.PI * 2; const large = a1 - a0 > Math.PI ? 1 : 0; const col = pointColor(i);
      const p = (r, a) => [cx + r * Math.cos(a), cy + r * Math.sin(a)];
      if (v / tot >= 0.9999) body += `<circle cx="${cx}" cy="${cy}" r="${R}" fill="${col}"><title>${esc(s.cats[i])}: ${fmtN(v, s.nf)}</title></circle>${r0 ? `<circle cx="${cx}" cy="${cy}" r="${r0}" fill="${C.bg}"/>` : ''}`;
      else if (v > 0) { const [x0, y0] = p(R, a0), [x1, y1] = p(R, a1), [x2, y2] = p(r0, a1), [x3, y3] = p(r0, a0); body += `<path d="M${x0},${y0} A${R},${R} 0 ${large} 1 ${x1},${y1} ${r0 ? `L${x2},${y2} A${r0},${r0} 0 ${large} 0 ${x3},${y3}` : `L${cx},${cy}`} Z" fill="${col}" stroke="${C.bg}" stroke-width="1.5"><title>${esc(s.cats[i])}: ${fmtN(v, s.nf)} (${(v / tot * 100).toFixed(1)}%)</title></path>`; const mid = (a0 + a1) / 2; if (v / tot > 0.06) { const [lx, ly] = p((R + r0) / 2 + (r0 ? 0 : R * 0.15), mid); body += `<text x="${lx}" y="${ly + 4}" text-anchor="middle" font-size="11.5" font-weight="600" fill="#fff" style="paint-order:stroke" stroke="rgba(0,0,0,.25)" stroke-width="2">${Math.round(v / tot * 100)}%</text>`; } }
      a0 = a1;
    });
  } else {
    if (ch.yTitle) pad.l += 20;
    if (ch.xTitle) pad.b += 20;
    const plotL = pad.l + 8, plotR = w - pad.r, plotT = pad.t, plotB = h - pad.b - 22;
    if (ch.yTitle) body += `<text transform="translate(${pad.l - 6} ${(plotT + plotB) / 2}) rotate(-90)" text-anchor="middle" font-size="12" fill="${C.muted}">${esc(ch.yTitle)}</text>`;
    if (ch.xTitle) body += `<text x="${(plotL + plotR) / 2}" y="${plotB + 36}" text-anchor="middle" font-size="12" fill="${C.muted}">${esc(ch.xTitle)}</text>`;
    const isBar = type === 'bar'; const stacked = !!ch.stacked, pct = stacked && ch.percent;
    const n = Math.max(...series.map(s => s.vals.length), 0);
    let min = Infinity, max = -Infinity;
    if (type === 'scatter') { for (const s of series) for (const v of s.vals) if (v !== null) { min = Math.min(min, v); max = Math.max(max, v); } }
    else if (stacked) { for (let i = 0; i < n; i++) { let pos = 0, neg = 0; for (const s of series) { const v = s.vals[i] || 0; if (v >= 0) pos += v; else neg += v; } min = Math.min(min, neg, 0); max = Math.max(max, pct ? 1 : pos); } if (pct) { min = 0; max = 1; } }
    else for (const s of series) for (const v of s.vals) if (v !== null) { min = Math.min(min, v); max = Math.max(max, v); }
    if (!isFinite(min)) { min = 0; max = 1; }
    if (type !== 'line' && type !== 'scatter') { min = Math.min(0, min); max = Math.max(0, max); }
    const sc = nice(min, max); const ytick = v => fmtN(pct ? v * 100 : v, series[0].nf) + (pct ? '%' : '');
    const labW = Math.max(...sc.ticks.map(t => ytick(t).length)) * 6.8 + 10;
    const xL = isBar ? plotL + Math.min(90, Math.max(...cats.map(c => c.length), 3) * 6.2 + 8) : plotL + labW, xR = plotR;
    const valX = v => xL + (v - sc.lo) / (sc.hi - sc.lo) * (xR - xL), valY = v => plotB - (v - sc.lo) / (sc.hi - sc.lo) * (plotB - plotT);
    const mirror = x => (rtl && !isBar ? xL + xR - x : x);
    // grid + axis labels
    for (const tk of sc.ticks) {
      const x = isBar ? valX(tk) : xL - 6;
      const y = isBar ? plotB + 16 : valY(tk) + 4;
      if (ch.grid !== false) {
        body += isBar
          ? `<line x1="${x}" x2="${x}" y1="${plotT}" y2="${plotB}" stroke="${C.grid}"/>`
          : `<line x1="${xL}" x2="${xR}" y1="${y - 4}" y2="${y - 4}" stroke="${tk === 0 ? C.muted : C.grid}"/>`;
      }
      body += `<text x="${x}" y="${y}" text-anchor="${isBar ? 'middle' : 'end'}" font-size="11" fill="${C.muted}">${esc(ytick(tk))}</text>`;
    }
    if (type === 'scatter') {
      const xs = series[0].cats.map(c => Number(c)); const xmin = Math.min(...xs), xmax = Math.max(...xs); const xsc = nice(Number.isFinite(xmin) ? xmin : 0, Number.isFinite(xmax) ? xmax : 1);
      const sx = v => xL + (v - xsc.lo) / (xsc.hi - xsc.lo) * (xR - xL);
      for (const tk of xsc.ticks) body += `<line x1="${sx(tk)}" x2="${sx(tk)}" y1="${plotT}" y2="${plotB}" stroke="${C.grid}"/><text x="${sx(tk)}" y="${plotB + 16}" text-anchor="middle" font-size="11" fill="${C.muted}">${esc(fmtN(tk))}</text>`;
      series.forEach(s => s.vals.forEach((v, i) => { const x = Number(s.cats[i]); if (v === null || !Number.isFinite(x)) return; body += `<circle cx="${sx(x)}" cy="${valY(v)}" r="5" fill="${s.color}" fill-opacity=".85" stroke="${C.bg}" stroke-width="1"><title>${esc(s.name)}: (${fmtN(x)}, ${fmtN(v)})</title></circle>`; }));
    } else {
      const band = isBar ? (plotB - plotT) / Math.max(1, n) : (xR - xL) / Math.max(1, n);
      const catPos = i => (isBar ? plotT + band * (i + 0.5) : mirror(xL + band * (i + 0.5)));
      const anim = animate ? ' class="bar"' : '';
      // category labels
      const step = Math.max(1, Math.ceil(n / Math.max(2, Math.floor(((isBar ? plotB - plotT : xR - xL)) / (isBar ? 16 : 60)))));
      cats.forEach((c, i) => { if (i % step) return; const lab = c.length > 14 ? c.slice(0, 13) + '…' : c; if (isBar) body += `<text x="${xL - 6}" y="${catPos(i) + 4}" text-anchor="end" font-size="11" fill="${C.muted}">${esc(lab)}</text>`; else body += `<text x="${catPos(i)}" y="${plotB + 16}" text-anchor="middle" font-size="11" fill="${C.muted}">${esc(lab)}</text>`; });
      if (type === 'column' || type === 'bar') {
        const k = stacked ? 1 : series.length; const gw = band * 0.72, bw = gw / k;
        for (let i = 0; i < n; i++) {
          let pos = 0, neg = 0; const tot = stacked && pct ? series.reduce((a, s) => a + Math.abs(s.vals[i] || 0), 0) || 1 : 1;
          series.forEach((s, si) => {
            let v = s.vals[i]; if (v === null || v === undefined) return; if (pct) v = v / tot;
            const [a, b] = stacked ? (v >= 0 ? [pos, pos += v] : [neg, neg += v]) : [0, v];
            const lo = Math.min(a, b), hi = Math.max(a, b); const off = stacked ? -gw / 2 : -gw / 2 + si * bw;
            const tip = `<title>${esc(s.name)} · ${esc(cats[i] || '')}: ${esc(pct ? (v * 100).toFixed(1) + '%' : fmtN(s.vals[i], s.nf))}</title>`;
            if (isBar) body += `<rect${anim} x="${valX(lo)}" y="${catPos(i) + off}" width="${Math.max(1, valX(hi) - valX(lo))}" height="${Math.max(1, bw - (stacked ? 0 : 2))}" rx="2" fill="${s.color}">${tip}</rect>`;
            else body += `<rect${anim} x="${rtl ? catPos(i) - off - bw : catPos(i) + off}" y="${valY(hi)}" width="${Math.max(1, bw - (stacked ? 0 : 2))}" height="${Math.max(1, valY(lo) - valY(hi))}" rx="2" fill="${s.color}" >${tip}</rect>`;
          });
        }
      } else {
        series.forEach((s, si) => {
          const pts = s.vals.map((v, i) => (v === null ? null : [catPos(i), valY(stacked ? series.slice(0, si + 1).reduce((a, q) => a + (q.vals[i] || 0), 0) : v)]));
          const segs = []; let cur = []; for (const p of pts) { if (p) cur.push(p); else if (cur.length) { segs.push(cur); cur = []; } } if (cur.length) segs.push(cur);
          for (const sg of segs) {
            const d = ch.smooth && sg.length > 2 ? smooth(sg) : sg.map((p, i) => (i ? 'L' : 'M') + p[0] + ',' + p[1]).join(' ');
            if (type === 'area') { const base = valY(Math.max(sc.lo, 0)); body += `<path d="${d} L${sg[sg.length - 1][0]},${base} L${sg[0][0]},${base} Z" fill="${s.color}" fill-opacity=".22"/>`; }
            body += `<path d="${d}" fill="none" stroke="${s.color}" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round"/>`;
          }
          if (n <= 40) pts.forEach((p, i) => { if (p) body += `<circle cx="${p[0]}" cy="${p[1]}" r="3.4" fill="${C.bg}" stroke="${s.color}" stroke-width="2"><title>${esc(s.name)} · ${esc(cats[i] || '')}: ${esc(fmtN(s.vals[i], s.nf))}</title></circle>`; });
        });
      }
    }
  }
  return `<svg direction="ltr" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" font-family="${font}" role="img" aria-label="${esc(ch.title || 'Chart')}"><rect width="${w}" height="${h}" fill="${C.bg}"/>${title}${body}${legendSvg}</svg>`;
}
function smooth(p) { let d = `M${p[0][0]},${p[0][1]}`; for (let i = 0; i < p.length - 1; i++) { const p0 = p[i - 1] || p[i], p1 = p[i], p2 = p[i + 1], p3 = p[i + 2] || p2; d += ` C${p1[0] + (p2[0] - p0[0]) / 6},${p1[1] + (p2[1] - p0[1]) / 6} ${p2[0] - (p3[0] - p1[0]) / 6},${p2[1] - (p3[1] - p1[1]) / 6} ${p2[0]},${p2[1]}`; } return d; }

// Build a chart definition from a selected range
export function chartFromRange(app, sheet, g, type) {
  const isNum = (r, c) => { const x = sheet.getCell(r, c); return x && typeof x.v === 'number'; }, isText = (r, c) => { const x = sheet.getCell(r, c); return x && typeof x.v === 'string'; };
  const rows = g.r2 - g.r1 + 1, cols = g.c2 - g.c1 + 1; const q = n => (/[^A-Za-z0-9_]/.test(n) ? "'" + n.replace(/'/g, "''") + "'" : n);
  const sn = q(sheet.name); const ref = (r1, c1, r2, c2) => `${sn}!$${colName(c1)}$${r1 + 1}` + (r1 === r2 && c1 === c2 ? '' : `:$${colName(c2)}$${r2 + 1}`);
  const colName = c => { let s = ''; c++; while (c > 0) { const m = (c - 1) % 26; s = String.fromCharCode(65 + m) + s; c = ((c - m) / 26) | 0; } return s; };
  const colsArr = Array.from({ length: cols }, (_, i) => g.c1 + i);
  const headerRow = rows > 1 && colsArr.some(c => isNum(g.r1 + 1, c) && isText(g.r1, c));
  let catCol = cols > 1 && Array.from({ length: Math.min(rows, 6) }, (_, i) => g.r1 + (headerRow ? 1 : 0) + i).filter(r => r <= g.r2).every(r => isText(r, g.c1));
  if (cols > 1 && !catCol) { const st = app.wb.styles.get(sheet.styleAt(g.r1 + (headerRow ? 1 : 0), g.c1)); if (st.nf && /[dmy]/i.test(st.nf)) catCol = true; }
  const r1 = g.r1 + (headerRow ? 1 : 0); const series = [];
  const first = g.c1 + (catCol ? 1 : 0);
  for (let c = first; c <= g.c2; c++) series.push({ name: headerRow ? ref(g.r1, c, g.r1, c) : '', cats: catCol ? ref(r1, g.c1, g.r2, g.c1) : null, vals: ref(r1, c, g.r2, c) });
  if (type === 'scatter' && catCol === false && series.length > 1) { const x = series.shift(); series.forEach(s => (s.cats = x.vals)); }
  return { type, title: '', legend: series.length > 1 || type === 'pie' || type === 'donut' ? 'bottom' : 'none', series, grid: true };
}
