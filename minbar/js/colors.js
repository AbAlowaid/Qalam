// A colour picker that starts with the deck's own colours, so a colour chosen from the theme follows the theme when it changes.
import { el } from '../../sheets/js/util.js';
import { popover, closePops, colorPalette } from '../../sheets/js/ui-kit.js';
import { t, isAr } from '../../sheets/js/i18n.js';
import * as M from './model.js';

const KEY = 'minbar.recent';
const recent = () => { try { return JSON.parse(localStorage.getItem(KEY) || '[]').filter(c => /^#[0-9A-F]{6}$/i.test(c)).slice(0, 8); } catch { return []; } };
const remember = c => { if (!/^#[0-9A-F]{6}$/i.test(c)) return; try { localStorage.setItem(KEY, JSON.stringify([c, ...recent().filter(x => x.toLowerCase() !== c.toLowerCase())].slice(0, 8))); } catch { /* private mode */ } };
const SET = ['ink', 'muted', 'card', 'bg', 'accent', 'accent2', 'accent3', 'line'];

export function colorPop(anchor, deck, { current, none, noneLabel, onPick, extra }) {
  const box = el('div', { class: 'cpick' });
  const pick = c => { closePops(); if (c && c[0] === '#') remember(c); onPick(c); };
  if (none) box.append(el('button', { class: 'mi cp-none', type: 'button', onclick: () => pick(null) }, el('span', { class: 'cp-x' }), noneLabel || t('None', 'بلا')));
  if (extra) box.append(extra);
  box.append(el('div', { class: 'cp-label', text: t('Theme colours', 'ألوان القالب') }));
  const row = el('div', { class: 'cp-grid theme-row' });
  for (const k of [...SET, 'white', 'black']) {
    const token = '@' + k, hex = M.resolveColor(token, deck.colors);
    const label = k === 'white' ? t('White', 'أبيض') : k === 'black' ? t('Black', 'أسود') : (isAr() ? M.TOKEN_LABEL[k][1] : M.TOKEN_LABEL[k][0]);
    row.append(el('button', { class: 'cp-sw' + (current === token ? ' on' : ''), type: 'button', style: { background: hex }, title: label, 'aria-label': label, onclick: () => pick(token) }));
  }
  box.append(row);
  const rc = recent();
  if (rc.length) box.append(el('div', { class: 'cp-label', text: t('Recent', 'الأخيرة') }), el('div', { class: 'cp-recent' }, ...rc.map(c => el('button', { class: 'cp-sw', type: 'button', style: { background: c }, title: c, 'aria-label': c, onclick: () => pick(c) }))));
  box.append(el('div', { class: 'cp-label', text: t('More colours', 'المزيد من الألوان') }));
  const grid = el('div', { class: 'cp-grid' });
  const cur = current && current[0] === '#' ? current.toLowerCase() : '';
  for (const r of colorPalette()) for (const c of r) grid.append(el('button', { class: 'cp-sw' + (cur === c.toLowerCase() ? ' on' : ''), type: 'button', style: { background: c }, title: c, 'aria-label': c, onclick: () => pick(c.toUpperCase()) }));
  box.append(grid);
  const hex = el('input', { class: 'input cp-hex', type: 'text', placeholder: '#RRGGBB', maxlength: 7, dir: 'ltr', 'aria-label': t('Hex colour', 'لون سداسي') });
  const apply = () => { let v = hex.value.trim(); if (/^[0-9a-f]{6}$/i.test(v)) v = '#' + v; if (/^#[0-9a-f]{6}$/i.test(v)) pick(v.toUpperCase()); };
  hex.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); apply(); } });
  const native = el('input', { type: 'color', class: 'cp-native', value: cur || '#B8620A', 'aria-label': t('Custom colour', 'لون مخصص'), onchange: () => pick(native.value.toUpperCase()) });
  box.append(el('div', { class: 'cp-custom' }, native, hex, el('button', { class: 'btn small', type: 'button', onclick: apply, text: t('Apply', 'تطبيق') })));
  return popover(anchor, box, { class: 'cp-pop' });
}
// The colour a swatch button should show, with tokens resolved.
export const swatchOf = (deck, c) => (c ? M.resolveColor(c, deck.colors) : 'transparent');
