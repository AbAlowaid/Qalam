// Reading a .pptx into a Minbar deck. Positions, sizes, text, colours, pictures, tables, basic charts, notes and transitions are kept.
// Placeholders inherit properties from their layout and master. Unsupported content and approximations are reported after opening.
import { NS, parseXml, kids, kid, path, descendants, num, readZipText, readRels } from '../../js/convert/core.js';
import * as M from './model.js';
import { readChart } from './chart.js';

const EMU = 12700, A_NS = NS.a;
const pt = v => num(v) / EMU;
const parseSafe = t => { try { return t ? parseXml(t) : null; } catch { return null; } };
const SAFE_URL = /^(https?:|mailto:|tel:)/i;
const MAX_UNZIPPED = 400e6, MAX_IMAGE = 40e6, MAX_PARTS = 6000;
const hexOk = c => (c && /^[0-9a-f]{6}$/i.test(c) ? '#' + c.toUpperCase() : null);

// ---- colour -----------------------------------------------------------------------------------------------------------------------
const rgbToHsl = (r, g, b) => { r /= 255; g /= 255; b /= 255; const mx = Math.max(r, g, b), mn = Math.min(r, g, b); let h = 0, s = 0; const l = (mx + mn) / 2; if (mx !== mn) { const d = mx - mn; s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn); h = mx === r ? (g - b) / d + (g < b ? 6 : 0) : mx === g ? (b - r) / d + 2 : (r - g) / d + 4; h /= 6; } return [h, s, l]; };
const hslToRgb = (h, s, l) => { if (s === 0) return [l * 255, l * 255, l * 255]; const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q; const f = t => { if (t < 0) t += 1; if (t > 1) t -= 1; return t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p; }; return [f(h + 1 / 3) * 255, f(h) * 255, f(h - 1 / 3) * 255]; };
function adjust(hexColor, el) {
  let [r, g, b] = M.hexToRgb(hexColor);
  const get = n => { const e = kid(el, n); return e ? num(e.getAttribute('val')) / 100000 : null; };
  const lm = get('lumMod'), lo = get('lumOff'), tint = get('tint'), sh = get('shade');
  if (lm !== null || lo !== null) { const hsl = rgbToHsl(r, g, b); hsl[2] = Math.min(1, Math.max(0, hsl[2] * (lm ?? 1) + (lo ?? 0))); [r, g, b] = hslToRgb(...hsl); }
  if (tint !== null) { r = 255 - (255 - r) * tint; g = 255 - (255 - g) * tint; b = 255 - (255 - b) * tint; }
  if (sh !== null) { r *= sh; g *= sh; b *= sh; }
  return M.rgbToHex(r, g, b);
}
const SYS = { windowText: '#000000', window: '#FFFFFF' };

// The theme's colours, with the master's map from "bg1 / tx1" to the scheme's own names.
function themeColors(theme, master, layout, slide) {
  const map = { dk1: '#000000', lt1: '#FFFFFF', dk2: '#44546A', lt2: '#E7E6E6', accent1: '#4472C4', accent2: '#ED7D31', accent3: '#A5A5A5', accent4: '#FFC000', accent5: '#5B9BD5', accent6: '#70AD47', hlink: '#0563C1', folHlink: '#954F72' };
  const cs = theme && descendants(theme, 'clrScheme')[0];
  if (cs) for (const c of cs.children) { const inner = c.firstElementChild; if (!inner) continue; const v = hexOk(inner.getAttribute('val')) || hexOk(inner.getAttribute('lastClr')) || SYS[inner.getAttribute('val')]; if (v) map[c.localName] = v; }
  const masterMap = kid(master, 'clrMap');
  const slideMap = kid(slide, 'clrMapOvr');
  const layoutMap = kid(layout, 'clrMapOvr');
  const cm = kid(slideMap, 'overrideClrMapping') ||
    (!kid(slideMap, 'masterClrMapping') && kid(layoutMap, 'overrideClrMapping')) || masterMap;
  const names = { bg1: 'lt1', tx1: 'dk1', bg2: 'lt2', tx2: 'dk2', accent1: 'accent1', accent2: 'accent2', accent3: 'accent3', accent4: 'accent4', accent5: 'accent5', accent6: 'accent6', hlink: 'hlink', folHlink: 'folHlink' };
  if (cm) for (const k of Object.keys(names)) names[k] = cm.getAttribute(k) || names[k];
  const out = { ...map };
  for (const k of Object.keys(names)) out[k] = map[names[k]] || map[k] || out[k];
  return out;
}
const fontsOf = theme => {
  const get = (tag, arabic = false) => {
    const f = theme && descendants(theme, tag)[0];
    const v = arabic
      ? kid(f, 'cs')?.getAttribute('typeface') || kids(f, 'font').find(x => x.getAttribute('script') === 'Arab')?.getAttribute('typeface')
      : kid(f, 'latin')?.getAttribute('typeface');
    return v && !/^\+/.test(v) ? v : '';
  };
  return { head: get('majorFont'), body: get('minorFont'), headAr: get('majorFont', true), bodyAr: get('minorFont', true) };
};

// ---- the package ---------------------------------------------------------------------------------------------------------------------
class Pkg {
  constructor(zip) { this.zip = zip; this.cache = new Map(); }
  async part(p) {
    if (!p) return { root: null, rels: new Map(), path: p };
    if (!this.cache.has(p)) this.cache.set(p, { root: parseSafe(await readZipText(this.zip, p)), rels: await readRels(this.zip, p), path: p });
    return this.cache.get(p);
  }
}

// ---- placeholders -------------------------------------------------------------------------------------------------------------------
const phOf = sp => descendants(sp, 'ph')[0] || null;
const phKind = ph => { const t = ph.getAttribute('type'); return t === 'ctrTitle' ? 'title' : t || (ph.getAttribute('idx') ? 'body' : 'body'); };
function matchPh(root, ph) {
  if (!root || !ph) return null;
  const idx = ph.getAttribute('idx'), kind = phKind(ph);
  const all = descendants(root, 'sp').filter(sp => phOf(sp));
  return all.find(sp => idx && phOf(sp).getAttribute('idx') === idx && phKind(phOf(sp)) === kind)
    || all.find(sp => phKind(phOf(sp)) === kind && (kind === 'title' || kind === 'subTitle' || !idx))
    || all.find(sp => idx && phOf(sp).getAttribute('idx') === idx)
    || null;
}
function xfrmOf(el) {
  const xf = el && (kid(kid(el, 'spPr'), 'xfrm') || kid(el, 'xfrm') || descendants(el, 'xfrm')[0]);
  if (!xf) return null;
  const off = kid(xf, 'off'), ext = kid(xf, 'ext');
  if (!off || !ext) return null;
  return { x: pt(off.getAttribute('x')), y: pt(off.getAttribute('y')), w: pt(ext.getAttribute('cx')), h: pt(ext.getAttribute('cy')), rot: num(xf.getAttribute('rot')) / 60000, fx: xf.getAttribute('flipH') === '1', fy: xf.getAttribute('flipV') === '1' };
}
function mapRect(r, groups) {
  let { x, y, w, h, rot, fx, fy } = r;
  for (const g of groups) {
    const sx = g.chW ? g.w / g.chW : 1, sy = g.chH ? g.h / g.chH : 1;
    const dx = ((x + w / 2 - g.chX) * sx - g.w / 2) * (g.fx ? -1 : 1);
    const dy = ((y + h / 2 - g.chY) * sy - g.h / 2) * (g.fy ? -1 : 1);
    const angle = g.rot * Math.PI / 180, cos = Math.cos(angle), sin = Math.sin(angle);
    w *= sx; h *= sy;
    x = g.x + g.w / 2 + dx * cos - dy * sin - w / 2;
    y = g.y + g.h / 2 + dx * sin + dy * cos - h / 2;
    rot = g.rot + (g.fx !== g.fy ? -rot : rot);
    fx = fx !== g.fx; fy = fy !== g.fy;
  }
  return { x, y, w, h, rot, fx, fy };
}

class Reader {
  constructor(pkg, theme, images, deckInfo) {
    this.pkg = pkg; this.theme = theme.colors; this.fonts = theme.fonts; this.images = images; this.info = deckInfo;
    this.notes = new Map(); this.imageIds = new Map(); this.tokens = [];
    this.rtlVotes = 0; this.ltrVotes = 0; this.arabic = 0; this.latin = 0;
  }
  note(key, en, ar) { if (!this.notes.has(key)) this.notes.set(key, { en, ar, n: 0 }); this.notes.get(key).n++; }

  // colour of a fill-bearing element (solidFill, or the first stop of a gradient)
  color(el, placeholder = this.theme.tx1) {
    if (!el) return null;
    let c = el.localName === 'solidFill' ? el.firstElementChild : null;
    if (el.localName === 'gradFill') { const gs = descendants(el, 'gs')[0]; c = gs ? gs.firstElementChild : null; }
    if (!c) return null;
    let hx = null;
    if (c.localName === 'srgbClr') hx = hexOk(c.getAttribute('val'));
    else if (c.localName === 'schemeClr') { const v = c.getAttribute('val'); hx = v === 'phClr' ? placeholder : this.theme[v] || null; }
    else if (c.localName === 'sysClr') hx = hexOk(c.getAttribute('lastClr')) || SYS[c.getAttribute('val')] || '#000000';
    if (!hx) return null;
    hx = adjust(hx, c);
    const alpha = kid(c, 'alpha');
    this.lastAlpha = alpha ? num(alpha.getAttribute('val')) / 100000 : 1;
    return hx;
  }
  token(hx) {
    if (!hx) return hx;
    const c = this.info.colors;
    for (const k of ['ink', 'accent', 'accent2', 'accent3', 'card', 'muted', 'bg']) if (c[k] === hx) return '@' + k;
    return hx;
  }
  fillOf(spPr, placeholder) {
    if (!spPr) return undefined;
    if (kid(spPr, 'noFill')) return null;
    const f = kid(spPr, 'solidFill') || kid(spPr, 'gradFill');
    if (kid(spPr, 'gradFill') && !kid(f, 'lin')) this.note('grad', 'Non-linear gradient fills were simplified to a single colour.', 'تم تبسيط التعبئة المتدرجة غير الخطية إلى لون واحد.');
    if (kid(spPr, 'blipFill')) this.note('blipfill', 'Pictures used as a shape\'s fill were not kept.', 'لم تُحفظ الصور المستخدمة كتعبئة للأشكال.');
    return f ? this.token(this.color(f, placeholder)) : undefined;
  }
  gradientOf(spPr, placeholder) {
    const gradient = kid(spPr, 'gradFill'), lin = kid(gradient, 'lin');
    if (!lin) return null;
    const stops = kids(kid(gradient, 'gsLst'), 'gs').slice(0, 64).flatMap(s => {
      const color = this.color({ localName: 'solidFill', firstElementChild: s.firstElementChild }, placeholder);
      return color ? [{ c: this.token(color), p: M.clamp(num(s.getAttribute('pos')) / 100000, 0, 1), a: M.clamp(this.lastAlpha, 0, 1) }] : [];
    }).sort((a, b) => a.p - b.p);
    const angle = ((num(lin.getAttribute('ang')) / 60000 % 360) + 360) % 360;
    return stops.length >= 2 ? { angle, stops } : null;
  }
  shapeFill(el) {
    if (!el) return undefined;
    const spPr = kid(el, 'spPr');
    this.lastAlpha = 1;
    const own = this.fillOf(spPr);
    if (own !== undefined) return { fill: own, alpha: this.lastAlpha, gradient: this.gradientOf(spPr) };
    const ref = path(el, 'style', 'fillRef');
    if (!ref) return undefined;
    const idx = num(ref.getAttribute('idx'));
    if (!idx) return { fill: null };
    const placeholder = this.color({ localName: 'solidFill', firstElementChild: ref.firstElementChild });
    const refAlpha = this.lastAlpha;
    const styleList = this.themeRoot && descendants(this.themeRoot, idx >= 1001 ? 'bgFillStyleLst' : 'fillStyleLst')[0];
    const style = styleList?.children[idx >= 1001 ? idx - 1001 : idx - 1];
    if (style) {
      const holder = { children: [style] };
      const fill = this.fillOf(holder, placeholder || undefined);
      if (fill !== undefined) return { fill, alpha: this.lastAlpha * refAlpha, gradient: this.gradientOf(holder, placeholder || undefined) };
    }
    return { fill: this.token(placeholder), alpha: refAlpha };
  }
  lineOf(spPr, style) {
    const ln = spPr && kid(spPr, 'ln');
    if (ln && kid(ln, 'noFill')) return null;
    const lr = style && kid(style, 'lnRef');
    const index = num(lr && lr.getAttribute('idx'));
    const placeholder = index > 0 ? this.color({ localName: 'solidFill', firstElementChild: lr.firstElementChild }) : null;
    const styles = this.themeRoot && descendants(this.themeRoot, 'lnStyleLst')[0];
    const themeLine = index > 0 ? styles?.children[index - 1] : null;
    if (!ln && !index) return lr ? null : undefined;
    const solid = kid(ln, 'solidFill') || kid(themeLine, 'solidFill');
    const c = this.token(this.color(solid, placeholder || undefined) || placeholder || (ln ? this.theme.tx1 : null));
    if (!c || !ln && kid(themeLine, 'noFill')) return null;
    const dash = kid(ln, 'prstDash') || kid(themeLine, 'prstDash');
    const dv = dash?.getAttribute('val') || '';
    return { c, w: Math.max(0.25, pt(ln?.getAttribute('w') || themeLine?.getAttribute('w') || 12700)), d: /dot/i.test(dv) ? 'dot' : /dash/i.test(dv) ? 'dash' : 'solid' };
  }

  // ---- text styles -------------------------------------------------------------------------------------------------------------
  lvlProps(lvlEl, into) {
    if (!lvlEl) return into;
    for (const a of ['marL', 'indent', 'algn', 'rtl']) if (lvlEl.hasAttribute(a)) into[a] = lvlEl.getAttribute(a);
    const sp = (n, k, tag) => { const e = path(lvlEl, n, tag); if (e) into[k] = [tag, num(e.getAttribute('val'))]; };
    sp('lnSpc', 'lnSpc', 'spcPct'); sp('spcBef', 'spcBef', 'spcPts'); sp('spcAft', 'spcAft', 'spcPts'); sp('spcBef', 'spcBefPct', 'spcPct');
    const bn = kid(lvlEl, 'buNone'), bc = kid(lvlEl, 'buChar'), ba = kid(lvlEl, 'buAutoNum');
    if (bn) into.bu = null; else if (bc) into.bu = { char: bc.getAttribute('char') || '•' }; else if (ba) into.bu = { auto: ba.getAttribute('type') || 'arabicPeriod' };
    const d = kid(lvlEl, 'defRPr');
    if (d) this.runProps(d, into);
    return into;
  }
  runProps(rPr, into) {
    if (!rPr) return into;
    if (rPr.hasAttribute('sz')) into.sz = num(rPr.getAttribute('sz')) / 100;
    if (rPr.hasAttribute('b')) into.b = rPr.getAttribute('b') === '1';
    if (rPr.hasAttribute('i')) into.i = rPr.getAttribute('i') === '1';
    if (rPr.hasAttribute('u')) into.u = rPr.getAttribute('u') !== 'none';
    if (rPr.hasAttribute('strike')) into.s = rPr.getAttribute('strike') !== 'noStrike';
    const f = kid(rPr, 'solidFill'); if (f) { const c = this.color(f); if (c) into.c = c; }
    const hl = kid(rPr, 'highlight'); if (hl) { const c = this.color({ localName: 'solidFill', firstElementChild: hl.firstElementChild }); if (c) into.h = c; }
    const lat = kid(rPr, 'latin'), cs = kid(rPr, 'cs');
    if (lat && lat.getAttribute('typeface')) into.latin = lat.getAttribute('typeface');
    if (cs && cs.getAttribute('typeface')) into.cs = cs.getAttribute('typeface');
    return into;
  }
  // The styles that apply to a paragraph at a level, lowest priority first.
  styleFor(chain, lvl) {
    const out = {};
    for (const root of chain) {
      if (!root) continue;
      if (root.localName === 'pPr') {
        if (num(root.getAttribute('lvl')) === lvl) this.lvlProps(root, out);
      } else if (root.localName === 'fontRef') {
        const index = root.getAttribute('idx');
        if (index === 'major' || index === 'minor') {
          out.latin = index === 'major' ? '+mj-lt' : '+mn-lt';
          out.cs = index === 'major' ? '+mj-cs' : '+mn-cs';
        }
        const c = this.color({ localName: 'solidFill', firstElementChild: root.firstElementChild });
        if (c) out.c = c;
      } else {
        this.lvlProps(kid(root, 'defPPr'), out);
        this.lvlProps(kid(root, 'lvl' + (lvl + 1) + 'pPr'), out);
      }
    }
    return out;
  }
  fontName(raw, rtlText) {
    if (!raw) return '';
    if (/^\+m[jn]/.test(raw)) {
      const key = raw.startsWith('+mj') ? 'head' : 'body';
      const family = M.cleanFont(rtlText ? this.fonts[key + 'Ar'] || this.fonts[key] : this.fonts[key]);
      return family && family !== this.info[key] ? family : '@' + key;
    }
    void rtlText;
    return M.cleanFont(raw) || '';
  }

  // ---- text ---------------------------------------------------------------------------------------------------------------------
  // Read a txBody into model text. `chain` is the list of lstStyle-like elements from the master down to the shape itself.
  text(txBody, chain, base = {}, inheritedBodies = []) {
    const bodyPr = [kid(txBody, 'bodyPr'), ...inheritedBodies].filter(Boolean);
    const own = kid(txBody, 'lstStyle');
    const paras = [];
    let top = null;
    const full = [...chain, own];
    for (const p of kids(txBody, 'p')) {
      const pPr = kid(p, 'pPr');
      const lvl = Math.min(8, Math.max(0, num(pPr && pPr.getAttribute('lvl'))));
      const st = this.styleFor(full, lvl);
      if (pPr) this.lvlProps(pPr, st);
      const runs = [];
      let text = '';
      for (const c of p.children) {
        if (c.localName === 'r' || c.localName === 'fld') {
          if (c.localName === 'fld' && kid(c, 'rPr') === null && !kid(c, 't')) continue;
          const t = (kid(c, 't') || {}).textContent || '';
          if (!t) continue;
          runs.push({ t, rPr: kid(c, 'rPr') });
          text += t;
        } else if (c.localName === 'br') { runs.push({ t: '\n', rPr: kid(c, 'rPr') }); text += '\n'; }
      }
      const end = kid(p, 'endParaRPr');
      const arabic = /[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF]/.test(text);
      if (arabic) this.arabic++; else if (/[A-Za-z]/.test(text)) this.latin++;
      const strong = M.firstStrong(text);
      const explicit = st.rtl === '1' ? 'rtl' : st.rtl === '0' ? 'ltr' : null;
      if (text.trim()) { if (explicit === 'rtl' || (strong === 'rtl')) this.rtlVotes++; else this.ltrVotes++; } // a template's default rtl=0 does not outvote Arabic text
      const mp = { r: [] };
      // direction: only written when it differs from what the text itself would give
      const eff = explicit || strong || null;
      if (explicit && text.trim() && strong && explicit !== strong) mp.dir = explicit;
      else if (explicit && !text.trim()) mp.dir = explicit;
      const dirNow = mp.dir || strong || explicit || this.info.dir;
      const a = st.algn;
      if (a === 'ctr') mp.al = 'center'; else if (a === 'just' || a === 'dist' || a === 'justLow') mp.al = 'just';
      else if (a === 'l') mp.al = dirNow === 'rtl' ? 'end' : null; else if (a === 'r') mp.al = dirNow === 'rtl' ? null : 'end';
      if (!mp.al) delete mp.al;
      if (st.bu && (st.bu.char || st.bu.auto)) {
        mp.bu = st.bu.auto ? ({ arabicIndicPeriod: 'anum', arabicIndicParenR: 'anum', alphaLcPeriod: 'alpha', alphaUcPeriod: 'alpha', alphaLcParenR: 'alpha', alphaUcParenR: 'alpha', romanLcPeriod: 'roman', romanUcPeriod: 'roman' }[st.bu.auto] || 'num') : (/[–—-]/.test(st.bu.char) ? 'dash' : 'dot');
      }
      if (lvl) mp.lv = lvl;
      if (st.lnSpc && st.lnSpc[0] === 'spcPct') { const v = st.lnSpc[1] / 100000; if (Math.abs(v - 1) > 0.02 && v > 0.3 && v < 6) mp.ls = Math.round(v * 100) / 100; }
      if (st.spcBef && st.spcBef[0] === 'spcPts' && st.spcBef[1] > 0) mp.sb = st.spcBef[1] / 100;
      if (st.spcAft && st.spcAft[0] === 'spcPts' && st.spcAft[1] > 0) mp.sa = st.spcAft[1] / 100;
      void eff;
      // paragraph defaults for this paragraph from the chain, then each run on top of them
      const paraDef = { ...st };
      if (end && !runs.length) this.runProps(end, paraDef);
      for (const r of runs) {
        const rs = { ...st };
        if (r.rPr) this.runProps(r.rPr, rs);
        const rtlRun = /[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF]/.test(r.t);
        const fam = rtlRun ? (rs.cs || rs.latin) : (rs.latin || rs.cs);
        const mr = {
          t: r.t,
          _z: rs.sz || base.z || 18,
          _b: rs.b ?? base.b ?? false,
          _i: rs.i ?? base.i ?? false,
          _c: rs.c || base.c || '@ink',
          _f: this.fontName(fam, rtlRun) || base.f || '',
        };
        if (rs.u) mr.u = true; if (rs.s) mr.s = true; if (rs.h) mr.h = this.token(rs.h);
        const link = r.rPr && kid(r.rPr, 'hlinkClick');
        if (link) { const rid = link.getAttributeNS(NS.r, 'id') || link.getAttribute('r:id'); const rel = rid && this.slideRels && this.slideRels.get(rid); if (rel && rel.external && SAFE_URL.test(rel.target)) mr.a = rel.target; }
        mp.r.push(mr);
      }
      if (!top && (runs.length || !text)) top = { ...paraDef, hasText: !!text.trim() };
      if (text.trim() && (!top || !top.hasText)) top = { ...paraDef, hasText: true };
      paras.push(mp);
    }
    const t = top || {};
    const rtlText = /[\u0600-\u06FF]/.test(paras.map(p => p.r.map(r => r.t).join('')).join(''));
    const tx = { p: paras, va: 't', ins: [7.2, 3.6, 7.2, 3.6], fit: false, z: t.sz || base.z || 18, c: this.token(t.c) || base.c || '@ink', f: this.fontName(rtlText ? t.cs || t.latin : t.latin || t.cs, rtlText) || base.f || '', b: t.b ?? base.b ?? false, i: t.i ?? base.i ?? false };
    // runs only carry what differs from the object's own text style
    for (const p of paras) for (const r of p.r) {
      if (r._z && Math.abs(r._z - tx.z) > 0.01) r.z = r._z;
      if (r._b != null && !!r._b !== tx.b) r.b = !!r._b;
      if (r._i != null && !!r._i !== tx.i) r.i = !!r._i;
      const c = this.token(r._c); if (r._c && c !== tx.c) r.c = c;
      if (r._f !== tx.f) r.f = r._f || '@body';
      delete r._z; delete r._b; delete r._i; delete r._c; delete r._f;
    }
    if (bodyPr.length) {
      const attr = n => bodyPr.find(p => p.hasAttribute(n))?.getAttribute(n);
      const ins = (n, d) => attr(n) != null ? pt(attr(n)) : d;
      tx.ins = [ins('lIns', 7.2), ins('tIns', 3.6), ins('rIns', 7.2), ins('bIns', 3.6)];
      const an = attr('anchor'); if (an) tx.va = an === 'ctr' ? 'm' : an === 'b' ? 'b' : 't';
      const autoFit = bodyPr.find(p => kid(p, 'normAutofit') || kid(p, 'noAutofit') || kid(p, 'spAutoFit'));
      tx.fit = !!kid(autoFit, 'normAutofit');
      if (attr('vert') && attr('vert') !== 'horz') this.note('vert', 'Vertical text was shown horizontally.', 'عُرض النص العمودي أفقياً.');
    }
    return tx;
  }

  // ---- shapes -------------------------------------------------------------------------------------------------------------------
  async shapes(tree, ctx, groups, out) {
    for (const el of tree.children) {
      const n = el.localName;
      if (n === 'grpSp') {
        const xf = kid(kid(el, 'grpSpPr'), 'xfrm');
        const off = kid(xf, 'off'), ext = kid(xf, 'ext'), co = kid(xf, 'chOff'), ce = kid(xf, 'chExt');
        if (!xf) continue;
        const g = { x: pt(off && off.getAttribute('x')), y: pt(off && off.getAttribute('y')), w: pt(ext && ext.getAttribute('cx')), h: pt(ext && ext.getAttribute('cy')), chX: pt(co && co.getAttribute('x')), chY: pt(co && co.getAttribute('y')), chW: pt(ce && ce.getAttribute('cx')), chH: pt(ce && ce.getAttribute('cy')), rot: num(xf.getAttribute('rot')) / 60000, fx: xf.getAttribute('flipH') === '1', fy: xf.getAttribute('flipV') === '1' };
        if (g.chW && g.chH && Math.abs(g.w / g.chW - g.h / g.chH) > 0.01) {
          this.note('group-scale', 'Some stretched groups may have slightly different shapes.', 'قد تختلف أشكال بعض المجموعات الممدّدة قليلاً.');
        }
        await this.shapes(el, ctx, [g, ...groups], out);
      } else if (n === 'sp' || n === 'cxnSp') this.shape(el, ctx, groups, out);
      else if (n === 'pic') await this.picture(el, ctx, groups, out);
      else if (n === 'graphicFrame') await this.frame(el, ctx, groups, out);
      else if (n === 'AlternateContent') { const fb = kid(el, 'Fallback') || kid(el, 'Choice'); if (fb) await this.shapes(fb, ctx, groups, out); }
    }
  }
  meta(el) { const nv = descendants(el, 'cNvPr')[0]; return { name: nv ? (nv.getAttribute('name') || '') : '', alt: nv ? (nv.getAttribute('descr') || '') : '' }; }
  shape(el, ctx, groups, out) {
    const meta = this.meta(el);
    if (/^mb:/.test(meta.name)) { if (meta.name === 'mb:footer') ctx.footerText = el.textContent.trim(); else if (meta.name === 'mb:num') ctx.footerNum = true; return; }
    const spPr = kid(el, 'spPr'), style = kid(el, 'style');
    const ph = phOf(el);
    const kind = ph ? phKind(ph) : null;
    if (kind === 'sldNum') { ctx.footerNum = true; return; }
    if (kind === 'ftr') { const t = el.textContent.trim(); if (t) ctx.footerText = t; return; }
    if (kind === 'dt' || kind === 'hdr') return;
    const lay = ph ? matchPh(ctx.layoutRoot, ph) : null, mas = ph ? matchPh(ctx.masterRoot, ph) : null;
    let xf = spPr && kid(spPr, 'xfrm') ? xfrmOf(el) : null;
    if (!xf && ph) xf = xfrmOf(lay) || xfrmOf(mas);
    if (!xf) return;
    const r = mapRect(xf, groups);
    const geom = kid(spPr, 'prstGeom'), prst = geom ? geom.getAttribute('prst') : (kid(spPr, 'custGeom') ? 'custom' : 'rect');
    const lineShape = el.localName === 'cxnSp' || prst === 'line' || prst === 'straightConnector1' || /^(bent|curved)Connector/.test(prst || '');
    const { fill, alpha: fillAlpha, gradient } = this.shapeFill(el) || this.shapeFill(lay) || this.shapeFill(mas) || { fill: null };
    let line = this.lineOf(spPr, style);
    if (line === undefined && lay) line = this.lineOf(kid(lay, 'spPr'), kid(lay, 'style'));
    if (line === undefined && mas) line = this.lineOf(kid(mas, 'spPr'), kid(mas, 'style'));
    if (line === undefined) line = null;
    if (lineShape) {
      const ln = spPr && kid(spPr, 'ln');
      const e = n => { const v = ln && kid(ln, n) && kid(ln, n).getAttribute('type'); return v === 'oval' ? 'dot' : v && v !== 'none' ? 'arrow' : 'none'; };
      if (/Connector/.test(prst) && prst !== 'straightConnector1') this.note('conn', 'Bent and curved connectors were drawn as straight lines.', 'رُسمت الموصلات المنحنية والمنكسرة كخطوط مستقيمة.');
      out.push(M.lineObj(r.x, r.y, r.w, r.h, { ln: line || { c: '@ink', w: 1, d: 'solid' }, hd: e('headEnd'), tl: e('tailEnd'), fx: r.fx, fy: r.fy, rot: r.rot, ...meta }));
      return;
    }
    const txBody = kid(el, 'txBody');
    const hasText = !!(txBody && txBody.textContent.trim());
    if (!ph && !fill && !line && !hasText) return;
    // text style chain: master styles, then the master's and the layout's placeholder, then the shape's own list
    const styleName = kind === 'title' ? 'titleStyle' : ph ? 'bodyStyle' : 'otherStyle';
    const inherited = [mas, lay].map(p => kid(p, 'txBody'));
    const chain = [this.defaultTextStyle, kid(this.masterStyle, styleName)];
    for (const body of inherited) {
      chain.push(kid(body, 'lstStyle'), ...kids(body, 'p').map(p => kid(p, 'pPr')));
    }
    chain.push(kid(style, 'fontRef'));
    const inheritedBodies = inherited.reverse().map(p => kid(p, 'bodyPr'));
    const nv = path(el, 'nvSpPr', 'cNvSpPr');
    const isBox = !ph && (nv && nv.getAttribute('txBox') === '1' || !fill && !line);
    let tx;
    if (txBody) {
      tx = this.text(txBody, chain, { c: ph || !fill ? this.token(this.theme.tx1) : '@white', f: this.fontName('+mn-lt'), z: kind === 'title' ? 40 : 18 }, inheritedBodies);
    } else tx = M.makeText('', { z: 18, c: '@ink' });
    // PowerPoint's default for text without a stated colour is the theme's text colour; ours is the same token
    if (!tx.c) tx.c = '@ink';
    const common = { ...meta, rot: r.rot || 0, fx: r.fx, fy: r.fy };
    let o;
    if (ph || isBox || (prst === 'rect' && !fill && !line)) {
      o = M.textBox(r.x, r.y, r.w, r.h, [''], { ...common });
      o.tx = tx; o.fill = fill || null; o.ln = line || null;
      if (ph) { o.ph = kind === 'title' ? 'title' : kind === 'subTitle' ? 'sub' : (ph.getAttribute('idx') === '1' || kind === 'body' || kind === 'obj') ? (ctx.bodyUsed ? 'body2' : 'body') : 'body2'; if (o.ph === 'body') ctx.bodyUsed = true; }
    } else {
      let shape = M.PRST_TO_SHAPE[prst];
      if (!shape) { this.note('prst', 'Some shapes were drawn as rectangles.', 'رُسمت بعض الأشكال كمستطيلات.'); shape = 'rect'; }
      o = M.shapeObj(shape, r.x, r.y, r.w, r.h, { ...common, fill: fill || null, ln: line || null });
      o.tx = tx;
      if (M.SHAPES[shape].adj != null && geom) { const gd = descendants(geom, 'gd')[0]; const m = gd && /val\s+(-?\d+)/.exec(gd.getAttribute('fmla') || ''); if (m && shape === 'round') o.adj = M.clamp(+m[1] / 100000, 0, 0.5); }
    }
    if (gradient) o.gradient = gradient;
    else if (fillAlpha != null && fillAlpha < 1 && fill) o.fa = fillAlpha;
    if (kid(spPr, 'effectLst') && kid(kid(spPr, 'effectLst'), 'outerShdw')) o.shd = true;
    out.push(o);
  }
  async picture(el, ctx, groups, out) {
    const meta = this.meta(el);
    const blip = descendants(el, 'blip')[0];
    const rid = blip && (blip.getAttributeNS(NS.r, 'embed') || blip.getAttribute('r:embed'));
    const rel = rid && ctx.rels.get(rid);
    const xf = xfrmOf(el);
    if (!rel || !xf) return;
    const r = mapRect(xf, groups);
    const id = await this.image(rel.target);
    if (!id) return;
    const sr = descendants(el, 'srcRect')[0];
    const crop = sr ? { l: num(sr.getAttribute('l')) / 100000, t: num(sr.getAttribute('t')) / 100000, r: num(sr.getAttribute('r')) / 100000, b: num(sr.getAttribute('b')) / 100000 } : null;
    const geom = kid(kid(el, 'spPr'), 'prstGeom'), prst = geom ? geom.getAttribute('prst') : 'rect';
    const o = M.imageObj(id, r.x, r.y, r.w, r.h, { ...meta, rot: r.rot || 0, fx: r.fx, fy: r.fy, mask: prst === 'ellipse' ? 'ellipse' : prst === 'roundRect' ? 'round' : 'rect' });
    const alpha = kid(blip, 'alphaModFix');
    if (alpha) o.op = M.clamp(num(alpha.getAttribute('amt'), 100000) / 100000, 0, 1);
    if (crop && (crop.l > 0 || crop.t > 0 || crop.r > 0 || crop.b > 0)) o.crop = { l: Math.max(0, crop.l), t: Math.max(0, crop.t), r: Math.max(0, crop.r), b: Math.max(0, crop.b) };
    const ln = this.lineOf(kid(el, 'spPr'), null);
    if (ln) o.ln = ln;
    out.push(o);
  }
  // A picture part -> an id in the image registry. Unsupported or damaged pictures are skipped and counted.
  async image(target) {
    if (this.imageIds.has(target)) return this.imageIds.get(target);
    this.imageIds.set(target, null);
    const f = this.pkg.zip.file(target);
    if (!f) return null;
    const bytes = await f.async('uint8array');
    if (bytes.length > MAX_IMAGE) { this.note('bigimg', 'Some very large pictures were left out.', 'تُركت بعض الصور الكبيرة جداً.'); return null; }
    const type = sniff(bytes);
    if (!type) { this.note('imgfmt', 'Pictures in formats browsers cannot show (such as EMF, WMF or TIFF) were left out.', 'تُركت الصور بصيغ لا تعرضها المتصفحات (مثل EMF وWMF وTIFF).'); return null; }
    let blob = new Blob([bytes], { type });
    let dims = await decodeSize(blob);
    if (!dims) { this.note('imgbad', 'Some pictures could not be read.', 'تعذّرت قراءة بعض الصور.'); return null; }
    const id = 'i' + M.uid();
    this.images.put(id, blob, dims.w, dims.h);
    this.imageIds.set(target, id);
    return id;
  }
  async frame(el, ctx, groups, out) {
    const meta = this.meta(el);
    const xf = xfrmOf(el);
    const tbl = descendants(el, 'tbl')[0];
    if (!xf) return;
    const r = mapRect(xf, groups);
    if (!tbl) {
      const uri = (descendants(el, 'graphicData')[0] || { getAttribute: () => '' }).getAttribute('uri') || '';
      if (/chart/i.test(uri)) {
        const ref = descendants(el, 'chart')[0];
        const rid = ref && (ref.getAttributeNS(NS.r, 'id') || ref.getAttribute('r:id'));
        const rel = ctx.rels.get(rid);
        const part = rel && !rel.external ? await this.pkg.part(rel.target) : null;
        const chart = part && readChart(part.root, f => this.token(this.color(f)), ['accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6'].map(k => this.token(this.theme[k])));
        if (chart) {
          out.push(M.chartObj(chart, r.x, r.y, r.w, r.h, { ...meta, rot: r.rot }));
          this.note('chart-style', 'Supported charts retain their data and can be edited. Their appearance may differ.', 'تحتفظ المخططات المدعومة ببياناتها ويمكن تعديلها. قد يختلف مظهرها.');
          return;
        }
        this.note('chart', 'Unsupported charts or charts without cached data were left as empty frames.', 'تُركت المخططات غير المدعومة أو التي لا تحتوي على بيانات مخزّنة كإطارات فارغة.');
      }
      else if (/diagram/i.test(uri)) this.note('smartart', 'SmartArt graphics were not kept.', 'لم تُحفظ رسومات SmartArt.');
      else this.note('embed', 'Some embedded content was not kept.', 'لم يُحفظ بعض المحتوى المضمّن.');
      out.push(M.shapeObj('rect', r.x, r.y, r.w, r.h, { ...meta, name: meta.name || 'Not kept', fill: '@card', ln: { c: '@line', w: 1.5, d: 'dash' }, tx: M.makeText('', { z: 16, c: '@muted', va: 'm' }) }));
      return;
    }
    const cols = kids(kid(tbl, 'tblGrid'), 'gridCol').map(g => pt(g.getAttribute('w')));
    const trs = kids(tbl, 'tr');
    if (!cols.length || !trs.length) return;
    const nC = Math.min(30, cols.length), nR = Math.min(60, trs.length);
    if (nC < cols.length || nR < trs.length) this.note('table-size', 'Some tables were limited to 60 rows and 30 columns.', 'اقتُصرت بعض الجداول على ٦٠ صفاً و٣٠ عموداً.');
    const tb = M.tableObj(nR, nC, r.x, r.y, cols.reduce((a, b) => a + b, 0) * (r.w / (cols.reduce((a, b) => a + b, 0) || 1)), r.h, { ...meta });
    const sx = r.w / (cols.reduce((a, b) => a + b, 0) || r.w);
    const totalHeight = trs.reduce((sum, t) => sum + pt(t.getAttribute('h')), 0);
    const sy = totalHeight ? r.h / totalHeight : 1;
    tb.cw = cols.slice(0, nC).map(c => c * sx); tb.rh = trs.slice(0, nR).map(t => Math.max(8, pt(t.getAttribute('h')) * sy));
    tb.rot = r.rot;
    tb.w = tb.cw.reduce((a, b) => a + b, 0); tb.h = tb.rh.reduce((a, b) => a + b, 0);
    const tp = kid(tbl, 'tblPr');
    tb.hdr = !!(tp && tp.getAttribute('firstRow') === '1'); tb.band = !!(tp && tp.getAttribute('bandRow') === '1');
    trs.slice(0, nR).forEach((tr, ri) => {
      const tcs = kids(tr, 'tc');
      for (let ci = 0; ci < nC; ci++) {
        const tc = tcs[ci], cell = tb.rows[ri][ci];
        if (!tc) { cell.merged = true; continue; }
        if (tc.getAttribute('hMerge') === '1' || tc.getAttribute('vMerge') === '1') { cell.merged = true; continue; }
        cell.cs = Math.max(1, Math.round(num(tc.getAttribute('gridSpan'), 1))); cell.rs = Math.max(1, Math.round(num(tc.getAttribute('rowSpan'), 1)));
        const pr = kid(tc, 'tcPr');
        if (pr) {
          const f = this.token(this.color(kid(pr, 'solidFill')));
          if (f) cell.fill = f;
          if (kid(pr, 'noFill')) cell.noFill = true;
          const an = pr.getAttribute('anchor');
          if (an) cell.va = an === 'ctr' ? 'm' : an === 'b' ? 'b' : 't';
          cell.ins = ['marL', 'marT', 'marR', 'marB'].map((attr, i) => pr.hasAttribute(attr) ? pt(pr.getAttribute(attr)) : M.TABLE_INSETS[i]);
        }
        const txb = kid(tc, 'txBody');
        if (txb) {
          const defaults = M.tableCellStyle(tb, cell, ri);
          const tx = this.text(txb, [], defaults);
          cell.p = tx.p;
          cell.style = { z: tx.z, c: tx.c, f: tx.f, b: tx.b, i: tx.i };
        }
      }
    });
    out.push(tb);
  }
}

function sniff(b) {
  if (b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4E && b[3] === 0x47) return 'image/png';
  if (b[0] === 0xFF && b[1] === 0xD8) return 'image/jpeg';
  if (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46) return 'image/gif';
  if (b[0] === 0x42 && b[1] === 0x4D) return 'image/bmp';
  if (b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 && b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50) return 'image/webp';
  return '';
}
async function decodeSize(blob) {
  const url = URL.createObjectURL(blob);
  try {
    return await new Promise(res => { const i = new Image(); i.onload = () => res({ w: i.naturalWidth || 1, h: i.naturalHeight || 1 }); i.onerror = () => res(null); i.src = url; });
  } finally { URL.revokeObjectURL(url); }
}

const TRANS = { fade: 'fade', push: 'push', wipe: 'wipe', zoom: 'zoom', cover: 'cover', pull: 'cover', split: 'wipe', dissolve: 'fade', randomBar: 'wipe' };
function transitionOf(root) {
  const t = descendants(root, 'transition')[0];
  if (!t) return { type: null };
  for (const c of t.children) { if (TRANS[c.localName]) return { type: TRANS[c.localName] }; }
  return { type: null, unknown: t.children.length > 0 };
}
const bgOf = (rd, bgEl) => {
  if (!bgEl) return undefined;
  const pr = kid(bgEl, 'bgPr');
  const ref = kid(bgEl, 'bgRef');
  const index = num(ref && ref.getAttribute('idx'));
  const placeholder = ref && rd.color({ localName: 'solidFill', firstElementChild: ref.firstElementChild });
  const styleList = rd.themeRoot && descendants(rd.themeRoot, index >= 1001 ? 'bgFillStyleLst' : 'fillStyleLst')[0];
  const style = ref && styleList && styleList.children[index >= 1001 ? index - 1001 : index - 1];
  const g = kid(pr, 'gradFill') || (style && style.localName === 'gradFill' ? style : null);
  if (g) {
    const stops = descendants(g, 'gs').map(s => rd.color({ localName: 'solidFill', firstElementChild: s.firstElementChild }, placeholder || rd.theme.bg1)).filter(Boolean);
    const lin = kid(g, 'lin');
    const ang = lin ? (num(lin.getAttribute('ang')) / 60000 + 90) % 360 : 180;
    if (stops.length >= 2) return { g: [rd.token(stops[0]), rd.token(stops[stops.length - 1]), Math.round(ang)] };
  }
  const f = kid(pr, 'solidFill') || (style && style.localName === 'solidFill' ? style : null);
  const c = f ? rd.color(f, placeholder || rd.theme.bg1) : placeholder;
  return c ? { c: rd.token(c) } : undefined;
};

export async function readPptx(bytes, JSZip, images, { lang = 'en' } = {}) {
  const zip = await JSZip.loadAsync(bytes);
  const names = Object.keys(zip.files);
  if (names.length > MAX_PARTS) throw new Error('Too many parts');
  let total = 0;
  for (const n of names) { const f = zip.files[n]; const sz = f && f._data && f._data.uncompressedSize; if (sz) total += sz; }
  if (total > MAX_UNZIPPED) throw new Error('Too large when unpacked');
  const pkg = new Pkg(zip);
  const pres = await pkg.part('ppt/presentation.xml');
  if (!pres.root) throw new Error('Not a presentation');
  const sz = descendants(pres.root, 'sldSz')[0];
  const snap = v => { const r = Math.round(v * 100) / 100; return Math.abs(r - Math.round(r)) < 0.05 ? Math.round(r) : r; }; // 12191695 EMU is the 13.333 in slide: 960 pt
  const W = sz ? snap(pt(sz.getAttribute('cx'))) : 960, H = sz ? snap(pt(sz.getAttribute('cy'))) : 540;
  const masterRid = descendants(pres.root, 'sldMasterId')[0];
  const masterPath = masterRid && pres.rels.get(masterRid.getAttribute('r:id') || masterRid.getAttributeNS(NS.r, 'id'));
  const master = await pkg.part(masterPath && masterPath.target);
  const themeRel = [...master.rels.values()].find(r => /theme$/.test(r.type));
  const themePart = await pkg.part(themeRel && themeRel.target);
  const colors = themeColors(themePart.root, master.root);
  const fonts = fontsOf(themePart.root);
  const info = { dir: pres.root.getAttribute('rtl') === '1' ? 'rtl' : lang === 'ar' ? 'rtl' : 'ltr', colors: {} };
  const deck = M.newDeck({ lang });
  deck.size = [Math.min(3000, Math.max(144, W)), Math.min(3000, Math.max(144, H))];
  const mix = (a, b, k) => M.mix(a, b, k);
  const th = { bg: colors.bg1, ink: colors.tx1, muted: colors.tx2 && M.contrastRatio(colors.tx2, colors.bg1) >= 3 ? colors.tx2 : mix(colors.tx1, colors.bg1, 0.45), card: colors.bg2 || mix(colors.bg1, colors.tx1, 0.06), accent: colors.accent1, accent2: colors.accent2, accent3: colors.accent3, line: mix(colors.bg1, colors.tx1, 0.18) };
  deck.colors = th; info.colors = th;
  deck.head = (fonts.head && M.cleanFont(fonts.head)) || deck.head; deck.body = (fonts.body && M.cleanFont(fonts.body)) || deck.body;
  info.head = deck.head; info.body = deck.body;
  deck.deco = 'none';
  const rd = new Reader(pkg, { colors, fonts }, images, info);
  rd.defaultTextStyle = kid(pres.root, 'defaultTextStyle');
  const ids = descendants(pres.root, 'sldId');
  if (ids.length > M.MAX_SLIDES) rd.note('many', `Only the first ${M.MAX_SLIDES} slides were opened.`, `فُتحت أول ${M.MAX_SLIDES} شريحة فقط.`);
  let footerNum = false, footerText = '', anyTiming = false, unknownTrans = false;
  for (const sid of ids.slice(0, M.MAX_SLIDES)) {
    const rel = pres.rels.get(sid.getAttribute('r:id') || sid.getAttributeNS(NS.r, 'id'));
    if (!rel) continue;
    const sl = await pkg.part(rel.target);
    if (!sl.root) { rd.note('badslide', 'A slide could not be read.', 'تعذّرت قراءة شريحة.'); continue; }
    const layRel = [...sl.rels.values()].find(r => /slideLayout$/.test(r.type));
    const lay = await pkg.part(layRel && layRel.target);
    const ownMasterRel = [...lay.rels.values()].find(r => /slideMaster$/.test(r.type) && !r.external);
    const ownMaster = ownMasterRel ? await pkg.part(ownMasterRel.target) : master;
    const ownThemeRel = [...ownMaster.rels.values()].find(r => /theme$/.test(r.type) && !r.external);
    const ownTheme = ownThemeRel ? await pkg.part(ownThemeRel.target) : themePart;
    rd.themeRoot = ownTheme.root;
    rd.theme = themeColors(ownTheme.root, ownMaster.root, lay.root, sl.root);
    rd.fonts = fontsOf(ownTheme.root);
    rd.masterStyle = kid(ownMaster.root, 'txStyles');
    rd.slideRels = sl.rels;
    const ctx = { rels: sl.rels, layoutRoot: lay.root, masterRoot: ownMaster.root, footerNum: false, footerText: '', bodyUsed: false };
    const slide = M.newSlide('blank', deck);
    slide.objs = [];
    // what the layout and master draw behind every slide (logos, bands), kept as locked background objects
    const showMaster = sl.root.getAttribute('showMasterSp') !== '0' && !(lay.root && lay.root.getAttribute('showMasterSp') === '0');
    const back = [];
    if (showMaster) {
      for (const [root, relsOf] of [[ownMaster.root, ownMaster.rels], [lay.root, lay.rels]]) {
        const tree = root && path(kid(root, 'cSld'), 'spTree');
        if (!tree) continue;
        const keep = [...tree.children].filter(c => (c.localName === 'sp' && !phOf(c)) || c.localName === 'pic' || c.localName === 'grpSp' || c.localName === 'cxnSp');
        const holder = { children: keep };
        const sub = { rels: relsOf, layoutRoot: null, masterRoot: null, footerNum: false, footerText: '' };
        const saved = rd.slideRels; rd.slideRels = relsOf;
        await rd.shapes(holder, sub, [], back);
        rd.slideRels = saved;
      }
      for (const o of back.slice(0, 40)) { o.lock = true; o.name = o.name || 'Background'; }
    }
    const tree = path(kid(sl.root, 'cSld'), 'spTree');
    const objs = [];
    if (tree) await rd.shapes(tree, ctx, [], objs);
    slide.objs = [...back.slice(0, 40), ...objs].slice(0, M.MAX_OBJS);
    if (ctx.footerNum) footerNum = true;
    if (ctx.footerText) footerText = ctx.footerText;
    // background: the slide's own, else the layout's, else the master's
    const cs = kid(sl.root, 'cSld');
    const bg = bgOf(rd, kid(cs, 'bg')) || bgOf(rd, lay.root && kid(kid(lay.root, 'cSld'), 'bg')) || bgOf(rd, ownMaster.root && kid(kid(ownMaster.root, 'cSld'), 'bg')) || { c: rd.token(rd.theme.bg1) };
    if (bg && !(bg.c && bg.c === '@bg')) slide.bg = bg;
    slide.hide = sl.root.getAttribute('show') === '0';
    const tr = transitionOf(sl.root);
    if (tr.type) slide.trans = tr.type; else if (tr.unknown) unknownTrans = true;
    if (descendants(sl.root, 'timing')[0] && descendants(sl.root, 'timing')[0].getElementsByTagNameNS('*', 'anim').length + descendants(sl.root, 'timing')[0].getElementsByTagNameNS('*', 'animEffect').length + descendants(sl.root, 'timing')[0].getElementsByTagNameNS('*', 'set').length > 0) anyTiming = true;
    if (descendants(sl.root, 'videoFile')[0] || descendants(sl.root, 'audioFile')[0] || descendants(sl.root, 'wavAudioFile')[0]) rd.note('media', 'Audio and video were not kept.', 'لم يُحفظ الصوت والفيديو.');
    // notes
    const nRel = [...sl.rels.values()].find(r => /notesSlide$/.test(r.type));
    if (nRel) {
      const np = await pkg.part(nRel.target);
      const sp = np.root && descendants(np.root, 'sp').find(s => { const p = phOf(s); return p && p.getAttribute('type') === 'body'; });
      const body = sp && kid(sp, 'txBody');
      if (body) slide.notes = kids(body, 'p').map(p => descendants(p, 't').map(t => t.textContent).join('')).join('\n').trim().slice(0, 20000);
    }
    const has = ph => slide.objs.some(o => o.ph === ph);
    slide.layout = has('title') && has('sub') ? 'title' : has('title') && has('body') ? 'titleContent' : has('title') ? 'titleOnly' : 'blank';
    deck.slides.push(slide);
  }
  if (!deck.slides.length) throw new Error('No slides');
  if (anyTiming) rd.note('anim', 'Animations were not kept.', 'لم تُحفظ الحركات.');
  if (unknownTrans) rd.note('trans', 'Some slide transitions were replaced or left out.', 'استُبدلت بعض انتقالات الشرائح أو تُركت.');
  deck.footer = { num: footerNum, text: footerText.slice(0, 200), first: false };
  // direction: what the file says, else what most of the text is written in
  deck.dir = pres.root.getAttribute('rtl') === '1' || rd.rtlVotes > rd.ltrVotes ? 'rtl' : 'ltr';
  deck.lang = rd.arabic > rd.latin ? 'ar' : rd.latin > 0 ? 'en' : lang;
  const notes = [...rd.notes.values()].map(({ en, ar }) => ({ en, ar }));
  return { deck, notes };
}
