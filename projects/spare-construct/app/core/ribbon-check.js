// What the live ribbon may hold (plan job 25.22, piece A154; note CON-A22-F1-P2-live-ribbon.md): every
// entry runs a command that this page and its server carry out. The page was laid out on the demo's
// mock-up, whose ribbon is full of actions that only change sample data or open screens the page does
// not have; none of them may show on the live page. This module says which entries of a ribbon config
// run nothing real, and the rules for what runs. It is pure (no page, no imports): Node checks the
// rules (server/tests/browser/check_ribbon_real.mjs, run by construct-server.yml's page-checks job),
// and the page asks it of the ribbon it shows (core/ribbon.js, `window.spare.ribbonUnbacked()`), which
// the two-browser test asks in its section "The ribbon holds only real commands".

/**
 * The entries of a ribbon config (`{ tabs, contextual, quick, file }`, the shared ribbon's shape:
 * design/ribbon/README.md) that run nothing real, each as `Where > Label (act a)`. An entry runs
 * something when it has its own `run` function (a page's own tool, as Workshop's are), or an `act`
 * that `runs(act, a)` accepts; a dropdown with no action of its own is real when its menu is not empty
 * and every entry of it is. An entry that is only a placeholder (no action, no menu) runs nothing.
 * Every entry of a stack, a menu and a split button's menu is checked; separators and headings are not
 * entries.
 */
function unbacked(config, runs) {
  const out = [];
  const entry = (item, where) => {
    if (!item || item.sep || item.head) return;
    if (Array.isArray(item.stack)) {
      for (const one of item.stack) entry(one, where);
      return;
    }
    const name = `${where} > ${item.label ?? '(no label)'}`;
    const menu = Array.isArray(item.menu) ? item.menu : [];
    for (const one of menu) entry(one, name);
    if (typeof item.run === 'function') return;
    if (typeof item.act === 'string' && item.act !== '') {
      if (!runs(item.act, item.a)) out.push(`${name} (${item.act}${item.a == null ? '' : ` ${item.a}`})`);
      return;
    }
    if (!menu.length) out.push(`${name} (runs nothing)`);
  };
  for (const tab of [...(config?.tabs ?? []), ...(config?.contextual ?? [])]) {
    for (const panel of tab.panels ?? []) {
      for (const item of panel.items ?? []) entry(item, `${tab.label} > ${panel.label}`);
    }
  }
  for (const item of config?.quick ?? []) entry(item, 'Quick access');
  for (const item of config?.file?.items ?? []) entry(item, 'File');
  for (const item of config?.file?.side?.items ?? []) entry(item, `File > ${config.file.side.head ?? 'Side'}`);
  return out;
}

/**
 * The rules for what runs on the live page, from what the page has now:
 *   `commands`  the names of the page's own commands (`ACT.stack...`, which the demo never defines);
 *   `tools`     each registered tool as `discipline:id` (register.tools);
 *   `plans`     the floor plans the page draws (the demo's `FLOORV` as the frame sets it);
 *   `screens`   the screens the page shows (`plan` and `3d`; the frame shows every other one as not
 *               connected);
 *   `open`      the views open in the view tabs (the demo's `OPEN`).
 * A demo command the live page keeps (switching views, the palettes, the select tool, closing
 * views, the account) runs only with an argument the page has: a view tab that is open, a plan it
 * draws, a screen it shows, a tool that is registered. Anything else (the mock-up's actions on its
 * sample, `go` to a screen the page does not have, a tool no file registers) runs nothing.
 */
function pageRuns({ commands, tools, plans, screens, open }) {
  const has = (list, value) => list.includes(value);
  const rules = {
    // A view tab or a plan the page draws.
    view: (a) => has(plans, a),
    vtab: (a) => has(open, a),
    // A screen the page shows; `plan:<view>` also names a plan it draws.
    go: (a) => {
      const [screen, view] = String(a).split(':');
      return has(screens, screen) && (view === undefined || has(plans, view));
    },
    // A tool, from a discipline's tab (`discipline:id`) or by its id.
    dtool: (a) => has(tools, String(a)),
    tool: (a) => tools.some((tool) => tool.endsWith(`:${a}`)),
    // The two palettes, and the two display preferences the frame keeps.
    uipal: (a) => a === 'props' || a === 'browser',
    pref: (a) => a === 'large' || a === 'contrast',
  };
  // The frame's own commands with no argument: the select tool, letting go of a selection, closing
  // the other views, putting the palettes back; the account dialog (core/frame.js) and the warnings
  // part (tools/project/warnings.js), which the page took over.
  const always = new Set(['seltool', 'deselect', 'vcloseothers', 'dockreset', 'account', 'warnlist']);
  return (act, a) => {
    if (act.startsWith('stack')) return has(commands, act);
    if (always.has(act)) return true;
    return rules[act]?.(a) === true;
  };
}

export { pageRuns, unbacked };
