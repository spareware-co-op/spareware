// The right-click menu in a view (construct-standard 01-the-page.md 9.3, job 25.29): what is under the
// pointer and what is chosen decide its rows. Cancel comes first, as in the other program, and does what
// Esc does; every other row is a tool's own (register.menus, core/registry.js): its `items(event)` gives
// its rows for that right-click, each tool's rows a group with a line between groups. The menu is the
// ribbon's own (design/ribbon, `openMenuAt`): the same rows, keys and look as its other menus, and a
// row's underlined letter runs it. Nothing here knows any tool.
//
// Only in a 2D view for now (the plan pane); the 3D view's is the same menu once its picks are its own.

import { entries } from './registry.js';

/** The rows of the menu for a right-click: Cancel, then each entry's group. */
function rowsFor(event) {
  const rows = [{ label: 'Cancel', run: cancel }];
  for (const entry of entries('menus')) {
    const group = entry.items(event);
    if (!Array.isArray(group) || !group.length) continue;
    rows.push({ sep: 1 });
    for (const row of group) rows.push({ label: row.label, key: row.key, run: row.run, disabled: Boolean(row.disabled) });
  }
  return rows;
}

/** Cancel: what Esc does at the page (it ends the tool in use, or lets go of what is chosen). */
function cancel() {
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
}

/** Joins the menu to the page, once, when the frame is taken over (core/frame.js). */
function listenForMenus() {
  document.addEventListener('contextmenu', (event) => {
    if (!event.target.closest?.('#pv-canvas')) return;
    event.preventDefault();
    RB.openMenuAt(event.clientX, event.clientY, rowsFor(event), 'View');
  });
}

export { listenForMenus, rowsFor };
