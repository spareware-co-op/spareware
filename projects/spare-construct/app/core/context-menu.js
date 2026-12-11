// The right-click menu over a view (construct-standard 01-the-page.md: section 4, lines 5 and 7, and
// the zoom entries of section 9.3): a right-click in the plan or the 3D view opens it where it was
// clicked, in place of the browser's own menu, and changes nothing that is chosen. Nothing here names
// an entry: each file that has entries registers them (register.menus, core/registry.js), and the
// menu asks them, in order, each time it opens; a line parts each file's group from the next. An entry
// runs its command (ACT, by name) or its own `run()`; one with `items` opens its submenu beside it; a
// greyed one does nothing. The arrow keys move through it, Enter or Space runs an entry, the right
// arrow opens a submenu and the left arrow closes it; Esc, a click outside it, the wheel or the window
// losing focus closes the menu.

import { entries } from './registry.js';

/** Where a right-click opens the menu: the plan's drawing and the 3D view's. */
const HOSTS = '#pv-canvas, #iso-canvas';
const ITEM = '#ctx-menu li[role="menuitem"]';

let open = null; // { root, all } while the menu is shown

/** The groups the menu shows now: each registered entry's list, in order, those that have entries. */
const groups = () =>
  entries('menus')
    .map((entry) => entry.items())
    .filter((items) => Array.isArray(items) && items.length);

function itemHtml(item, at) {
  const off = item.disabled ? ' aria-disabled="true"' : '';
  if (!item.items?.length) return `<li role="menuitem" tabindex="-1" data-ctx="${at}"${off}>${esc(item.label)}</li>`;
  const sub = item.items.map((one, i) => itemHtml(one, `${at}.${i}`)).join('');
  return (
    `<li role="menuitem" tabindex="-1" data-ctx="${at}"${off} aria-haspopup="menu" aria-expanded="false">${esc(item.label)}` +
    `<span class="ctx-more" aria-hidden="true">▸</span><ul class="ctx-sub" role="menu" hidden>${sub}</ul></li>`
  );
}

const menuHtml = (all) =>
  all.map((items, g) => items.map((item, i) => itemHtml(item, `${g}.${i}`)).join('')).join('<li role="separator" class="ctx-line"></li>');

/** The entry an item of the menu stands for, by its path: its group, then its place at each depth. */
function entryAt(all, path) {
  const [group, ...places] = path.split('.').map(Number);
  let list = all[group];
  let item = null;
  for (const at of places) {
    item = list?.[at];
    list = item?.items;
  }
  return item;
}

function closeMenu() {
  if (!open) return;
  open.root.remove();
  open = null;
}

/** Opens the menu at (x, y) in the window; false when no entry has anything to offer. */
function openMenu(x, y) {
  closeMenu();
  const all = groups();
  if (!all.length) return false;
  const root = document.createElement('ul');
  root.id = 'ctx-menu';
  root.className = 'ctx-menu';
  root.setAttribute('role', 'menu');
  root.setAttribute('aria-label', 'View menu');
  root.innerHTML = menuHtml(all);
  document.body.append(root);
  // Kept inside the window: moved left or up by what would fall outside it.
  const box = root.getBoundingClientRect();
  root.style.left = `${Math.max(0, Math.min(x, innerWidth - box.width))}px`;
  root.style.top = `${Math.max(0, Math.min(y, innerHeight - box.height))}px`;
  open = { root, all };
  root.querySelector('li[role="menuitem"]:not([aria-disabled])')?.focus();
  return true;
}

function showSub(li, on) {
  const sub = li.querySelector(':scope > ul');
  if (!sub) return;
  sub.hidden = !on;
  li.setAttribute('aria-expanded', String(on));
}

/** Runs what an item of the menu stands for, or opens its submenu. */
function run(li) {
  if (!open || !li || li.getAttribute('aria-disabled') === 'true') return;
  const item = entryAt(open.all, li.dataset.ctx);
  if (!item) return;
  if (item.items?.length) {
    showSub(li, true);
    li.querySelector(':scope > ul > li[role="menuitem"]:not([aria-disabled])')?.focus();
    return;
  }
  closeMenu();
  if (item.run) item.run();
  else ACT[item.act]?.(li);
}

document.addEventListener('contextmenu', (event) => {
  if (open?.root.contains(event.target)) {
    event.preventDefault();
    return;
  }
  closeMenu();
  if (!event.target.closest?.(HOSTS)) return;
  const dialog = document.getElementById('dlg');
  if (dialog && !dialog.hidden) return;
  if (openMenu(event.clientX, event.clientY)) event.preventDefault();
});

// A press outside the menu closes it; a click on an item runs it, and is the menu's alone.
document.addEventListener('pointerdown', (event) => {
  if (open && !open.root.contains(event.target)) closeMenu();
}, true);
document.addEventListener('click', (event) => {
  const li = event.target.closest?.(ITEM);
  if (!li) return;
  event.stopPropagation();
  run(li);
}, true);
document.addEventListener('pointerover', (event) => {
  const li = event.target.closest?.(ITEM);
  if (!li) return;
  for (const other of li.parentElement.querySelectorAll(':scope > li[aria-haspopup]')) if (other !== li) showSub(other, false);
  if (li.hasAttribute('aria-haspopup') && li.getAttribute('aria-disabled') !== 'true') showSub(li, true);
});

// The keys, while the menu is open: before every other listener, and each one it uses is its own (so Esc
// closes the menu and lets go of nothing chosen, core/selection.js).
addEventListener('keydown', (event) => {
  if (!open) return;
  const li = document.activeElement?.closest?.(ITEM);
  const parent = li?.parentElement.closest('li[aria-haspopup]');
  const siblings = li ? [...li.parentElement.querySelectorAll(':scope > li[role="menuitem"]')] : [];
  const move = (step) => siblings[(siblings.indexOf(li) + step + siblings.length) % siblings.length]?.focus();
  const take = () => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  if (event.key === 'Escape') {
    take();
    if (parent) {
      showSub(parent, false);
      parent.focus();
    } else closeMenu();
  } else if (event.key === 'ArrowDown' && li) {
    take();
    move(1);
  } else if (event.key === 'ArrowUp' && li) {
    take();
    move(-1);
  } else if (event.key === 'ArrowRight' && li?.hasAttribute('aria-haspopup')) {
    take();
    run(li);
  } else if (event.key === 'ArrowLeft' && parent) {
    take();
    showSub(parent, false);
    parent.focus();
  } else if ((event.key === 'Enter' || event.key === ' ') && li) {
    take();
    run(li);
  }
}, true);
addEventListener('wheel', closeMenu, { passive: true });
addEventListener('blur', closeMenu);

export { closeMenu, openMenu };
