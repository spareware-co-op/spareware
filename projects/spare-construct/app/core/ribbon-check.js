// What the live ribbon may hold (plan job 25.22, piece A154; note CON-A22-F1-P2-live-ribbon.md): every
// entry runs a command that this page and its server carry out. The page was laid out on the demo's
// mock-up, whose ribbon is full of actions that only change sample data or open screens the page does
// not have; none of them may show on the live page. This module says which entries of a ribbon config
// run nothing real, which are greyed out in every state a person can reach, and the rules for what
// runs. It is pure (no page; it reads only core/works.js, the frame's own lists): Node checks the rules
// (server/tests/browser/check_ribbon_real.mjs, run by construct-server.yml's page-checks job), and the
// page asks it of the ribbon it shows (core/ribbon.js, `window.spare.ribbonUnbacked()` and
// `window.spare.ribbonEntries()`), which the two-browser test asks in its section "The ribbon holds
// only real commands".

import { WORKS } from './works.js';

/**
 * Calls `visit(item, name, menu)` for every entry of a ribbon config (`{ tabs, contextual, quick, file }`,
 * the shared ribbon's shape: design/ribbon/README.md), with its place as `Where > Label`. Every entry
 * of a stack, a menu and a split button's menu is visited, after the entry whose menu it is;
 * separators and headings are not entries.
 */
function walk(config, visit) {
  const entry = (item, where) => {
    if (!item || item.sep || item.head) return;
    if (Array.isArray(item.stack)) {
      for (const one of item.stack) entry(one, where);
      return;
    }
    const name = `${where} > ${item.label ?? '(no label)'}`;
    const menu = Array.isArray(item.menu) ? item.menu : [];
    visit(item, name, menu);
    for (const one of menu) entry(one, name);
  };
  for (const tab of [...(config?.tabs ?? []), ...(config?.contextual ?? [])]) {
    for (const panel of tab.panels ?? []) {
      for (const item of panel.items ?? []) entry(item, `${tab.label} > ${panel.label}`);
    }
  }
  for (const item of config?.quick ?? []) entry(item, 'Quick access');
  for (const item of config?.file?.items ?? []) entry(item, 'File');
  for (const item of config?.file?.side?.items ?? []) entry(item, `File > ${config.file.side.head ?? 'Side'}`);
}

/**
 * The entries of a ribbon config that run nothing real, each as `Where > Label (act a)`. The ribbon
 * runs an entry's `act` when it has one, and only otherwise its own `run` function
 * (design/ribbon/ribbon.js draws `data-act` first), so an entry with an `act` is judged by its `act`
 * alone: it runs something when `runs(act, a)` accepts it. One with no `act` runs something when its
 * `run` is a function that is not a stub (`stub`); a dropdown with neither is real when its menu is
 * not empty and every entry of it is. Anything else (a placeholder, greyed out or not) runs nothing.
 */
function unbacked(config, runs) {
  const out = [];
  walk(config, (item, name, menu) => {
    if (item.act) {
      const act = String(item.act);
      if (!runs(act, item.a)) out.push(`${name} (${act}${item.a == null ? '' : ` ${item.a}`})`);
      return;
    }
    if (item.run !== undefined) {
      if (stub(item.run)) out.push(`${name} (runs nothing)`);
      return;
    }
    if (!menu.length) out.push(`${name} (runs nothing)`);
  });
  return out;
}

/** Every entry of a ribbon config, as `{ name, disabled }`: what the ribbon shows now. */
function shownEntries(config) {
  const out = [];
  walk(config, (item, name) => out.push({ name, disabled: Boolean(item.disabled) }));
  return out;
}

/**
 * The entries greyed out in every one of `seen` (each a `shownEntries` list, from the states a test
 * took the page through) that shows them: an entry that waits for something no state gives it is a
 * button that does nothing. An entry greyed out only until there is a model, a view, a step to undo
 * or a drawing is not named, once one of the states gave it that.
 */
function alwaysDisabled(seen) {
  const off = new Map();
  for (const shown of seen) {
    for (const { name, disabled } of shown) off.set(name, (off.get(name) ?? true) && disabled);
  }
  return [...off].filter(([, disabled]) => disabled).map(([name]) => name);
}

// A function body that does nothing, white space taken out: empty, or giving back nothing.
const EMPTY = new Set(['{}', '{return}', '{return;}', 'undefined', 'null', 'void0', '{returnundefined;}', '{returnnull;}']);
// One that only says the page's words for what is not connected yet (core/state.js, NOT_YET).
const ONLY_SAYS = /^\{?(return)?say\(NOT_YET\);?\}?$/;

/**
 * Whether a function is a stub: not a function, or one whose body does nothing or only says that it
 * is not connected yet. Its source text (`Function.prototype.toString`, the source as written) is all
 * the page can read of what a command does without running it; the body is what follows an arrow's
 * parameters, or a function's first brace after its parameter list.
 */
function stub(fn) {
  if (typeof fn !== 'function') return true;
  const text = Function.prototype.toString.call(fn).replace(/\s+/g, '');
  const arrow = /^(async)?(\([^)]*\)|[\w$]+)=>/.exec(text);
  const open = text.indexOf('{', text.indexOf(')'));
  const body = arrow ? text.slice(arrow[0].length) : open === -1 ? text : text.slice(open);
  return EMPTY.has(body) || ONLY_SAYS.test(body);
}

/**
 * The rules for what runs on the live page, from what the page has now:
 *   `commands`  the page's own commands (`ACT.stack...`, which the demo never defines), by name, each
 *               with its function;
 *   `tools`     each registered tool (register.tools) as `discipline:id`, with what takes its clicks
 *               in the plan (its `place` or `press`), or nothing;
 *   `plans`     the floor plans the page draws (the demo's `FLOORV` as the frame sets it);
 *   `screens`   the screens the page shows (core/works.js, LIVE_SCREENS);
 *   `open`      the views open in the view tabs (the demo's `OPEN`).
 * A page command runs when it is defined and is not a stub. A demo command runs only when the frame
 * keeps it (core/works.js, WORKS: everything else is stopped by the frame's click guard, which says it
 * is not connected), and then, for one that takes an argument the page may not have, only with one it
 * has: a plan it draws, a view tab that is open, a screen it shows, a tool that is registered with a
 * handler that is not a stub, one of the two palettes and the two display preferences the frame keeps.
 */
function pageRuns({ commands, tools, plans, screens, open }) {
  const real = (named) => new Set(Object.entries(named ?? {}).filter(([, fn]) => !stub(fn)).map(([name]) => name));
  const own = real(commands);
  const handled = real(tools);
  const has = (list, value) => list.includes(value);
  const rules = {
    view: (a) => has(plans, a),
    vtab: (a) => has(open, a),
    // A screen the page shows; `plan:<view>` also names a plan it draws.
    go: (a) => {
      const [screen, view] = String(a).split(':');
      return has(screens, screen) && (view === undefined || has(plans, view));
    },
    // A tool, from a discipline's tab (`discipline:id`) or by its id.
    dtool: (a) => handled.has(String(a)),
    tool: (a) => [...handled].some((tool) => tool.endsWith(`:${a}`)),
    uipal: (a) => a === 'props' || a === 'browser',
    pref: (a) => a === 'large' || a === 'contrast',
  };
  return (act, a) => {
    if (act.startsWith('stack')) return own.has(act);
    if (!WORKS.has(act)) return false;
    return rules[act] ? rules[act](a) === true : true;
  };
}

export { alwaysDisabled, pageRuns, shownEntries, stub, unbacked };
