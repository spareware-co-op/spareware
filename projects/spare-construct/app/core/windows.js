// View windows (plan job 11.1d; construct-standard 01-the-page.md, section 3). Every open view is a
// tab, as before; Tile views (WT, and View > Windows) lays every open view side by side, each under a
// title bar with its name and a close cross, and Tab views (TW) puts them back as tabs. The active
// view has a marked border; a press in another view makes that one active without losing the
// running tool (start a wall in the plan, watch it in 3D, finish it in the plan): its first press
// only activates it. Ctrl+Tab and Ctrl+Shift+Tab go to the next and the previous view (a browser tab
// keeps Ctrl+Tab for itself; a page opened as its own window gets it). Hovering a tab or a title bar
// says the model's name and the view's. Close inactive views (View > Windows) closes all but the
// active view, greyed with one open. Tiled or not is kept in the browser for the next visit.
//
// How it is laid out. The page has one screen (a `section.screen`) for each kind of view: every plan,
// section and elevation is drawn in the one plan pane, the 3D view in its own, Transport and Workshop
// each in their own frame. A screen is never moved in the page (a frame moved is loaded again), so
// tiling places the screens where they stand in a CSS grid of the views' area: each tile a title
// row and a body row. A screen shows the view last shown in it, live: the 3D view is drawn as the
// plan is edited, and the plan is drawn while the 3D view is active. A view whose screen shows another
// view (a second plan while the first is active) is shown as its picture: its drawing as it was when it
// was last drawn, kept when the plan pane drew another view over it, with nothing in it to click but
// the picture itself, which activates it.
//
// The layout is plain functions that touch nothing of the page; tests/browser/check_windows.mjs runs
// them in Node. `takeOverWindows()` joins them to the page, once, when the frame is taken over
// (core/frame.js), after the navigation's own take-over, so its refresh runs last.

import { register } from './registry.js';

/** The key the tiled choice is kept under in the browser. */
const KEPT_AS = 'sw-windows:construct';
/** Narrower than this, the views stay tabs (01-the-page.md: a phone shows one view at a time). */
const NARROW = '(max-width: 640px)';

/**
 * Where `n` tiles go: as square a grid as holds them (cols = ceil(sqrt n), rows = ceil(n / cols)),
 * filled a row at a time, the last tile reaching across the columns its row leaves over. Each
 * { row, col, span }, counted from 0.
 */
function tilePlaces(n) {
  if (!(Number.isInteger(n) && n > 0)) return [];
  const cols = Math.ceil(Math.sqrt(n));
  const places = [];
  for (let i = 0; i < n; i += 1) places.push({ row: Math.floor(i / cols), col: i % cols, span: 1 });
  const last = places[n - 1];
  last.span = cols - last.col;
  return places;
}

/** The size of the grid `n` tiles take: { cols, rows }. */
function gridOf(n) {
  if (!(Number.isInteger(n) && n > 0)) return { cols: 0, rows: 0 };
  const cols = Math.ceil(Math.sqrt(n));
  return { cols, rows: Math.ceil(n / cols) };
}

/** The screen a view is shown in: `plan:transport` in Transport's own frame (`frames`, the demo's
 *  FRAMEV), any other plan view in the plan pane, any other view in the screen its key names. */
function screenOf(key, frames = {}) {
  const [screen, view] = String(key).split(':');
  return screen === 'plan' && view && frames[view] ? frames[view] : screen;
}

/**
 * The tiles for the open views (`open`, in order), `active` the view shown, `last` the view each
 * screen last showed ({ screen: key }): each { key, screen, live }, `live` true where the screen shows
 * this view (the active view, and the view each other screen last showed), false where the view is
 * shown as its picture.
 */
function tilesFor(open, active, last, frames = {}) {
  const activeScreen = screenOf(active, frames);
  return open.map((key) => {
    const screen = screenOf(key, frames);
    const live = key === active || (screen !== activeScreen && last[screen] === key);
    return { key, screen, live };
  });
}

/** The view `step` places on from `active` among the open ones, round from the end to the start. */
function nextOf(open, active, step) {
  if (!open.length) return null;
  const at = open.indexOf(active);
  if (at < 0) return open[0];
  return open[(((at + step) % open.length) + open.length) % open.length];
}

/** The words a tab or a title bar says when hovered: the model's name and the view's. */
const hoverWords = (model, view) => (model ? `${model} : ${view}` : view);

/** The attributes a picture of a view keeps from its drawing: none that picks, claims or runs anything. */
const PICKS = ['data-id', 'data-act', 'data-a', 'data-chg', 'data-key', 'tabindex', 'role'];

/** Whether the views are laid out as tiles: Tile views is on, the window is wide enough (a narrow one
 *  keeps tabs) and a view is open. */
const tilesNow = (tiledOn, narrowNow, openCount) => tiledOn && !narrowNow && openCount > 0;

/** Whether a mouse event of `kind` ('mousedown', 'mouseup' or 'click') is the press's that activated a
 *  view (`held`: from that press until just after it is let go), and so not the view's. A click made
 *  from the keyboard (Enter or Space on a button: `detail` 0, no press at all) never is. */
const swallows = (held, kind, detail) => held && (kind !== 'click' || detail > 0);

// --- On the page ---

let tiled = false;
const lastOn = {};
/** Each plan view's last drawing, taken from the plan pane as it drew another over it (by its key). */
const pictures = new Map();
/** A press that activated a view is held (until just after it is let go): its own click is not the view's. */
let swallowClick = false;

const narrow = () => typeof matchMedia === 'function' && matchMedia(NARROW).matches;
const keep = () => {
  try {
    localStorage.setItem(KEPT_AS, tiled ? 'tiled' : 'tabs');
  } catch {
    // Storage refused (a private window): the choice lasts while the page is open.
  }
};
const kept = () => {
  try {
    return localStorage.getItem(KEPT_AS) === 'tiled';
  } catch {
    return false;
  }
};

/** A view's words when hovered, from the open model's name (the connection's state, core/state.js,
 *  which the page holds as window.spare). */
const hoverOf = (key) => hoverWords(window.spare?.model?.name, viewName(key));

/** A copy of a drawing that picks nothing: no element ids, no commands, its own ids renamed. */
function pictureOf(svg, key) {
  const copy = svg.cloneNode(true);
  const suffix = `~${key.replace(/[^\w-]/g, '-')}`;
  const renamed = new Map();
  for (const node of [copy, ...copy.querySelectorAll('*')]) {
    for (const name of PICKS) node.removeAttribute(name);
    if (node.id) {
      renamed.set(node.id, node.id + suffix);
      node.id += suffix;
    }
  }
  if (renamed.size) {
    for (const node of [copy, ...copy.querySelectorAll('*')]) {
      for (const attr of [...node.attributes]) {
        const value = attr.value.replace(/url\(#([^)]+)\)/g, (all, id) => (renamed.has(id) ? `url(#${renamed.get(id)})` : all));
        const next = value.startsWith('#') && renamed.has(value.slice(1)) ? `#${renamed.get(value.slice(1))}` : value;
        if (next !== attr.value) attr.value = next;
      }
    }
  }
  copy.setAttribute('aria-hidden', 'true');
  return copy;
}

/** A tile's title bar: the view's icon and name (a press activates it) and its close cross. */
function titleBar(key, on) {
  const bar = document.createElement('div');
  bar.className = `tile-bar${on ? ' tile-on' : ''}`;
  bar.dataset.tile = key;
  bar.title = hoverOf(key);
  bar.innerHTML =
    `<button type="button" data-act="stackvwin" data-a="${esc(key)}"${on ? ' aria-current="page"' : ''}>${ic(viewIcon(key), 'sm')}<span>${esc(viewName(key))}</span></button>` +
    `<button type="button" class="rb-x" data-act="vclose" data-a="${esc(key)}" aria-label="Close ${esc(viewName(key))}" title="Close">${ic('x', 'sm')}</button>`;
  return bar;
}

/** A view shown as its picture: one button that activates it. */
function pictureTile(key) {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'vpic tile';
  button.dataset.act = 'stackvwin';
  button.dataset.a = key;
  button.dataset.tile = key;
  button.setAttribute('aria-label', `Show ${viewName(key)}`);
  const canvas = document.createElement('div');
  canvas.className = 'canvas';
  canvas.inert = true;
  const drawn = pictures.get(key);
  if (drawn) canvas.append(pictureOf(drawn, key));
  else canvas.innerHTML = `<p class="pad faint">${esc(viewName(key))}</p>`;
  button.append(canvas);
  return button;
}

/** Lays the views out: tiled, each screen where its tiles fall; or as tabs, as the demo shows them. */
function arrange() {
  const views = $('#main .views');
  if (!views) return;
  for (const made of views.querySelectorAll(':scope > .tile-bar, :scope > .vpic')) made.remove();
  const screens = [...views.querySelectorAll(':scope > .screen')];
  const tiling = tilesNow(tiled, narrow(), OPEN.length);
  $('#main').classList.toggle('tiled', tiling);
  views.classList.toggle('tiled', tiling);
  for (const screen of screens) {
    screen.classList.remove('tile', 'tile-on');
    screen.style.gridArea = '';
    delete screen.dataset.tile;
  }
  if (!tiling) {
    views.style.gridTemplateColumns = '';
    views.style.gridTemplateRows = '';
    const on = `sc-${screenOf(curView(), FRAMEV)}`;
    for (const screen of screens) screen.classList.toggle('on', screen.id === on);
    return;
  }
  const active = curView();
  const tiles = tilesFor(OPEN, active, lastOn, FRAMEV);
  const places = tilePlaces(tiles.length);
  const { cols, rows } = gridOf(tiles.length);
  views.style.gridTemplateColumns = `repeat(${cols}, minmax(0, 1fr))`;
  views.style.gridTemplateRows = Array.from({ length: rows }, () => 'auto minmax(0, 1fr)').join(' ');
  const shown = new Set();
  tiles.forEach((tile, i) => {
    const { row, col, span } = places[i];
    const on = tile.key === active;
    const bar = titleBar(tile.key, on);
    bar.style.gridArea = `${2 * row + 1} / ${col + 1} / span 1 / span ${span}`;
    views.append(bar);
    const area = `${2 * row + 2} / ${col + 1} / span 1 / span ${span}`;
    const screen = tile.live ? $(`#sc-${tile.screen}`) : null;
    if (screen) {
      screen.classList.add('on', 'tile');
      screen.classList.toggle('tile-on', on);
      screen.dataset.tile = tile.key;
      screen.style.gridArea = area;
      shown.add(screen);
    } else {
      const picture = pictureTile(tile.key);
      picture.style.gridArea = area;
      views.append(picture);
    }
  });
  for (const screen of screens) if (!shown.has(screen)) screen.classList.remove('on');
}

/** Makes `key` the active view, keeping the running tool and what it holds (S.tool, S.pend). */
function activate(key) {
  if (!OPEN.includes(key) || key === curView()) return;
  S.keepTool = key.split(':')[0];
  go(key);
}

/** Tile views (WT) or Tab views (TW). */
function setTiled(on) {
  tiled = on;
  keep();
  arrange();
  renderRibbon();
}

/** The plan pane's drawings, each kept as its view's picture when the pane draws another over it. */
function watchPictures() {
  const pane = $('#sc-plan');
  if (!pane || typeof MutationObserver !== 'function') return;
  new MutationObserver((changes) => {
    for (const change of changes) {
      for (const node of change.removedNodes) {
        if (node.nodeType !== 1) continue;
        // The drawing itself, or (the pane drawn again whole) the drawing inside what was taken away.
        const drawings = node.matches('svg.dw[data-view]') ? [node] : node.querySelectorAll('svg.dw[data-view]');
        for (const drawing of drawings) pictures.set(`plan:${drawing.dataset.view}`, drawing);
      }
    }
    for (const key of [...pictures.keys()]) if (!OPEN.includes(key)) pictures.delete(key);
  }).observe(pane, { childList: true, subtree: true });
}

/** View > Windows: Switch windows, Tile views and Tab views, Close inactive views, as the other program names them. */
function windowsRibbon(config) {
  const windows = config.tabs?.find((tab) => tab.id === 'view')?.panels.find((panel) => panel.label === 'Windows');
  if (!windows) return;
  const [switching, ...rest] = windows.items;
  const others = rest.flatMap((item) => item.stack ?? [item]);
  const closing = others.find((item) => item.act === 'vcloseothers');
  const ui = others.filter((item) => item !== closing);
  if (switching?.menu) switching.label = 'Switch windows';
  const items = [];
  if (switching) items.push(switching);
  items.push({
    stack: [
      { label: 'Tile views', icon: 'tileviews', act: 'stacktile', kbd: 'WT', tip: 'Every open view side by side.', pressed: tiled },
      { label: 'Tab views', icon: 'tabviews', act: 'stacktabs', kbd: 'TW', tip: 'The open views as tabs, one shown at a time.', pressed: !tiled },
    ],
  });
  items.push({
    stack: [
      ...(closing ? [{ ...closing, label: 'Close inactive views', disabled: OPEN.length < 2 }] : []),
      ...ui,
    ],
  });
  windows.items = items;
}

// The icons, drawn to the family's rules (24 by 24, a 1.5 stroke, `f` for the fill): two panes side by
// side, and a tab over a pane.
const ICONS = {
  tileviews: '<rect class="f" x="3" y="4" width="8" height="16" rx="1"/><rect class="f" x="13" y="4" width="8" height="16" rx="1"/>',
  tabviews: '<path d="M3 8V5a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v3"/><rect class="f" x="3" y="8" width="18" height="12" rx="1"/>',
};

/**
 * Joins view windows to the page, once, when the frame is taken over: every refresh lays the views
 * out after it has drawn them; a press in an inactive view activates it; WT, TW, Ctrl+Tab and the
 * ribbon's buttons change the layout or the view; tabs say their model and view when hovered.
 */
function takeOverWindows() {
  tiled = kept();
  if (typeof SpareIcons === 'object') SpareIcons.install(ICONS);
  const refreshPage = refresh;
  refresh = () => {
    refreshPage();
    const now = curView();
    lastOn[screenOf(now, FRAMEV)] = now;
    arrange();
  };
  const drawTabs = renderViewTabs;
  renderViewTabs = () => {
    drawTabs();
    for (const button of $$('#vtabs button[data-act="vtab"]')) button.title = hoverOf(button.dataset.a);
  };
  ACT.stackvwin = (button) => activate(button.dataset.a);
  ACT.stacktile = () => setTiled(true);
  ACT.stacktabs = () => setTiled(false);
  // A press in a live view that is not the active one only activates it: nothing in it is picked.
  window.addEventListener(
    'pointerdown',
    (event) => {
      const tile = event.target instanceof Element ? event.target.closest('.views.tiled > .screen.tile:not(.tile-on)') : null;
      if (!tile) {
        swallowClick = false;
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      swallowClick = true;
      activate(tile.dataset.tile);
    },
    true,
  );
  for (const kind of ['mousedown', 'mouseup', 'click']) {
    window.addEventListener(
      kind,
      (event) => {
        const own = swallows(swallowClick, kind, event.detail);
        if (kind === 'click') swallowClick = false;
        if (!own) return;
        event.preventDefault();
        event.stopImmediatePropagation();
      },
      true,
    );
  }
  // The press ends when it is let go, just after its own click (the browser sends the click in the
  // same turn), or when the browser gives it up: a press dragged off the page leaves nothing held.
  window.addEventListener('pointerup', () => {
    if (swallowClick) setTimeout(() => { swallowClick = false; }, 0);
  }, true);
  window.addEventListener('pointercancel', () => { swallowClick = false; }, true);
  window.addEventListener('keydown', (event) => {
    if (event.key !== 'Tab' || !event.ctrlKey || event.altKey || event.metaKey || event.defaultPrevented) return;
    const next = nextOf(OPEN, curView(), event.shiftKey ? -1 : 1);
    if (!next || next === curView()) return;
    event.preventDefault();
    activate(next);
  });
  if (typeof matchMedia === 'function') matchMedia(NARROW).addEventListener?.('change', arrange);
  watchPictures();
}

register.ribbons({ id: 'view-windows', order: 95, ribbon: windowsRibbon });
register.models({ id: 'view-windows', order: 96, forget: () => pictures.clear() });
register.shortcuts({ id: 'tile-views', label: 'Tile views', keys: ['WT'], run: () => setTiled(true) });
register.shortcuts({ id: 'tab-views', label: 'Tab views', keys: ['TW'], run: () => setTiled(false) });

export { KEPT_AS, NARROW, PICKS, gridOf, hoverWords, nextOf, screenOf, swallows, takeOverWindows, tilePlaces, tilesFor, tilesNow };
