// PowerPoint charts use cached values for display and a small embedded workbook
// for editing in Office. Only supported, bounded chart data enters the model.
import { kid, kids, path, descendants } from '../../js/convert/core.js';
import { escapeXml as E } from '../../sheets/js/engine/xml.js';
import { colName } from '../../sheets/js/engine/values.js';
import { CHART_LIMITS, cleanChart, resolveColor } from './model.js';

const NS_C = 'http://schemas.openxmlformats.org/drawingml/2006/chart';
const NS_A = 'http://schemas.openxmlformats.org/drawingml/2006/main';
const NS_R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
const val = (el, tag) => kid(el, tag)?.getAttribute('val');
const LEGEND = { r: 'right', l: 'left', t: 'top', b: 'bottom', tr: 'right' };
const COLOR_FALLBACK = ['@accent', '@accent2', '@accent3', '#7A5CA8', '#2E9CA6', '#C2A02E'];

function cache(holder, numeric = false) {
  if (!holder) return null;
  const data = kid(holder, 'strLit') || kid(holder, 'numLit') ||
    path(holder, 'strRef', 'strCache') || path(holder, 'numRef', 'numCache');
  if (!data) return null;
  const count = Number(val(data, 'ptCount'));
  if (!Number.isInteger(count) || count < 1 || count > CHART_LIMITS.categories) return null;
  const out = Array(count).fill(numeric ? null : '');
  for (const p of kids(data, 'pt')) {
    const i = Number(p.getAttribute('idx'));
    const v = kid(p, 'v')?.textContent;
    if (!Number.isInteger(i) || i < 0 || i >= count || v == null) continue;
    if (numeric) {
      const n = v.trim() ? Number(v) : NaN;
      if (Number.isFinite(n) && Math.abs(n) > 1e100) return null;
      if (Number.isFinite(n)) out[i] = n;
    } else out[i] = v;
  }
  return out;
}
function titleOf(el) {
  const tx = kid(kid(el, 'title'), 'tx');
  const rich = kid(tx, 'rich');
  return rich ? descendants(rich, 't').map(t => t.textContent).join('') : cache(tx)?.[0] || '';
}

export function readChart(root, color, fallback = COLOR_FALLBACK) {
  const chart = kid(root, 'chart'), plot = kid(chart, 'plotArea');
  const graphs = [...(plot?.children || [])].filter(c => c.localName.endsWith('Chart'));
  if (graphs.length !== 1) return null;
  const graph = graphs[0];
  const type = {
    barChart: val(graph, 'barDir') === 'bar' ? 'bar' : 'column',
    lineChart: 'line', pieChart: 'pie', doughnutChart: 'donut',
  }[graph.localName];
  if (!type) return null;
  const circular = type === 'pie' || type === 'donut';
  const grouping = val(graph, 'grouping');
  if (grouping === 'percentStacked' || type === 'line' && grouping === 'stacked') return null;
  const items = kids(graph, 'ser');
  if (!items.length || items.length > CHART_LIMITS.series || circular && items.length !== 1) return null;
  let categories = null;
  const series = [];
  let pointColors;
  for (const [i, ser] of items.entries()) {
    const values = cache(kid(ser, 'val'), true);
    if (!values) return null;
    if (circular && values.some(v => v != null && v < 0)) return null;
    const cat = cache(kid(ser, 'cat')) || (kid(ser, 'cat') ? null : values.map((_, j) => String(j + 1)));
    if (!cat || cat.length !== values.length) return null;
    if (categories && (categories.length !== cat.length || categories.some((c, j) => c !== cat[j]))) return null;
    categories = cat;
    const tx = kid(ser, 'tx'), sp = kid(ser, 'spPr');
    const name = kid(tx, 'v')?.textContent || cache(tx)?.[0] || '';
    const solid = kid(sp, 'solidFill') || path(sp, 'ln', 'solidFill');
    series.push({ name, values, color: color(solid) || fallback[i % fallback.length] });
    if (circular) {
      pointColors = cat.map((_, j) => fallback[j % fallback.length]);
      for (const point of kids(ser, 'dPt')) {
        const index = Number(val(point, 'idx'));
        const c = color(path(point, 'spPr', 'solidFill'));
        if (c && Number.isInteger(index) && index >= 0 && index < pointColors.length) pointColors[index] = c;
      }
    }
  }
  const catTitle = titleOf(kid(plot, 'catAx')), numTitle = titleOf(kid(plot, 'valAx'));
  const legend = kid(chart, 'legend');
  return cleanChart({
    type, title: titleOf(chart), categories, series, pointColors, stacked: grouping === 'stacked',
    legend: legend ? LEGEND[val(legend, 'legendPos')] || 'right' : 'none',
    grid: !!path(plot, 'valAx', 'majorGridlines'),
    xTitle: type === 'bar' ? numTitle : catTitle, yTitle: type === 'bar' ? catTitle : numTitle,
  });
}

// OOXML caches mirror the worksheet exactly, including missing numeric points.
function dataRef(tag, formula, values, numbers) {
  const kind = numbers ? 'num' : 'str';
  const points = values.map((v, i) => v == null ? '' : `<c:pt idx="${i}"><c:v>${E(v)}</c:v></c:pt>`).join('');
  return `<c:${tag}><c:${kind}Ref><c:f>${E(formula)}</c:f><c:${kind}Cache>${numbers ? '<c:formatCode>General</c:formatCode>' : ''}<c:ptCount val="${values.length}"/>${points}</c:${kind}Cache></c:${kind}Ref></c:${tag}>`;
}
const titleXml = text => text ? `<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>${E(text)}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title>` : '';
function chartXml(ch, deck) {
  const end = ch.categories.length + 1;
  const circular = ch.type === 'pie' || ch.type === 'donut';
  const fill = c => `<a:solidFill><a:srgbClr val="${resolveColor(c, deck.colors).slice(1)}"/></a:solidFill>`;
  const series = ch.series.map((s, i) => {
    const col = colName(i + 1);
    const tx = dataRef('tx', `Sheet1!$${col}$1`, [s.name], false);
    const cats = dataRef('cat', `Sheet1!$A$2:$A$${end}`, ch.categories, false);
    const values = dataRef('val', `Sheet1!$${col}$2:$${col}$${end}`, s.values, true);
    const style = circular ? `<c:spPr>${fill(s.color)}</c:spPr>` : ch.type === 'line'
      ? `<c:spPr><a:ln w="25400">${fill(s.color)}</a:ln></c:spPr><c:marker><c:symbol val="circle"/></c:marker>`
      : `<c:spPr>${fill(s.color)}</c:spPr><c:invertIfNegative val="0"/>`;
    const points = circular ? ch.pointColors.map((c, j) => `<c:dPt><c:idx val="${j}"/><c:spPr>${fill(c)}</c:spPr></c:dPt>`).join('') : '';
    return `<c:ser><c:idx val="${i}"/><c:order val="${i}"/>${tx}${style}${points}${cats}${values}</c:ser>`;
  }).join('');
  const axes = '<c:axId val="111111"/><c:axId val="222222"/>';
  let plot;
  if (ch.type === 'line') plot = `<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>${series}<c:marker val="1"/>${axes}</c:lineChart>`;
  else if (circular) {
    const tag = ch.type === 'pie' ? 'pieChart' : 'doughnutChart';
    plot = `<c:${tag}><c:varyColors val="1"/>${series}<c:firstSliceAng val="0"/>${ch.type === 'donut' ? '<c:holeSize val="58"/>' : ''}</c:${tag}>`;
  } else plot = `<c:barChart><c:barDir val="${ch.type === 'bar' ? 'bar' : 'col'}"/><c:grouping val="${ch.stacked ? 'stacked' : 'clustered'}"/><c:varyColors val="0"/>${series}<c:gapWidth val="80"/>${ch.stacked ? '<c:overlap val="100"/>' : ''}${axes}</c:barChart>`;
  const catTitle = ch.type === 'bar' ? ch.yTitle : ch.xTitle, numTitle = ch.type === 'bar' ? ch.xTitle : ch.yTitle;
  const categoryAxis = `<c:catAx><c:axId val="111111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="${ch.type === 'bar' ? 'l' : 'b'}"/>${titleXml(catTitle)}<c:tickLblPos val="nextTo"/><c:crossAx val="222222"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx>`;
  const valueAxis = `<c:valAx><c:axId val="222222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="${ch.type === 'bar' ? 'b' : 'l'}"/>${ch.grid ? '<c:majorGridlines/>' : ''}${titleXml(numTitle)}<c:numFmt formatCode="General" sourceLinked="1"/><c:tickLblPos val="nextTo"/><c:crossAx val="111111"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx>`;
  const pos = { right: 'r', left: 'l', top: 't', bottom: 'b' }[ch.legend];
  const legend = pos ? `<c:legend><c:legendPos val="${pos}"/><c:overlay val="0"/></c:legend>` : '';
  return `${XML}<c:chartSpace xmlns:c="${NS_C}" xmlns:a="${NS_A}" xmlns:r="${NS_R}"><c:chart>${titleXml(ch.title)}<c:autoTitleDeleted val="${ch.title ? 0 : 1}"/><c:plotArea><c:layout/>${plot}${circular ? '' : categoryAxis + valueAxis}</c:plotArea>${legend}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>`;
}

export async function writeChartParts(zip, JSZip, chart, deck, index) {
  const { Doc } = await import('../../sheets/js/engine/doc.js');
  const { writeXlsx } = await import('../../sheets/js/engine/xlsx-write.js');
  const doc = new Doc();
  const sheet = doc.wb.sheets[0];
  // Put typed values into cells so labels beginning with "=" remain plain text.
  chart.categories.forEach((label, i) => sheet.putCell(i + 1, 0, { v: label }));
  chart.series.forEach((s, i) => {
    sheet.putCell(0, i + 1, { v: s.name });
    s.values.forEach((value, j) => { if (value != null) sheet.putCell(j + 1, i + 1, { v: value }); });
  });
  const name = `chartData${index}.xlsx`;
  zip.file(`ppt/charts/chart${index}.xml`, chartXml(chart, deck));
  zip.file(`ppt/charts/_rels/chart${index}.xml.rels`, `${XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${NS_R}/package" Target="../embeddings/${name}"/></Relationships>`);
  zip.file(`ppt/embeddings/${name}`, await writeXlsx(doc, JSZip));
}
