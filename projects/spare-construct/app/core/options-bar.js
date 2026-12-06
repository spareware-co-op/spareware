// The options bar (plan job 25.28; 01-the-page.md section 6): the row under the ribbon, as the
// other program has it. It starts with the name of the tab the ribbon shows for what is being
// done ("Modify | Place Wall" while the wall tool runs, "Modify | Walls" with a wall selected) and
// then holds the options of the tool in use that change from one use to the next: what the tool's
// own `options()` gives (register.tools). It is drawn again with the ribbon, and whenever a tool
// asks (`drawOptionsBar`) after one of its options changes or its first point is picked. A control
// keeps what is typed in it, the cursor, and a value sent but not yet answered (core/dialogs.js,
// redraw). The tool's own tab is built from the same entry's `tab()` (core/ribbon.js).

import { entries } from './registry.js';
import { redraw } from './dialogs.js';

/** The tool in use while it has a tab of its own (in a plan the page draws), as registered; else null. */
function runningTool() {
  if (S.screen !== 'plan' || S.tool === 'select' || FRAMEV[S.view]) return null;
  return entries('tools').find((tool) => tool.discipline === 'architecture' && tool.id === S.tool) ?? null;
}

/** The name the options bar starts with: the tool's tab, else a selection's own tab, else none. */
function tabName(config) {
  const contextual = config?.contextual ?? [];
  const tab = contextual.find((one) => one.id === 'tool') ?? contextual.find((one) => one.id === 'sel');
  return tab ? `${tab.group} | ${tab.label}` : '';
}

function optionsBarHtml() {
  const name = tabName(RB.cfg);
  let html = name ? `<span class="rb-ob-tab" data-optbar-tab>${esc(name)}</span>` : '';
  const own = runningTool()?.options?.();
  if (own) html += `<span class="rb-ob-own" data-optbar-tool="${esc(S.tool)}">${own}</span>`;
  return html;
}

/** Draws the options bar again, making it under the ribbon the first time. */
function drawOptionsBar() {
  let bar = $('#optbar');
  if (!bar) {
    const ribbon = $('#ribbon');
    if (!ribbon) return;
    bar = document.createElement('div');
    bar.id = 'optbar';
    bar.className = 'rb-optbar';
    bar.setAttribute('role', 'toolbar');
    bar.setAttribute('aria-label', 'Options bar');
    ribbon.after(bar);
  }
  redraw(bar, optionsBarHtml());
}

export { drawOptionsBar, runningTool, tabName };
