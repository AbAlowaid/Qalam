// Conditional formatting: evaluates a sheet's rules for a cell and returns the style changes, data bar, colour scale or icon.
import { MAXC, isErr, compareValues, toNum, XlArray } from './engine/values.js';
import { compile, offsetFormula } from './engine/parser.js';
import { rangeContains } from './engine/model.js';

const CMP = { equal: (a, b) => compareValues(a, b) === 0, notEqual: (a, b) => compareValues(a, b) !== 0, greaterThan: (a, b) => compareValues(a, b) > 0, lessThan: (a, b) => compareValues(a, b) < 0, greaterThanOrEqual: (a, b) => compareValues(a, b) >= 0, lessThanOrEqual: (a, b) => compareValues(a, b) <= 0 };
export const ICON_SETS = { '3Arrows': 3, '3ArrowsGray': 3, '3Flags': 3, '3TrafficLights1': 3, '3TrafficLights2': 3, '3Signs': 3, '3Symbols': 3, '3Symbols2': 3, '4Arrows': 4, '4ArrowsGray': 4, '4Rating': 4, '4TrafficLights': 4, '5Arrows': 5, '5ArrowsGray': 5, '5Rating': 5, '5Quarters': 5 };

export function makeCF(doc, sheet) {
  const rules = sheet.cf.filter(r => r.ranges && r.ranges.length).slice().sort((a, b) => (a.priority || 99) - (b.priority || 99));
  if (!rules.length) return null;
  const calc = doc.calc;
  const relCache = new Map();
  const evalRel = (rule, f, r, c) => {
    const base = rule.ranges[0]; const key = rule.id + '|' + f + '|' + (r - base.r1) + '|' + (c - base.c1);
    let hit = relCache.get(key); if (hit !== undefined) return hit.v;
    const cp = compile(f); let src = f;
    if (cp.ast) src = offsetFormula(f, cp.ast, r - base.r1, c - base.c1);
    const v = calc.evaluate(src, sheet, r, c);
    relCache.set(key, { v }); return v;
  };
  const stats = rule => {
    if (rule._ver === doc.version && rule._stats) return rule._stats;
    const nums = [], texts = new Map(); let n = 0;
    for (const g of rule.ranges) {
      doc._eachExisting(sheet, g, (r, c, cell) => {
        const v = cell.v; if (v === null || v === undefined) return; n++;
        if (typeof v === 'number') nums.push(v);
        const k = typeof v === 'string' ? v.toLowerCase() : String(v); texts.set(k, (texts.get(k) || 0) + 1);
      });
    }
    nums.sort((a, b) => a - b);
    const sum = nums.reduce((a, b) => a + b, 0), avg = nums.length ? sum / nums.length : 0;
    const sd = nums.length > 1 ? Math.sqrt(nums.reduce((a, b) => a + (b - avg) ** 2, 0) / (nums.length - 1)) : 0;
    rule._ver = doc.version; return (rule._stats = { nums, texts, min: nums[0], max: nums[nums.length - 1], avg, sd, n });
  };
  const pctile = (nums, p) => { if (!nums.length) return 0; const h = (nums.length - 1) * p / 100, lo = Math.floor(h); return nums[lo] + (h - lo) * ((nums[lo + 1] ?? nums[lo]) - nums[lo]); };
  const cfvoValue = (o, st, rule, r, c) => {
    if (!o) return 0;
    switch (o.type) {
      case 'min': return st.min ?? 0; case 'max': return st.max ?? 0;
      case 'num': return parseFloat(o.val);
      case 'percent': return (st.min ?? 0) + ((st.max ?? 0) - (st.min ?? 0)) * parseFloat(o.val) / 100;
      case 'percentile': return pctile(st.nums, parseFloat(o.val));
      case 'formula': { const v = evalRel(rule, String(o.val).replace(/^=/, ''), r, c); return typeof v === 'number' ? v : 0; }
      default: return st.min ?? 0;
    }
  };
  const lerp = (a, b, t) => { const p = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)); const x = p(a), y = p(b); return '#' + x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, '0')).join(''); };

  return {
    at(r, c, v) {
      let out = null; const set = (k, val) => { if (!out) out = {}; if (out[k] === undefined) out[k] = val; };
      for (const rule of rules) {
        if (!rule.ranges.some(g => rangeContains(g, r, c))) continue;
        let hit = false;
        switch (rule.type) {
          case 'cellIs': {
            if (v === null || v === undefined) { const f0 = evalRel(rule, rule.formulas[0], r, c); hit = rule.op === 'equal' ? (f0 === 0 || f0 === '' || f0 === null) : false; if (!hit && rule.op !== 'between' && rule.op !== 'notBetween') break; }
            const a = evalRel(rule, rule.formulas[0], r, c);
            if (rule.op === 'between') { const b = evalRel(rule, rule.formulas[1], r, c); hit = v !== null && compareValues(v, a) >= 0 && compareValues(v, b) <= 0; }
            else if (rule.op === 'notBetween') { const b = evalRel(rule, rule.formulas[1], r, c); hit = v !== null && (compareValues(v, a) < 0 || compareValues(v, b) > 0); }
            else if (CMP[rule.op] && v !== null && v !== undefined) hit = typeof v === typeof a && CMP[rule.op](v, a);
            break;
          }
          case 'expression': { const x = evalRel(rule, rule.formulas[0], r, c); hit = x === true || (typeof x === 'number' && x !== 0); break; }
          case 'containsText': case 'notContainsText': case 'beginsWith': case 'endsWith': {
            const t = String(rule.text ?? '').toLowerCase(); const s = v === null || v === undefined ? '' : (isErr(v) ? v.code : String(v)).toLowerCase();
            hit = rule.type === 'containsText' ? s.includes(t) : rule.type === 'notContainsText' ? !s.includes(t) : rule.type === 'beginsWith' ? s.startsWith(t) : s.endsWith(t); break;
          }
          case 'containsBlanks': hit = v === null || v === undefined || v === ''; break;
          case 'notContainsBlanks': hit = !(v === null || v === undefined || v === ''); break;
          case 'containsErrors': hit = isErr(v); break;
          case 'notContainsErrors': hit = !isErr(v); break;
          case 'duplicateValues': case 'uniqueValues': {
            if (v === null || v === undefined) break; const k = typeof v === 'string' ? v.toLowerCase() : String(v); const n = stats(rule).texts.get(k) || 0;
            hit = rule.type === 'duplicateValues' ? n > 1 : n === 1; break;
          }
          case 'top10': {
            if (typeof v !== 'number') break; const st = stats(rule); const rank = +rule.rank || 10; const k = rule.percent ? Math.max(1, Math.ceil(st.nums.length * rank / 100)) : rank;
            const idx = st.nums.length;
            if (rule.bottom) hit = v <= st.nums[Math.min(k, idx) - 1]; else hit = v >= st.nums[Math.max(0, idx - k)]; break;
          }
          case 'aboveAverage': { if (typeof v !== 'number') break; const st = stats(rule); const below = rule.aboveAverage === '0' || rule.aboveAverage === 0 || rule.below; hit = below ? v < st.avg : v > st.avg; break; }
          case 'timePeriod': { if (typeof v !== 'number') break; const today = Math.floor(Date.now() / 86400000) + 25569 - new Date().getTimezoneOffset() / 1440 | 0; const d = Math.floor(v); const tp = rule.timePeriod; hit = tp === 'today' ? d === today : tp === 'yesterday' ? d === today - 1 : tp === 'tomorrow' ? d === today + 1 : tp === 'last7Days' ? d >= today - 6 && d <= today : tp === 'thisWeek' ? Math.floor((d + 5) / 7) === Math.floor((today + 5) / 7) : false; break; }
          case 'colorScale': {
            if (typeof v !== 'number') break; const st = stats(rule); const cs = rule.colors || [], vo = rule.cfvo || []; if (cs.length < 2 || st.min === undefined) break;
            const lo = cfvoValue(vo[0], st, rule, r, c), hi = cfvoValue(vo[vo.length - 1], st, rule, r, c);
            let col;
            if (cs.length === 3) { const mid = cfvoValue(vo[1], st, rule, r, c); col = v <= mid ? lerp(cs[0], cs[1], mid === lo ? 1 : Math.max(0, (v - lo) / (mid - lo))) : lerp(cs[1], cs[2], hi === mid ? 1 : Math.min(1, (v - mid) / (hi - mid))); }
            else col = lerp(cs[0], cs[1], hi === lo ? 1 : Math.max(0, Math.min(1, (v - lo) / (hi - lo))));
            set('bg', col); continue;
          }
          case 'dataBar': {
            if (typeof v !== 'number') break; const st = stats(rule); if (st.min === undefined) break; const vo = rule.cfvo || [];
            let lo = cfvoValue(vo[0], st, rule, r, c), hi = cfvoValue(vo[1], st, rule, r, c); if (st.min < 0) lo = Math.min(lo, st.min); if (hi === lo) hi = lo + 1;
            const axis = lo < 0 && hi > 0 ? -lo / (hi - lo) : 0; const pos = Math.max(0, Math.min(1, (v - lo) / (hi - lo)));
            set('bar', { from: Math.min(axis, pos), to: Math.max(axis, pos), neg: v < 0, color: rule.color || '#2F7D5B', showValue: rule.showValue !== false }); continue;
          }
          case 'iconSet': {
            if (typeof v !== 'number') break; const st = stats(rule); const n = ICON_SETS[rule.iconSet] || 3; const vo = rule.cfvo || [];
            let idx = 0;
            for (let i = n - 1; i >= 1; i--) {
              const o = vo[i] || { type: 'percent', val: String(Math.round(100 * i / n)) };
              const th = o.type === 'percent' ? cfvoValue(o, st, rule, r, c) : cfvoValue(o, st, rule, r, c);
              if (o.gte === false ? v > th : v >= th) { idx = i; break; }
            }
            set('icon', { set: rule.iconSet || '3TrafficLights1', idx: rule.reverse ? n - 1 - idx : idx, n, showValue: rule.showValue !== false }); continue;
          }
          default: break;
        }
        if (hit && rule.dxf) { for (const k of Object.keys(rule.dxf)) set(k, rule.dxf[k]); if (rule.stop) break; }
      }
      return out;
    },
    rules,
  };
}
