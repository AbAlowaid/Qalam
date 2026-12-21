// The side panel: what is selected (position, fill, line, text, picture, table), the slide (layout, background, transition) and the deck (theme, size, direction, footer).
import * as M from './model.js';
import { t, isAr, num as fmtNum } from '../../sheets/js/i18n.js';
import { el, clamp } from '../../sheets/js/util.js';
import { icon } from './icons.js';
import { colorPop, swatchOf } from './colors.js';
import { confirmDialog, bindTip } from '../../sheets/js/ui-kit.js';

const L = (en, ar) => t(en, ar);
const FONT_LIST = [...new Set(M.FONT_MENU.flat())];

export class Inspector {
  constructor(ed, host, hooks = {}) {
    this.ed = ed; this.host = host; this.hooks = hooks;
    this.tab = 'slide'; this.auto = true; this.syncs = [];
    this.raf = 0; this.dirty = true;
    const rebuild = () => this.later(true);
    for (const e of ['load', 'slide', 'selection', 'history', 'render']) ed.on(e, rebuild);
    ed.on('change', () => this.later(false));
    ed.on('editing', rebuild);
  }
  later(full) {
    if (full) this.dirty = true;
    if (this.raf) return;
    this.raf = requestAnimationFrame(() => { this.raf = 0; if (this.dirty && !this.hasFocus()) { this.dirty = false; this.build(); } else if (this.dirty) { this.dirty = false; setTimeout(() => this.later(true), 250); } else this.sync(); });
  }
  hasFocus() { const a = document.activeElement; return !!(a && this.host.contains(a) && /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName) && a.type !== 'checkbox' && a.type !== 'range'); }
  sync() { for (const f of this.syncs) f(); }
  get deck() { return this.ed.deck; }

  // ---- small building blocks -----------------------------------------------------------------------------------------------------
  row(label, ...nodes) { return el('div', { class: 'ins-row' }, label ? el('span', { class: 'ins-l', text: label }) : null, el('div', { class: 'ins-c' }, ...nodes)); }
  section(title, ...nodes) { return el('section', { class: 'ins-sec' }, el('h3', { text: title }), ...nodes); }
  number(label, get, set, { min = -9999, max = 9999, step = 1, digits = 1, unit = '' } = {}) {
    const inp = el('input', { class: 'input ins-num', type: 'number', min, max, step, dir: 'ltr', 'aria-label': label, inputmode: 'decimal' });
    const show = () => { const v = get(); inp.value = v == null ? '' : String(Math.round(v * 10 ** digits) / 10 ** digits); inp.disabled = v == null; };
    inp.addEventListener('change', () => { const v = parseFloat(inp.value); if (Number.isFinite(v)) set(clamp(v, min, max)); else show(); });
    inp.addEventListener('keydown', e => { if (e.key === 'Enter') { inp.dispatchEvent(new Event('change')); inp.blur(); this.ed.emit('focusstage'); } else if (e.key === 'Escape') { show(); inp.blur(); } });
    this.syncs.push(() => { if (document.activeElement !== inp) show(); }); show();
    return el('label', { class: 'ins-f' }, el('span', { text: label }), el('span', { class: 'ins-in' }, inp, unit ? el('em', { text: unit }) : null));
  }
  color(label, get, set, { none = false, noneLabel } = {}) {
    const sw = el('span', { class: 'swatch' });
    const b = el('button', { class: 'ins-color', type: 'button', 'aria-haspopup': 'dialog', 'aria-label': label }, sw, el('span', { class: 'ins-ct', text: label }));
    const show = () => { const c = get(); sw.style.background = swatchOf(this.deck, c); sw.classList.toggle('none', !c); };
    b.addEventListener('click', () => colorPop(b, this.deck, { current: get(), none, noneLabel, onPick: c => { set(c); show(); } }));
    this.syncs.push(show); show();
    return b;
  }
  seg(label, options, get, set) {
    const g = el('div', { class: 'seg', role: 'radiogroup', 'aria-label': label });
    const btns = options.map(([v, text, ic]) => { const b = el('button', { class: 'tb', type: 'button', role: 'radio', title: text, 'aria-label': text, onclick: () => { set(v); show(); } }, ic ? el('span', { html: icon(ic) }) : text); if (ic) bindTip(b, text); return [v, b]; });
    const show = () => { const cur = get(); for (const [v, b] of btns) b.setAttribute('aria-checked', String(v === cur)); };
    g.append(...btns.map(x => x[1]));
    this.syncs.push(show); show();
    return g;
  }
  check(label, get, set) {
    const c = el('input', { type: 'checkbox' });
    const show = () => { c.checked = !!get(); };
    c.addEventListener('change', () => set(c.checked));
    this.syncs.push(show); show();
    return el('label', { class: 'ins-check' }, c, el('span', { text: label }));
  }
  select(label, options, get, set) {
    const s = el('select', { class: 'select', 'aria-label': label }, ...options.map(([v, text]) => el('option', { value: v, text })));
    const show = () => { s.value = String(get()); };
    s.addEventListener('change', () => set(s.value));
    this.syncs.push(show); show();
    return s;
  }
  btn(label, ic, fn, { danger = false } = {}) { const b = el('button', { class: 'btn small' + (danger ? ' danger' : ''), type: 'button', onclick: fn }, ic ? el('span', { html: icon(ic, '', 16) }) : null, label); return b; }
  iconBtn(label, ic, fn) { const b = el('button', { class: 'tb', type: 'button', 'aria-label': label, onclick: fn, html: icon(ic) }); bindTip(b, label); return b; }

  // ---- panels ------------------------------------------------------------------------------------------------------------------
  build() {
    const ed = this.ed, sel = ed.selected;
    this.syncs = [];
    if (this.auto) this.tab = sel.length ? 'object' : (this.tab === 'object' ? 'slide' : this.tab);
    if (this.tab === 'object' && !sel.length) this.tab = 'slide';
    const tabs = el('div', { class: 'ins-tabs', role: 'tablist', 'aria-label': L('Panel', 'اللوحة') });
    const mk = (id, label, enabled = true) => { const b = el('button', { class: 'ins-tab', role: 'tab', type: 'button', id: 'tab-' + id, 'aria-selected': String(this.tab === id), 'aria-controls': 'ins-body', disabled: enabled ? null : true, text: label, onclick: () => { this.tab = id; this.auto = id !== 'object' ? false : true; if (id === 'object') this.auto = true; this.dirty = true; this.build(); } }); return b; };
    tabs.append(mk('object', L('Object', 'العنصر'), !!sel.length), mk('slide', L('Slide', 'الشريحة')), mk('design', L('Design', 'التصميم')));
    tabs.addEventListener('keydown', e => { if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return; const bs = [...tabs.children].filter(b => !b.disabled); const i = bs.indexOf(document.activeElement); if (i < 0) return; e.preventDefault(); const d = (e.key === 'ArrowRight') === !isAr() ? 1 : -1; const nb = bs[(i + d + bs.length) % bs.length]; nb.focus(); nb.click(); setTimeout(() => this.host.querySelector('.ins-tab[aria-selected=true]')?.focus(), 0); });
    const body = el('div', { class: 'ins-body', id: 'ins-body', role: 'tabpanel', 'aria-labelledby': 'tab-' + this.tab });
    if (this.tab === 'object') body.append(...this.objectPanel(sel));
    else if (this.tab === 'slide') body.append(...this.slidePanel());
    else body.append(...this.designPanel());
    this.host.replaceChildren(tabs, body);
    this.sync();
  }

  objectPanel(sel) {
    const ed = this.ed, one = sel.length === 1 ? sel[0] : null, ids = sel.map(o => o.id);
    const out = [];
    const title = one ? (isAr() ? M.kindLabel(one)[1] : M.kindLabel(one)[0]) : L(`${sel.length} objects`, `${fmtNum(sel.length)} عناصر`);
    out.push(el('p', { class: 'ins-title', text: title }));
    // arrange
    const b = () => ed.bounds(ed.selected);
    const setBox = (key, v) => {
      const o = ed.selected;
      if (one) { ed.patch(ids, x => { x[key] = v; if (one.k === 'table' && (key === 'w' || key === 'h')) { const f = key === 'w' ? v / one.cw.reduce((a, c) => a + c, 0) : v / one.rh.reduce((a, c) => a + c, 0); if (key === 'w') x.cw = x.cw.map(c => c * f); else x.rh = x.rh.map(c => c * f); } }); }
      else { const bb = b(); if (!bb) return; const dk = { x: 'x', y: 'y' }[key]; if (dk) { const d = v - bb[dk]; ed.patch(ids, x => { x[dk] += d; }); } void o; }
    };
    const geo = el('div', { class: 'ins-grid' },
      this.number(L('X', 'س'), () => (one ? one.x : (b() || {}).x), v => setBox('x', v)),
      this.number(L('Y', 'ص'), () => (one ? one.y : (b() || {}).y), v => setBox('y', v)),
      this.number(L('Width', 'العرض'), () => (one ? one.w : null), v => setBox('w', Math.max(4, v)), { min: 4 }),
      this.number(L('Height', 'الارتفاع'), () => (one ? one.h : null), v => setBox('h', Math.max(4, v)), { min: 4 }),
      this.number(L('Rotate', 'تدوير'), () => (one ? one.rot : null), v => ed.patch(ids, x => { x.rot = ((v % 360) + 360) % 360; }), { min: -360, max: 360, unit: '°' }));
    const align = el('div', { class: 'ins-icons', role: 'group', 'aria-label': L('Align', 'محاذاة') },
      ...[['left', L('Align left edges', 'محاذاة الحافة اليسرى'), 'alignL'], ['center', L('Align centres', 'توسيط أفقي'), 'alignC'], ['right', L('Align right edges', 'محاذاة الحافة اليمنى'), 'alignR'], ['top', L('Align tops', 'محاذاة الأعلى'), 'alignT'], ['middle', L('Align middles', 'توسيط رأسي'), 'alignM'], ['bottom', L('Align bottoms', 'محاذاة الأسفل'), 'alignB']].map(([k, label, ic]) => this.iconBtn(label, ic, () => ed.align(k))),
      ...(sel.length > 2 ? [this.iconBtn(L('Distribute horizontally', 'توزيع أفقي'), 'distH', () => ed.distribute('h')), this.iconBtn(L('Distribute vertically', 'توزيع رأسي'), 'distV', () => ed.distribute('v'))] : []));
    const order = el('div', { class: 'ins-icons', role: 'group', 'aria-label': L('Order', 'الترتيب') },
      this.iconBtn(L('Bring to front', 'إحضار إلى الأمام'), 'front', () => ed.order('front')), this.iconBtn(L('Bring forward', 'تقديم'), 'forward', () => ed.order('forward')),
      this.iconBtn(L('Send backward', 'تأخير'), 'backward', () => ed.order('backward')), this.iconBtn(L('Send to back', 'إرسال إلى الخلف'), 'back', () => ed.order('back')),
      ...(one && (one.k === 'image' || one.k === 'line') ? [this.iconBtn(L('Flip horizontally', 'قلب أفقي'), 'flipH', () => ed.patch(ids, x => { x.fx = !x.fx; })), ...(one.k === 'image' ? [this.iconBtn(L('Flip vertically', 'قلب رأسي'), 'flipV', () => ed.patch(ids, x => { x.fy = !x.fy; }))] : [])] : []));
    out.push(this.section(L('Arrange', 'ترتيب'), geo, align, order, this.check(L('Lock position and size', 'قفل الموضع والحجم'), () => sel.every(o => o.lock), v => ed.patch(ids, x => { if (v) x.lock = true; else delete x.lock; }))));
    if (one && one.k === 'chart') out.push(this.section(L('Chart', 'المخطط'),
      this.btn(L('Edit chart data…', 'تحرير بيانات المخطط…'), 'chart', () => this.hooks.editChart && this.hooks.editChart(one))));
    // look
    const fillable = sel.filter(o => o.k === 'text' || o.k === 'shape');
    const look = [];
    if (fillable.length) look.push(this.color(L('Fill', 'التعبئة'), () => fillable[0].fill, c => ed.patch(fillable.map(o => o.id), x => { x.fill = c; delete x.gradient; delete x.fa; }), { none: true, noneLabel: L('No fill', 'بلا تعبئة') }));
    const lined = sel.filter(o => !['table', 'chart'].includes(o.k));
    if (lined.length) {
      look.push(this.color(L('Outline', 'الحد'), () => lined[0].ln && lined[0].ln.c, c => ed.patch(lined.map(o => o.id), x => { x.ln = c ? { c, w: (x.ln && x.ln.w) || (x.k === 'line' ? 3 : 2), d: (x.ln && x.ln.d) || 'solid' } : (x.k === 'line' ? x.ln : null); }), { none: true, noneLabel: L('No outline', 'بلا حد') }));
      look.push(el('div', { class: 'ins-grid' },
        this.number(L('Weight', 'السماكة'), () => (lined[0].ln ? lined[0].ln.w : null), v => ed.patch(lined.map(o => o.id), x => { if (x.ln) x.ln.w = Math.max(0.25, v); }), { min: 0.25, max: 40, step: 0.5 }),
        el('label', { class: 'ins-f' }, el('span', { text: L('Style', 'النمط') }), this.select(L('Line style', 'نمط الخط'), [['solid', L('Solid', 'متصل')], ['dash', L('Dashed', 'متقطع')], ['dot', L('Dotted', 'منقط')]], () => (lined[0].ln ? lined[0].ln.d : 'solid'), v => ed.patch(lined.map(o => o.id), x => { if (x.ln) x.ln.d = v; })))));
    }
    if (sel.every(o => o.k !== 'chart')) {
      look.push(el('label', { class: 'ins-f wide' }, el('span', { text: L('Opacity', 'الشفافية') }), (() => { const r = el('input', { type: 'range', min: 5, max: 100, step: 5, 'aria-label': L('Opacity', 'الشفافية') }); const show = () => { r.value = String(Math.round((sel[0].op == null ? 1 : sel[0].op) * 100)); }; r.addEventListener('input', () => ed.patch(ids, x => { const v = +r.value / 100; if (v >= 1) delete x.op; else x.op = v; }, { group: true })); r.addEventListener('change', () => ed.commit()); this.syncs.push(show); show(); return r; })()));
      look.push(this.check(L('Shadow', 'ظل'), () => sel.every(o => o.shd), v => ed.patch(ids, x => { if (v) x.shd = true; else delete x.shd; })));
    }
    if (look.length) out.push(this.section(L('Appearance', 'المظهر'), ...look));
    // kind specific
    if (one && (one.k === 'text' || one.k === 'shape')) {
      const nodes = [
        this.seg(L('Vertical alignment', 'المحاذاة الرأسية'), [['t', L('Top', 'أعلى'), 'vTop'], ['m', L('Middle', 'وسط'), 'vMid'], ['b', L('Bottom', 'أسفل'), 'vBottom']], () => one.tx.va, v => ed.patch(ids, x => { x.tx.va = v; })),
        this.check(L('Shrink text to fit', 'تصغير النص ليناسب'), () => one.tx.fit, v => ed.patch(ids, x => { x.tx.fit = v; })),
      ];
      if (one.k === 'shape' && !one.ph) nodes.unshift(el('label', { class: 'ins-f wide' }, el('span', { text: L('Shape', 'الشكل') }), this.select(L('Shape', 'الشكل'), M.SHAPE_ORDER.map(k => [k, isAr() ? M.SHAPES[k].ar : M.SHAPES[k].en]), () => one.shape, v => ed.patch(ids, x => { x.shape = v; if (M.SHAPES[v].adj != null) x.adj = M.SHAPES[v].adj; else delete x.adj; }))));
      out.push(this.section(L('Text', 'النص'), ...nodes));
    }
    if (one && one.k === 'image') {
      out.push(this.section(L('Picture', 'الصورة'),
        el('div', { class: 'ins-icons wrap' }, this.btn(L('Fill frame', 'ملء الإطار'), 'crop', () => ed.fitImage(one, 'fill')), this.btn(L('Fit inside', 'احتواء'), 'fitW', () => ed.fitImage(one, 'fit')), this.btn(L('Original size', 'الحجم الأصلي'), 'zoom', () => ed.fitImage(one, 'original'))),
        this.seg(L('Shape of the picture', 'شكل الصورة'), [['rect', L('Square', 'مربع')], ['round', L('Rounded', 'مدوّر')], ['ellipse', L('Oval', 'بيضاوي')]], () => one.mask, v => ed.patch(ids, x => { x.mask = v; })),
        this.btn(L('Replace picture…', 'استبدال الصورة…'), 'image', () => this.hooks.replacePicture && this.hooks.replacePicture(one))));
    }
    if (one && one.k === 'line') {
      const opts = [['none', L('None', 'بلا')], ['arrow', L('Arrow', 'سهم')], ['dot', L('Dot', 'نقطة')]];
      out.push(this.section(L('Line ends', 'نهايتا الخط'), el('div', { class: 'ins-grid' },
        el('label', { class: 'ins-f' }, el('span', { text: L('Start', 'البداية') }), this.select(L('Start', 'البداية'), opts, () => one.hd, v => ed.patch(ids, x => { x.hd = v; }))),
        el('label', { class: 'ins-f' }, el('span', { text: L('End', 'النهاية') }), this.select(L('End', 'النهاية'), opts, () => one.tl, v => ed.patch(ids, x => { x.tl = v; }))))));
    }
    if (one && one.k === 'table') {
      const cols = () => one.rows[0].length;
      out.push(this.section(L('Table', 'الجدول'),
        this.check(L('Header row', 'صف العناوين'), () => one.hdr, v => ed.patch(ids, x => { x.hdr = v; })),
        this.check(L('Banded rows', 'صفوف متناوبة'), () => one.band, v => ed.patch(ids, x => { x.band = v; })),
        el('div', { class: 'ins-icons wrap' },
          this.btn(L('Add row', 'إضافة صف'), 'insertRow', () => ed.patch(ids, x => { x.rows.push(Array.from({ length: cols() }, () => ({ p: [{ r: [] }], fill: null, cs: 1, rs: 1 }))); x.rh.push(x.rh[x.rh.length - 1] || 40); x.h = x.rh.reduce((a, c) => a + c, 0); M.repairTable(x); })),
          this.btn(L('Add column', 'إضافة عمود'), 'insertCol', () => ed.patch(ids, x => { x.rows.forEach(r => r.push({ p: [{ r: [] }], fill: null, cs: 1, rs: 1 })); x.cw.push(x.cw[x.cw.length - 1] || 120); x.w = x.cw.reduce((a, c) => a + c, 0); M.repairTable(x); })),
          this.btn(L('Remove last row', 'حذف آخر صف'), 'minus', () => { if (one.rows.length > 1) ed.patch(ids, x => { x.rows.pop(); x.rh.pop(); M.repairTable(x); }); }),
          this.btn(L('Remove last column', 'حذف آخر عمود'), 'minus', () => { if (cols() > 1) ed.patch(ids, x => { x.rows.forEach(r => r.pop()); x.cw.pop(); M.repairTable(x); }); }))));
    }
    out.push(this.section(L('Alternative text', 'نص بديل'), (() => { const a = el('textarea', { class: 'input ins-alt', rows: 2, maxlength: 500, dir: 'auto', 'aria-label': L('Description for screen readers', 'وصف لقارئات الشاشة'), placeholder: L('Describe this for people who cannot see it', 'صف هذا لمن لا يستطيعون رؤيته') }); const show = () => { a.value = (sel[0] && sel[0].alt) || ''; }; a.addEventListener('change', () => ed.patch(ids, x => { if (a.value.trim()) x.alt = a.value.trim(); else delete x.alt; })); this.syncs.push(() => { if (document.activeElement !== a) show(); }); show(); return a; })()));
    out.push(el('div', { class: 'ins-foot' }, this.btn(L('Duplicate', 'تكرار'), 'dup', () => ed.duplicate()), this.btn(L('Delete', 'حذف'), 'trash', () => ed.remove(), { danger: true })));
    return out;
  }

  slidePanel() {
    const ed = this.ed, s = ed.slide, slides = () => ed.slides;
    const out = [];
    const grid = el('div', { class: 'ins-layouts', role: 'radiogroup', 'aria-label': L('Layout', 'التخطيط') });
    for (const k of M.LAYOUT_ORDER) {
      const b = el('button', { class: 'lay', type: 'button', role: 'radio', 'aria-checked': String(s.layout === k), onclick: () => ed.setLayout(k) }, el('span', { class: 'lay-pic', html: layoutPic(k, this.deck) }), el('span', { class: 'lay-n', text: isAr() ? M.LAYOUTS[k].ar : M.LAYOUTS[k].en }));
      grid.append(b);
    }
    out.push(this.section(L('Layout', 'التخطيط'), grid));
    const bg = s.bg;
    const mode = () => (s.bg && s.bg.g ? 'grad' : s.bg && s.bg.c ? 'solid' : 'theme');
    const setBg = v => ed.setSlides(() => ({ bg: v }));
    out.push(this.section(L('Background', 'الخلفية'),
      this.seg(L('Background type', 'نوع الخلفية'), [['theme', L('Theme', 'القالب')], ['solid', L('Colour', 'لون')], ['grad', L('Gradient', 'تدرج')]], mode, v => { if (v === 'theme') setBg(null); else if (v === 'solid') setBg({ c: (bg && bg.c) || '@card' }); else setBg({ g: (bg && bg.g) || ['@bg', '@card', 180] }); }),
      ...(mode() === 'solid' ? [this.color(L('Colour', 'اللون'), () => s.bg && s.bg.c, c => setBg({ c: c || '@bg' }))] : []),
      ...(mode() === 'grad' ? [this.color(L('From', 'من'), () => s.bg.g[0], c => setBg({ g: [c || '@bg', s.bg.g[1], s.bg.g[2]] })), this.color(L('To', 'إلى'), () => s.bg.g[1], c => setBg({ g: [s.bg.g[0], c || '@bg', s.bg.g[2]] })), this.number(L('Angle', 'الزاوية'), () => s.bg.g[2], v => setBg({ g: [s.bg.g[0], s.bg.g[1], v] }), { min: 0, max: 360, unit: '°' })] : []),
      ...(mode() !== 'theme' && slides().length === 1 && ed.count > 1 ? [this.btn(L('Use on all slides', 'استخدام في كل الشرائح'), null, () => ed.setSlides(() => ({ bg: s.bg ? M.clone(s.bg) : null }), ed.deck.slides.map((_, i) => i)))] : [])));
    const tr = M.TRANSITIONS;
    out.push(this.section(L('Transition', 'الانتقال'),
      this.select(L('Transition to this slide', 'الانتقال إلى هذه الشريحة'), [['', L('Same as the deck', 'مثل بقية العرض')], ...Object.keys(tr).map(k => [k, isAr() ? tr[k][1] : tr[k][0]])], () => s.trans || '', v => ed.setSlides({ trans: v || null })),
      this.btn(L('Apply to all slides', 'تطبيق على كل الشرائح'), null, () => ed.mutate(() => { for (const x of ed.deck.slides) x.trans = s.trans; })),
      this.check(L('Hide this slide in the show', 'إخفاء هذه الشريحة في العرض'), () => s.hide, v => ed.setSlides({ hide: v }))));
    return out;
  }

  designPanel() {
    const ed = this.ed, d = ed.deck;
    const out = [];
    const grid = el('div', { class: 'ins-themes', role: 'radiogroup', 'aria-label': L('Theme', 'القالب') });
    for (const th of M.THEMES) {
      const b = el('button', { class: 'theme', type: 'button', role: 'radio', 'aria-checked': String(d.theme === th.id), 'aria-label': isAr() ? th.ar : th.en, onclick: () => ed.setTheme(th.id) },
        el('span', { class: 'th-pic', style: { background: th.c.bg, color: th.c.ink, borderColor: th.c.line } }, el('i', { style: { background: th.c.accent } }), el('b', { style: { background: th.c.ink } }), el('b', { style: { background: th.c.muted } })),
        el('span', { class: 'th-n', text: isAr() ? th.ar : th.en }));
      grid.append(b);
    }
    out.push(this.section(L('Theme', 'القالب'), grid));
    const colors = el('div', { class: 'ins-colors' }, ...['accent', 'accent2', 'accent3', 'ink', 'bg', 'card'].map(k => this.color(isAr() ? M.TOKEN_LABEL[k][1] : M.TOKEN_LABEL[k][0], () => d.colors[k], c => { if (c && c[0] === '#') ed.setDeck({ colors: { ...ed.deck.colors, [k]: c } }); else if (c) ed.setDeck({ colors: { ...ed.deck.colors, [k]: M.resolveColor(c, ed.deck.colors) } }); })));
    out.push(this.section(L('Colours', 'الألوان'), colors));
    const fontSel = (label, key) => el('label', { class: 'ins-f wide' }, el('span', { text: label }), this.select(label, FONT_LIST.map(f => [f, f]), () => d[key], v => ed.setDeck({ [key]: v })));
    out.push(this.section(L('Fonts', 'الخطوط'), fontSel(L('Headings', 'العناوين'), 'head'), fontSel(L('Body text', 'النص'), 'body'),
      el('label', { class: 'ins-f wide' }, el('span', { text: L('Decoration', 'الزخرفة') }), this.select(L('Decoration', 'الزخرفة'), [['none', L('None', 'بلا')], ['side', L('Side bar', 'شريط جانبي')], ['top', L('Top bar', 'شريط علوي')], ['band', L('Bottom band', 'شريط سفلي')]], () => d.deco, v => ed.setDeck({ deco: v })))));
    const sizeKey = () => Object.keys(M.SIZES).find(k => M.SIZES[k][0] === d.size[0] && M.SIZES[k][1] === d.size[1]) || '';
    out.push(this.section(L('Slide', 'الشريحة'),
      this.seg(L('Slide size', 'حجم الشريحة'), [['16:9', '16:9'], ['16:10', '16:10'], ['4:3', '4:3']], sizeKey, v => ed.setSize(v)),
      this.seg(L('Direction of the deck', 'اتجاه العرض'), [['ltr', L('Left to right', 'يسار إلى يمين'), 'ltr'], ['rtl', L('Right to left', 'يمين إلى يسار'), 'rtl']], () => d.dir, async v => {
        if (v === d.dir) return;
        if (ed.count > 0 && await confirmDialog(L('Change direction', 'تغيير الاتجاه'), L('The layout of every slide will be mirrored.', 'سيُعكس تخطيط كل الشرائح.'), L('Change', 'تغيير'))) ed.setDirection(v);
        else this.later(true);
      })));
    const f = d.footer;
    out.push(this.section(L('Footer', 'التذييل'),
      this.check(L('Slide numbers', 'أرقام الشرائح'), () => d.footer.num, v => ed.setFooter({ num: v })),
      (() => { const i = el('input', { class: 'input', type: 'text', maxlength: 200, dir: 'auto', 'aria-label': L('Footer text', 'نص التذييل'), placeholder: L('Footer text', 'نص التذييل') }); const show = () => { i.value = ed.deck.footer.text; }; i.addEventListener('change', () => ed.setFooter({ text: i.value.trim() })); this.syncs.push(() => { if (document.activeElement !== i) show(); }); show(); return i; })(),
      this.check(L('Show on the first slide', 'إظهار في الشريحة الأولى'), () => d.footer.first, v => ed.setFooter({ first: v }))));
    void f;
    return out;
  }
}

// A tiny drawing of a layout, so the choices can be compared by eye.
function layoutPic(layout, deck) {
  const [W, H] = [160, 90];
  const probe = { size: [W, H], dir: deck.dir };
  const frames = M.layoutFrames(layout, { size: [960, 540], dir: deck.dir });
  void probe;
  const k = W / 960;
  const r = frames.map(f => `<rect x="${(f.x * k).toFixed(1)}" y="${(f.y * k).toFixed(1)}" width="${(f.w * k).toFixed(1)}" height="${(f.h * k).toFixed(1)}" rx="2" class="${f.ph === 'title' ? 't' : f.ph === 'pic' ? 'p' : 'b'}"/>`).join('');
  return `<svg viewBox="0 0 ${W} ${H}" width="100%" aria-hidden="true">${r}</svg>`;
}
