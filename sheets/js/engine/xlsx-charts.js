// Charts and pictures inside .xlsx: drawing anchors, chart parts and media.
import { parseXml, kid, kids } from './xml.js';
import { MAXC, parseRange, colIndex, quoteSheet } from './values.js';

const EMU = 9525; // per px at 96dpi
const NS = 'xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"';
export const PALETTE = ['#2F7D5B', '#D9822B', '#3F6FB5', '#B3445A', '#7A5CA8', '#2E9CA6', '#C2A02E', '#6B7A3A'];
export const seriesColor = (color, i) => /^#[a-f0-9]{6}$/i.test(color) ? color : PALETTE[i % PALETTE.length];

// ---------------------------------------------------------------------------------------------- write
export async function writeCharts(zip, sh, { drawingIndex, chartStart, escapeXml, media }) {
  let anchors = ''; const drels = []; let chartN = 0, rid = 0, oid = 1;
  for (const ch of sh.charts) {
    const idx = chartStart + chartN; chartN++;
    const id = 'rId' + (++rid);
    drels.push(`<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart${idx}.xml"/>`);
    const a = ch.anchor || { r: 0, c: 0 };
    anchors += `<xdr:oneCellAnchor><xdr:from><xdr:col>${a.c}</xdr:col><xdr:colOff>${Math.round((a.dx || 0) * EMU)}</xdr:colOff><xdr:row>${a.r}</xdr:row><xdr:rowOff>${Math.round((a.dy || 0) * EMU)}</xdr:rowOff></xdr:from><xdr:ext cx="${Math.round(ch.w * EMU)}" cy="${Math.round(ch.h * EMU)}"/><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="${++oid}" name="Chart ${oid - 1}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="${id}"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>`;
    zip.file(`xl/charts/chart${idx}.xml`, chartXml(ch, sh, escapeXml));
  }
  for (const im of sh.images) {
    const ext = /png/.test(im.mime) ? 'png' : /gif/.test(im.mime) ? 'gif' : 'jpeg';
    const name = `image${media.length + 1}.${ext}`; media.push(name);
    zip.file(`xl/media/${name}`, im.data);
    const id = 'rId' + (++rid);
    drels.push(`<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/${name}"/>`);
    const a = im.anchor || { r: 0, c: 0 };
    anchors += `<xdr:oneCellAnchor><xdr:from><xdr:col>${a.c}</xdr:col><xdr:colOff>${Math.round((a.dx || 0) * EMU)}</xdr:colOff><xdr:row>${a.r}</xdr:row><xdr:rowOff>${Math.round((a.dy || 0) * EMU)}</xdr:rowOff></xdr:from><xdr:ext cx="${Math.round(im.w * EMU)}" cy="${Math.round(im.h * EMU)}"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="${++oid}" name="Picture ${oid - 1}"/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="${id}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${Math.round(im.w * EMU)}" cy="${Math.round(im.h * EMU)}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>`;
  }
  zip.file(`xl/drawings/drawing${drawingIndex}.xml`, `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<xdr:wsDr ${NS}>${anchors}</xdr:wsDr>`);
  zip.file(`xl/drawings/_rels/drawing${drawingIndex}.xml.rels`, `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${drels.join('')}</Relationships>`);
  return { charts: chartN };
}

const refOf = (s, sh) => { if (!s) return null; s = String(s).replace(/^=/, ''); return /!/.test(s) ? s : quoteSheet(sh.name) + '!' + s; };
function chartXml(ch, sh, esc) {
  const sol = c => `<a:solidFill><a:srgbClr val="${c.replace('#', '')}"/></a:solidFill>`;
  const txt = (t, sz = 1400, bold = 1) => `<c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="${sz}" b="${bold}"/></a:pPr><a:r><a:rPr lang="en-US" sz="${sz}" b="${bold}"/><a:t>${esc(t)}</a:t></a:r></a:p></c:rich></c:tx>`;
  const type = !ch.type || ch.type === 'map' ? 'column' : ch.type; // Excel has no equivalent of the map chart, so its data is kept as columns
  const ser = (s, i) => {
    const color = seriesColor(s.color, i);
    const tx = s.name ? (/^[A-Za-z_'$].*[!$]/.test(s.name) || /^\$?[A-Z]+\$?\d+$/.test(s.name) ? `<c:tx><c:strRef><c:f>${esc(refOf(s.name, sh))}</c:f></c:strRef></c:tx>` : `<c:tx><c:v>${esc(s.name)}</c:v></c:tx>`) : '';
    const cats = s.cats ? `<c:cat><c:strRef><c:f>${esc(refOf(s.cats, sh))}</c:f></c:strRef></c:cat>` : '';
    const vals = `<c:val><c:numRef><c:f>${esc(refOf(s.vals, sh))}</c:f></c:numRef></c:val>`;
    if (type === 'scatter') return `<c:ser><c:idx val="${i}"/><c:order val="${i}"/>${tx}<c:spPr><a:ln w="28575">${sol(color)}</a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="6"/><c:spPr>${sol(color)}</c:spPr></c:marker>${s.cats ? `<c:xVal><c:numRef><c:f>${esc(refOf(s.cats, sh))}</c:f></c:numRef></c:xVal>` : ''}<c:yVal><c:numRef><c:f>${esc(refOf(s.vals, sh))}</c:f></c:numRef></c:yVal><c:smooth val="0"/></c:ser>`;
    if (type === 'line') return `<c:ser><c:idx val="${i}"/><c:order val="${i}"/>${tx}<c:spPr><a:ln w="28575" cap="rnd">${sol(color)}<a:round/></a:ln></c:spPr><c:marker><c:symbol val="none"/></c:marker>${cats}${vals}<c:smooth val="${ch.smooth ? 1 : 0}"/></c:ser>`;
    if (type === 'pie' || type === 'donut') return `<c:ser><c:idx val="${i}"/><c:order val="${i}"/>${tx}${cats}${vals}</c:ser>`;
    return `<c:ser><c:idx val="${i}"/><c:order val="${i}"/>${tx}<c:spPr>${sol(color)}</c:spPr><c:invertIfNegative val="0"/>${cats}${vals}</c:ser>`;
  };
  const sers = (ch.series || []).map(ser).join('');
  const grouping = ch.stacked ? (ch.percent ? 'percentStacked' : 'stacked') : 'clustered';
  let plot;
  const axes = `<c:axId val="111111"/><c:axId val="222222"/>`;
  if (type === 'column' || type === 'bar') plot = `<c:barChart><c:barDir val="${type === 'bar' ? 'bar' : 'col'}"/><c:grouping val="${grouping}"/><c:varyColors val="0"/>${sers}<c:gapWidth val="80"/>${ch.stacked ? '<c:overlap val="100"/>' : ''}${axes}</c:barChart>`;
  else if (type === 'line') plot = `<c:lineChart><c:grouping val="${ch.stacked ? (ch.percent ? 'percentStacked' : 'stacked') : 'standard'}"/><c:varyColors val="0"/>${sers}<c:marker val="1"/>${axes}</c:lineChart>`;
  else if (type === 'area') plot = `<c:areaChart><c:grouping val="${ch.stacked ? (ch.percent ? 'percentStacked' : 'stacked') : 'standard'}"/><c:varyColors val="0"/>${sers.replace(/<c:invertIfNegative val="0"\/>/g, '')}${axes}</c:areaChart>`;
  else if (type === 'pie') plot = `<c:pieChart><c:varyColors val="1"/>${sers}<c:firstSliceAng val="0"/></c:pieChart>`;
  else if (type === 'donut') plot = `<c:doughnutChart><c:varyColors val="1"/>${sers}<c:firstSliceAng val="0"/><c:holeSize val="58"/></c:doughnutChart>`;
  else plot = `<c:scatterChart><c:scatterStyle val="lineMarker"/><c:varyColors val="0"/>${sers}${axes}</c:scatterChart>`;
  const noAxes = type === 'pie' || type === 'donut';
  const catTitle = type === 'bar' ? ch.yTitle : ch.xTitle;
  const valTitle = type === 'bar' ? ch.xTitle : ch.yTitle;
  const catAx = type === 'scatter' ? `<c:valAx><c:axId val="111111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/>${catTitle ? `<c:title>${txt(catTitle, 1000, 0)}<c:overlay val="0"/></c:title>` : ''}<c:numFmt formatCode="General" sourceLinked="1"/><c:tickLblPos val="nextTo"/><c:crossAx val="222222"/><c:crosses val="autoZero"/></c:valAx>` : `<c:catAx><c:axId val="111111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="${type === 'bar' ? 'l' : 'b'}"/>${catTitle ? `<c:title>${txt(catTitle, 1000, 0)}<c:overlay val="0"/></c:title>` : ''}<c:numFmt formatCode="General" sourceLinked="1"/><c:tickLblPos val="nextTo"/><c:crossAx val="222222"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx>`;
  const valAx = `<c:valAx><c:axId val="222222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="${type === 'bar' ? 'b' : 'l'}"/>${ch.grid === false ? '' : '<c:majorGridlines/>'}${valTitle ? `<c:title>${txt(valTitle, 1000, 0)}<c:overlay val="0"/></c:title>` : ''}<c:numFmt formatCode="General" sourceLinked="1"/><c:tickLblPos val="nextTo"/><c:crossAx val="111111"/><c:crosses val="autoZero"/></c:valAx>`;
  const legendPos = { right: 'r', bottom: 'b', top: 't', left: 'l' }[ch.legend || 'bottom'];
  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:roundedCorners val="0"/><c:chart>${ch.title ? `<c:title>${txt(ch.title)}<c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/>` : '<c:autoTitleDeleted val="1"/>'}<c:plotArea><c:layout/>${plot}${noAxes ? '' : catAx + valAx}</c:plotArea>${ch.legend === 'none' ? '' : `<c:legend><c:legendPos val="${legendPos || 'b'}"/><c:overlay val="0"/></c:legend>`}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart></c:chartSpace>`;
}

// ---------------------------------------------------------------------------------------------- read
export async function readCharts(zip, drawingPath, sh, { parseXml: px, readRels, color }) {
  const f = zip.file(drawingPath); if (!f) return;
  const dx = px(await f.async('string'));
  const dir = drawingPath.replace(/[^/]+$/, '');
  const rels = await readRels(zip, dir + '_rels/' + drawingPath.split('/').pop() + '.rels', dir);
  const posOf = a => {
    const fr = kid(a, 'from'); if (!fr) return null;
    const num = n => { const e = kid(fr, n); return e ? parseFloat(e.t) : 0; };
    return { r: Math.round(num('row')), c: Math.round(num('col')), dx: num('colOff') / EMU, dy: num('rowOff') / EMU };
  };
  const px2 = (anchor, a) => {
    const ext = kid(a, 'ext');
    if (ext) return { w: Math.round(+ext.a.cx / EMU), h: Math.round(+ext.a.cy / EMU) };
    const to = kid(a, 'to'); if (to && anchor) {
      const num = n => { const e = kid(to, n); return e ? parseFloat(e.t) : 0; };
      const x2 = sh.colSize.offset(Math.round(num('col'))) + num('colOff') / EMU, y2 = sh.rowSize.offset(Math.round(num('row'))) + num('rowOff') / EMU;
      const x1 = sh.colSize.offset(anchor.c) + anchor.dx, y1 = sh.rowSize.offset(anchor.r) + anchor.dy;
      return { w: Math.max(40, Math.round(x2 - x1)), h: Math.max(40, Math.round(y2 - y1)) };
    }
    return { w: 480, h: 300 };
  };
  for (const a of dx.c) {
    if (!/Anchor$/.test(a.n)) continue;
    const anchor = posOf(a); if (!anchor) continue;
    const size = px2(anchor, a);
    const gf = kid(a, 'graphicFrame'); const pic = kid(a, 'pic');
    if (gf) {
      const cEl = findFirst(gf, 'chart'); const rid = cEl && cEl.a['r:id']; const cp = rid && rels.get(rid); if (!cp) continue;
      const cf = zip.file(cp); if (!cf) continue;
      const ch = parseChart(px(await cf.async('string')), color); if (!ch) continue;
      sh.charts.push({ id: 'ch' + Math.random().toString(36).slice(2, 8), anchor, w: size.w, h: size.h, ...ch });
    } else if (pic) {
      const blip = findFirst(pic, 'blip'); const rid = blip && blip.a['r:embed']; const mp = rid && rels.get(rid); if (!mp) continue;
      const mf = zip.file(mp); if (!mf) continue;
      const data = await mf.async('uint8array'); const ext = mp.split('.').pop().toLowerCase();
      sh.images.push({ id: 'im' + Math.random().toString(36).slice(2, 8), anchor, w: size.w, h: size.h, data, mime: ext === 'png' ? 'image/png' : ext === 'gif' ? 'image/gif' : ext === 'svg' ? 'image/svg+xml' : 'image/jpeg' });
    }
  }
}
function findFirst(el, name) { if (!el) return null; if (el.n === name) return el; for (const c of el.c) { const r = findFirst(c, name); if (r) return r; } return null; }
function parseChart(root, color) {
  const chart = kid(root, 'chart'); const plot = kid(chart, 'plotArea'); if (!plot) return null;
  const kinds = { barChart: 'column', bar3DChart: 'column', lineChart: 'line', line3DChart: 'line', areaChart: 'area', pieChart: 'pie', pie3DChart: 'pie', doughnutChart: 'donut', scatterChart: 'scatter', radarChart: 'line' };
  const el = plot.c.find(x => kinds[x.n]); if (!el) return null;
  let type = kinds[el.n]; const o = { type };
  if (el.n.startsWith('bar')) { const bd = kid(el, 'barDir'); if (bd && bd.a.val === 'bar') o.type = 'bar'; }
  const g = kid(el, 'grouping'); if (g && /stacked/i.test(g.a.val)) { o.stacked = true; if (/percent/i.test(g.a.val)) o.percent = true; }
  o.series = kids(el, 'ser').map((s, i) => {
    const nm = kid(kid(s, 'tx'), 'strRef'); const nmv = kid(s, 'tx') && kid(kid(s, 'tx'), 'v');
    const cat = kid(s, 'cat') || kid(s, 'xVal'), val = kid(s, 'val') || kid(s, 'yVal');
    const fref = e => { const r = e && (kid(e, 'numRef') || kid(e, 'strRef') || kid(e, 'multiLvlStrRef')); const f = r && kid(r, 'f'); return f ? f.t : null; };
    const sp = kid(s, 'spPr'); let col = null; if (sp) { const sf = findFirst(sp, 'srgbClr'); if (sf) col = seriesColor('#' + sf.a.val, i); }
    return { name: nm ? (kid(nm, 'f') || {}).t : nmv ? nmv.t : '', cats: fref(cat), vals: fref(val), color: col };
  });
  const title = kid(chart, 'title'); if (title) { o.title = textDeep(title); }
  for (const axis of plot.c.filter(x => ['catAx', 'dateAx', 'valAx'].includes(x.n))) {
    const axisTitle = kid(axis, 'title');
    const position = kid(axis, 'axPos')?.a.val;
    if (axisTitle) o[['b', 't'].includes(position) ? 'xTitle' : 'yTitle'] = textDeep(axisTitle);
    if (axis.n === 'valAx' && (type !== 'scatter' || position === 'l')) o.grid = !!kid(axis, 'majorGridlines');
  }
  if (type === 'line') o.smooth = kid(kid(el, 'ser'), 'smooth')?.a.val === '1';
  const lg = kid(chart, 'legend'); if (lg) { const lp = kid(lg, 'legendPos'); o.legend = { r: 'right', b: 'bottom', t: 'top', l: 'left' }[lp ? lp.a.val : 'r'] || 'right'; } else o.legend = 'none';
  return o;
}
function textDeep(el) { let s = ''; if (el.n === 't') s += el.t; for (const c of el.c) s += textDeep(c); return s; }
