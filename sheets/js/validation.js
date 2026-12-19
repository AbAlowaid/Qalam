// Data validation: lists, number/date/length limits and custom formulas.
import { rangeContains } from './engine/model.js';
import { compile, offsetFormula } from './engine/parser.js';
import { Ctx } from './engine/calc.js';
import { parseRange, MAXC, isErr, toNum, cellName, RangeRef, XlArray } from './engine/values.js';
import { t } from './i18n.js';

export function findRule(sheet, r, c) { for (let i = sheet.dv.length - 1; i >= 0; i--) { const d = sheet.dv[i]; if (d.ranges && d.ranges.some(g => rangeContains(g, r, c))) return d; } return null; }

// Items of a list rule as { value, label }
export function listItems(app, rule, sheet, r = 0, c = 0) {
  const f = String(rule.f1 || '').trim(); if (!f) return [];
  if (/^".*"$/.test(f)) return f.slice(1, -1).split(/[,،;]/).map(s => s.trim()).filter(Boolean).map(s => ({ value: s, label: s }));
  const src = f.replace(/^=/, ''); const v = app.doc.calc.evaluate(src, sheet, r, c);
  const out = [];
  // evaluate returns a scalar; re-evaluate as a range when it is a reference
  const cp = compile(src);
  if (cp.ast) {
    const val = app.doc.calc.evalNode(cp.ast, new Ctx(app.doc.calc, sheet, r, c, null));
    const arr = val instanceof RangeRef ? app.doc.calc.toArray(app.doc.calc.clamp(val) || val) : val instanceof XlArray ? val : null;
    if (arr) { const seen = new Set(); for (let i = 0; i < arr.data.length; i++) { const x = arr.data[i]; if (x === null || x === '') continue; const label = val instanceof RangeRef ? app.doc.display(val.sheet, val.r1 + Math.floor(i / arr.cols), val.c1 + (i % arr.cols)).text : String(x); if (!seen.has(label)) { seen.add(label); out.push({ value: label, label }); } } return out; }
  }
  void v; return out;
}

export function validateInput(app, sheet, r, c, text) {
  const rule = findRule(sheet, r, c); if (!rule || rule.type === 'any') return null;
  if (typeof text === 'string' && text.startsWith('=') && rule.type !== 'custom') return null;
  const blank = text === '' || text === null || text === undefined;
  if (blank) return rule.allowBlank === false ? mk(rule, sheet, r, c) : null;
  const parsed = app.doc.parseInput(text); const v = parsed.v !== undefined ? parsed.v : text;
  let ok = true;
  const cmp = (x) => {
    const a = evalArg(app, rule.f1, sheet, r, c, rule), b = evalArg(app, rule.f2, sheet, r, c, rule);
    switch (rule.op || 'between') { case 'between': return x >= a && x <= b; case 'notBetween': return x < a || x > b; case 'equal': return x === a; case 'notEqual': return x !== a; case 'greaterThan': return x > a; case 'lessThan': return x < a; case 'greaterThanOrEqual': return x >= a; case 'lessThanOrEqual': return x <= a; default: return true; }
  };
  switch (rule.type) {
    case 'list': ok = listItems(app, rule, sheet, r, c).some(i => i.value.toLowerCase() === String(text).toLowerCase() || i.label.toLowerCase() === String(text).toLowerCase()); break;
    case 'checkbox': ok = /^(true|false|1|0)$/i.test(String(text)) || typeof v === 'boolean'; break;
    case 'whole': ok = typeof v === 'number' && Number.isInteger(v) && cmp(v); break;
    case 'decimal': ok = typeof v === 'number' && cmp(v); break;
    case 'date': case 'time': ok = typeof v === 'number' && cmp(v); break;
    case 'textLength': ok = cmp([...String(text)].length); break;
    case 'custom': { const f = String(rule.f1 || '').replace(/^=/, ''); const cp = compile(f); let src = f; const base = rule.ranges[0]; if (cp.ast) src = offsetFormula(f, cp.ast, r - base.r1, c - base.c1); const res = app.doc.calc.evaluate(src, sheet, r, c); ok = res === true || (typeof res === 'number' && res !== 0); break; }
    default: break;
  }
  return ok ? null : mk(rule, sheet, r, c);
}
function evalArg(app, f, sheet, r, c, rule) {
  if (f === undefined || f === '') return 0; const s = String(f).replace(/^=/, ''); const n = Number(s); if (!Number.isNaN(n) && s.trim() !== '') return n;
  const v = app.doc.calc.evaluate(s, sheet, r, c); return typeof v === 'number' ? v : toNum(v);
}
function mk(rule, sheet, r, c) {
  const stop = rule.stop || 'stop';
  const msg = rule.error || t(`This value isn't allowed in ${cellName(r, c)}.`, `هذه القيمة غير مسموح بها في ${cellName(r, c)}.`);
  return { block: stop === 'stop', warn: stop !== 'stop', message: (rule.errorTitle ? rule.errorTitle + ': ' : '') + msg };
}
export const describe = rule => {
  switch (rule.type) { case 'list': return t('List', 'قائمة'); case 'checkbox': return t('Checkbox', 'خانة اختيار'); case 'whole': return t('Whole number', 'عدد صحيح'); case 'decimal': return t('Number', 'عدد'); case 'date': return t('Date', 'تاريخ'); case 'time': return t('Time', 'وقت'); case 'textLength': return t('Text length', 'طول النص'); case 'custom': return t('Custom formula', 'صيغة مخصصة'); default: return t('Any value', 'أي قيمة'); }
};
void parseRange; void MAXC; void isErr;
