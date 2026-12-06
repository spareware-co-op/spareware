// The bar at the top of every screen (piece A152): the buttons tools register there
// (register.topbar), in their order, right of the search and left of the person's account. The
// bar is the page's header, which no screen replaces, so a button here is on every screen once
// the person is signed in.

import { entries } from './registry.js';

/** Draws the registered buttons into the header, in place of any drawn before. */
function drawTopBar() {
  const bar = $('.rb-title .h-act');
  if (!bar) return;
  for (const drawn of bar.querySelectorAll('[data-topbar]')) drawn.remove();
  const account = $('#b-team');
  for (const entry of entries('topbar')) {
    const button = document.createElement('button');
    button.className = 'btn sm';
    button.dataset.topbar = entry.id;
    button.dataset.act = entry.act;
    button.setAttribute('aria-label', entry.label);
    if (entry.tip) button.title = entry.tip;
    button.innerHTML = `${entry.icon ? ic(entry.icon, 'sm') : ''}<span class="hide-s">${esc(entry.label)}</span>`;
    bar.insertBefore(button, account && account.parentElement === bar ? account : null);
  }
}

export { drawTopBar };
