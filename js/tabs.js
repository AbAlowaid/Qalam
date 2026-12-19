// Several documents open at once (desktop only). The live document is whatever `state` holds; every other
// one is parked in its tab as a captured copy (pages, objects, files, undo history, zoom and scroll).
// Switching parks the live one and loads the other, so the rest of the editor never knows there are tabs.

import { state, captureDoc, loadDoc, isDirty, on } from './store.js';
import { t } from './i18n.js';
import { icon } from './icons.js';

const $ = id => document.getElementById(id);
let entries = [];        // { id, snap, view }  snap is null for the live document
let activeId = null;
let seq = 0;
let env = null;
let drag = null;          // a tab being dragged to a new place
let suppressClick = false;

function closeNewTabMenu(refocus = false) {
  const menu = $('newTabMenu'), button = $('tabAdd');
  if (!menu || menu.hidden) return;
  menu.hidden = true;
  button?.setAttribute('aria-expanded', 'false');
  if (refocus) button?.focus({ preventScroll: true });
}

function openNewTabMenu(button) {
  const menu = $('newTabMenu');
  if (!menu.hidden) { closeNewTabMenu(true); return; }
  menu.hidden = false;
  const rect = button.getBoundingClientRect();
  const left = document.documentElement.dir === 'rtl' ? rect.right - menu.offsetWidth : rect.left;
  menu.style.left = Math.max(8, Math.min(left, innerWidth - menu.offsetWidth - 8)) + 'px';
  menu.style.top = rect.bottom + 4 + 'px';
  button.setAttribute('aria-expanded', 'true');
  menu.querySelector('button').focus({ preventScroll: true });
}

export const tabsEnabled = () => matchMedia('(min-width: 861px) and (any-pointer: fine)').matches;

const shown = n => (n || t('blankName')).replace(/\.pdf$/i, '');
const dirtyOf = e => (e.id === activeId ? isDirty() : !!e.snap && e.snap.cursor !== e.snap.savedCursor);
export const anyDirty = () => entries.some(dirtyOf);
export const tabCount = () => entries.length;

// The live document just got loaded: give it a tab (or keep its tab when it replaced the previous one in place).
export function adoptCurrent() {
  if (activeId == null) { const id = 'tab' + (++seq); entries.push({ id, snap: null, view: null }); activeId = id; }
  render();
}

// The live document is about to be replaced by a new one: park it in its tab.
export function detachCurrent() {
  const cur = entries.find(e => e.id === activeId);
  if (!cur) return;
  cur.snap = captureDoc(); cur.view = env.getView();
  activeId = null;
  render();
}

export function activate(id) {
  if (id === activeId) return;
  const target = entries.find(e => e.id === id);
  if (!target || !target.snap) return;
  env.beforeSwitch();
  const cur = entries.find(e => e.id === activeId);
  if (cur) { cur.snap = captureDoc(); cur.view = env.getView(); }
  loadDoc(target.snap); target.snap = null; activeId = id;
  env.afterSwitch(target.view);
  render();
}

export async function closeTab(id) {
  const i = entries.findIndex(e => e.id === id);
  if (i < 0) return;
  const e = entries[i];
  if (id === activeId) env.beforeSwitch();
  if (dirtyOf(e) && !(await env.confirmDiscard(e.id === activeId ? state.name : e.snap.name))) return;
  if (id === activeId) {
    const next = entries[i + 1] || entries[i - 1];
    const doomed = captureDoc();
    if (next) {
      loadDoc(next.snap); next.snap = null; activeId = next.id;
      entries.splice(i, 1);
      env.release(doomed);
      env.afterSwitch(next.view);
    } else {
      entries = []; activeId = null;
      env.release(doomed);
      env.clearAll();
    }
  } else {
    entries.splice(i, 1);
    env.release(e.snap);
  }
  render();
}

export function render() {
  const bar = $('docTabs');
  if (!bar || drag) return;
  closeNewTabMenu();
  const on_ = tabsEnabled() && entries.length > 0;
  bar.hidden = !on_;
  document.getElementById('app').classList.toggle('has-tabs', on_);
  if (!on_) { bar.replaceChildren(); return; }
  const frag = document.createDocumentFragment();
  for (const e of entries) {
    const name = shown(e.id === activeId ? state.name : e.snap && e.snap.name);
    const tab = document.createElement('div');
    tab.className = 'doctab' + (e.id === activeId ? ' on' : '');
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-selected', String(e.id === activeId));
    tab.tabIndex = e.id === activeId ? 0 : -1;
    tab.dataset.id = e.id;
    tab.title = name;
    const label = document.createElement('span'); label.className = 'doctab-name'; label.textContent = name;
    const dirty = dirtyOf(e);
    const dot = document.createElement('i'); dot.className = 'doctab-dot'; dot.hidden = !dirty; dot.setAttribute('aria-hidden', 'true');
    const x = document.createElement('button');
    x.type = 'button'; x.className = 'doctab-x'; x.tabIndex = -1; x.innerHTML = icon('close');
    x.setAttribute('aria-label', t('tab.close', { name })); x.title = t('tab.close', { name });
    x.addEventListener('click', ev => { ev.stopPropagation(); closeTab(e.id); });
    tab.append(label, dot, x);
    tab.addEventListener('click', () => { if (suppressClick) { suppressClick = false; return; } activate(e.id); });
    tab.addEventListener('pointerdown', ev => startDrag(ev, tab, e.id));
    tab.addEventListener('auxclick', ev => { if (ev.button === 1) { ev.preventDefault(); closeTab(e.id); } });
    frag.appendChild(tab);
  }
  const add = document.createElement('button');
  add.type = 'button'; add.className = 'doctab-add'; add.id = 'tabAdd'; add.innerHTML = icon('plus');
  add.setAttribute('aria-label', t('tab.new')); add.title = t('tab.new');
  add.setAttribute('aria-haspopup', 'menu');
  add.setAttribute('aria-expanded', 'false');
  add.setAttribute('aria-controls', 'newTabMenu');
  add.addEventListener('click', () => openNewTabMenu(add));
  add.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown') { e.preventDefault(); openNewTabMenu(add); }
  });
  frag.appendChild(add);
  bar.replaceChildren(frag);
  const cur = bar.querySelector('.doctab.on');
  if (cur) cur.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

// Move a tab by dragging it along the strip; the others make way as it passes their middles.
function startDrag(ev, tab, id) {
  if (ev.button !== 0 || ev.target.closest('.doctab-x') || entries.length < 2) return;
  const bar = $('docTabs');
  const r0 = tab.getBoundingClientRect();
  const grab = ev.clientX - r0.left;
  let tx = 0, active = false;
  const move = e => {
    if (!active) {
      if (Math.abs(e.clientX - ev.clientX) < 5) return;
      active = true; drag = { id };
      tab.classList.add('dragging');
    }
    tab.style.transform = '';
    const natural = tab.getBoundingClientRect().left; // where the strip would put it with no offset
    tx = e.clientX - grab - natural;
    tab.style.transform = `translateX(${tx}px)`;
    // where does it belong now: after every other tab whose middle is to its left
    const mid = tab.getBoundingClientRect().left + tab.offsetWidth / 2;
    const others = [...bar.querySelectorAll('.doctab')].filter(x => x !== tab);
    const rtl = document.documentElement.dir === 'rtl';
    const to = others.filter(x => { const r = x.getBoundingClientRect(); const m = r.left + r.width / 2; return rtl ? m > mid : m < mid; }).length;
    const from = [...bar.querySelectorAll('.doctab')].indexOf(tab);
    if (to !== from) {
      const ref = others[to] || bar.querySelector('.doctab-add');
      bar.insertBefore(tab, ref);
      const [moved] = entries.splice(entries.findIndex(x => x.id === id), 1);
      entries.splice(to, 0, moved);
    }
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
    if (active) {
      suppressClick = true;
      setTimeout(() => { suppressClick = false; }, 0);
      tab.classList.remove('dragging'); tab.style.transform = '';
      drag = null;
      render();
    }
  };
  // on the window: moving the tab in the strip releases any pointer capture it held
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

// Alt + Left/Right moves the focused tab, for keyboard users.
function nudgeTab(id, dir) {
  const i = entries.findIndex(e => e.id === id), j = i + dir;
  if (i < 0 || j < 0 || j >= entries.length) return;
  const [m] = entries.splice(i, 1); entries.splice(j, 0, m);
  render();
  $('docTabs').querySelector(`.doctab[data-id="${id}"]`)?.focus();
}

export function initTabs(environment) {
  env = environment;
  const bar = $('docTabs'), menu = $('newTabMenu');
  $('newTabBlank').addEventListener('click', () => {
    closeNewTabMenu();
    env.newTabBlank();
  });
  $('newTabFile').addEventListener('click', () => {
    closeNewTabMenu(true);
    env.newTabFile();
  });
  document.addEventListener('pointerdown', e => {
    if (!menu.contains(e.target) && !e.target.closest('#tabAdd')) closeNewTabMenu();
  }, true);
  document.addEventListener('focusin', e => {
    if (!menu.contains(e.target) && !e.target.closest('#tabAdd')) closeNewTabMenu();
  });
  menu.addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeNewTabMenu(true); return; }
    const buttons = [...menu.querySelectorAll('button')];
    const index = buttons.indexOf(document.activeElement);
    let next;
    if (e.key === 'ArrowDown') next = (index + 1) % buttons.length;
    else if (e.key === 'ArrowUp') next = (index - 1 + buttons.length) % buttons.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = buttons.length - 1;
    else return;
    e.preventDefault();
    e.stopPropagation();
    buttons[next].focus();
  });
  bar.addEventListener('scroll', () => closeNewTabMenu(), { passive: true });
  bar.addEventListener('keydown', e => {
    const tabs = [...bar.querySelectorAll('.doctab')];
    const i = tabs.indexOf(document.activeElement.closest && document.activeElement.closest('.doctab'));
    if (i < 0) return;
    const rtl = document.documentElement.dir === 'rtl';
    if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); nudgeTab(tabs[i].dataset.id, (e.key === 'ArrowRight') === !rtl ? 1 : -1); return; }
    let j = null;
    if (e.key === (rtl ? 'ArrowLeft' : 'ArrowRight')) j = (i + 1) % tabs.length;
    else if (e.key === (rtl ? 'ArrowRight' : 'ArrowLeft')) j = (i + tabs.length - 1) % tabs.length;
    else if (e.key === 'Home') j = 0; else if (e.key === 'End') j = tabs.length - 1;
    else if (e.key === 'Delete') { e.preventDefault(); closeTab(tabs[i].dataset.id); return; }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); activate(tabs[i].dataset.id); return; }
    if (j !== null) { e.preventDefault(); tabs[j].focus(); activate(tabs[j].dataset.id); requestAnimationFrame(() => bar.querySelector('.doctab.on')?.focus()); }
  });
  on('history', render);
  window.addEventListener('qalam:shell', render);
  window.addEventListener('resize', render);
}
