// Shared navigation. Keep an active editor alive when opening a different tool.
const root = new URL('../', import.meta.url);
const destinations = [
  ['home', '', 'Warraq', 'وَرَّاق', 'All tools', 'كل الأدوات', 'warraq'],
  ['pdf', 'pdf/', 'Qalam', 'قلم', 'PDF editor', 'محرر PDF', 'qalam'],
  ['sheets', 'sheets/', 'Daftar', 'دفتر', 'Spreadsheets', 'جداول البيانات', 'daftar'],
  ['midad', 'midad/', 'Midad', 'مداد', 'Documents', 'المستندات', 'midad'],
  ['minbar', 'minbar/', 'Minbar', 'منبر', 'Presentations', 'العروض', 'minbar'],
];
const button = document.createElement('button');
button.type = 'button';
button.className = 'tool-switch';
button.setAttribute('aria-controls', 'toolLinks');
button.setAttribute('aria-expanded', 'false');
button.innerHTML = '<svg width="18" height="18" viewBox="0 0 20 20" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6"><rect x="2" y="2" width="6" height="6" rx="1.5"/><rect x="12" y="2" width="6" height="6" rx="1.5"/><rect x="2" y="12" width="6" height="6" rx="1.5"/><rect x="12" y="12" width="6" height="6" rx="1.5"/></svg>';
const panel = document.createElement('nav');
panel.id = 'toolLinks';
panel.hidden = true;
document.body.append(panel);
const arabic = () => document.documentElement.lang === 'ar';
let current;
function close() {
  panel.hidden = true;
  button.setAttribute('aria-expanded', 'false');
}
function label() {
  close();
  button.title = arabic() ? 'التبديل بين الأدوات' : 'Switch tools';
  button.setAttribute('aria-label', button.title);
  panel.setAttribute('aria-label', button.title);
}
function open(last = false) {
  const ar = arabic();
  const editing = !!document.querySelector('#app[data-state="ready"], #app[data-view="editor"]');
  panel.replaceChildren();
  for (const [id, path, en, name, role, roleAr, icon] of destinations) {
    const link = document.createElement(id === current ? 'span' : 'a');
    let img;
    if (icon === 'warraq') {
      // The platform mark is plain ink, so draw it inline and let it follow the active theme.
      const ns = 'http://www.w3.org/2000/svg';
      img = document.createElementNS(ns, 'svg');
      img.setAttribute('viewBox', '3 6 26 20');
      img.setAttribute('aria-hidden', 'true');
      const path = document.createElementNS(ns, 'path');
      path.setAttribute('d', 'M6 22 L16 9 L26 22');
      path.setAttribute('fill', 'none');
      path.setAttribute('stroke', 'currentColor');
      path.setAttribute('stroke-width', '4');
      img.append(path);
    } else {
      img = document.createElement('img');
      img.src = new URL('icons/' + icon + '.svg', root);
      img.alt = '';
    }
    const text = document.createElement('strong');
    text.textContent = ar ? name : en;
    const hint = document.createElement('small');
    hint.textContent = ar ? roleAr : role;
    text.append(hint);
    link.append(img, text);
    if (id === current) link.setAttribute('aria-current', 'page');
    else {
      link.href = new URL(path, root);
      if (editing) {
        link.target = '_blank';
        link.rel = 'noopener';
        hint.append(ar ? ' · تبويب جديد' : ' · New tab');
      }
      link.onclick = close;
    }
    panel.append(link);
  }
  panel.hidden = false;
  button.setAttribute('aria-expanded', 'true');
  const rect = button.getBoundingClientRect();
  panel.style.top = rect.bottom + 5 + 'px';
  panel.style.left = Math.max(8, Math.min(innerWidth - panel.offsetWidth - 8, ar ? rect.right - panel.offsetWidth : rect.left)) + 'px';
  panel.scrollTop = 0;
  const links = panel.querySelectorAll('a');
  links[last ? links.length - 1 : 0].focus();
}
button.onclick = () => panel.hidden ? open() : close();
button.onkeydown = e => {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  e.stopPropagation();
  open(e.key === 'ArrowUp');
};
panel.onkeydown = e => {
  if (['ArrowDown', 'ArrowUp', 'Home', 'End', 'Escape'].includes(e.key)) {
    e.stopPropagation();
    e.preventDefault();
    if (e.key === 'Escape') { close(); button.focus(); return; }
    const links = [...panel.querySelectorAll('a')];
    if (e.key === 'Home') return links[0].focus();
    if (e.key === 'End') return links.at(-1).focus();
    links[(links.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : -1) + links.length) % links.length].focus();
  }
};
function dismiss(e) {
  if (!panel.hidden && !button.contains(e.target) && !panel.contains(e.target)) close();
}
document.addEventListener('pointerdown', dismiss, true);
document.addEventListener('focusin', dismiss, true);
window.addEventListener('resize', close);
window.addEventListener('scroll', close);
new MutationObserver(label).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
export function attachSwitcher(anchor, page) {
  current = page;
  label();
  anchor.after(button);
}
