// Detail items in a view: what the four detail tools share (Detail Line, Filled Region, Detail
// Component and Spot Slope, each in its own file beside this one).

import { register } from '../../core/registry.js';
import { C, api, modelUrl } from '../../core/state.js';
import { STEPS_PER_MM, steps } from '../../core/shapes.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage } from '../../core/problems.js';
import { claimedByOther, queueDraw, toModel } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { typedMm } from '../../core/placement.js';

// --- Detail items ---
// A detail item (construct-detailing's FORMAT.md, and the commands `detail.*` in construct-api's
// `cloud/detailing.rs`) belongs to one view: a detail line, a filled or masking region, a detail
// component placed or repeated along a line, a spot slope. It is made and changed only by its own
// commands through the same log, so each is one undo step and takes the claims every edit takes.
// The plan's picture of the open view (the server's drawing) already has every item drawn over the
// model, in the view it belongs to and in no other; this page draws nothing of the items' looks.
// What it adds is what a person works with: a thin band to pick each item by, a halo on the picked
// one, the words of a spot slope (worked out by the server from the floor or roof it reads, never
// stored, never worked out here), and the items' properties. It asks for the open view's items
// again (`GET .../views/<view>/detail`) whenever the log changes, as the dimensions do.
//
// A tool module (line.js, region.js, component.js, slope.js) registers its kind of item here with
// `registerKind` (how its items are listed, drawn to be picked, described and deleted); this file
// holds the one fetch, the one layer, the one pick, Delete and the ribbon's Delete, so a new kind
// of item adds a file and one line in tools/index.js and edits nothing here.

// listing: the server's answer for the open view (null until it has come); wanted: the view it is
// for; hover: where the pointer is, in the plan, while a detail tool is in use.
const DL = { wanted: null, listing: null, applied: 0, fetches: 0, timer: null, hover: null };
C.detail = DL; // the browser test reads this

const KINDS = [];
const SKETCHES = [];

/** The view the page holds the items of, or null. */
const detailKey = () => (C.model && C.openView ? `${C.model.id}/${C.openView}` : null);

/** A stored length as millimetres, exactly as the page holds it (a step is 1/6400 mm). */
const mmOf = (text) => steps(text) / STEPS_PER_MM;
/** A listed point as `[x, y]` in millimetres. */
const pointOf = (p) => [mmOf(p.x), mmOf(p.y)];
/** A point in millimetres as the typed point a command takes. */
const typedPoint = ([x, y]) => ({ x: typedMm(x), y: typedMm(y) });

/**
 * Adds a kind of item. `type`: its name in the markup; `items(listing)`: its items, each with an
 * `id`; `label`: its name for a person; `draw(item, scale, picked)`: the shapes to pick it by and its halo, as SVG; `anchor(item)`:
 * where another person's claim is named; `properties(item)`: the palette of a picked one;
 * `remove`: `{ cmd, key }`, the command that deletes one and its argument.
 */
function registerKind(def) {
  for (const field of ['type', 'label', 'items', 'draw', 'anchor', 'properties', 'remove']) {
    if (!def[field]) throw new TypeError(`registerKind(${def.type ?? '?'}): '${field}' is missing`);
  }
  KINDS.push(def);
}

/** A tool says when it has a sketch under way, so the pointer's moves draw it, and its last point, for the snaps' increments. */
function registerSketch(under, last = () => null) {
  SKETCHES.push({ under, last });
}

/** The item with this ID in the open view's listing, with its kind, or undefined. */
function itemOf(id) {
  if (!id || !DL.listing || DL.wanted !== detailKey()) return undefined;
  for (const kind of KINDS) {
    const item = kind.items(DL.listing).find((one) => one.id === id);
    if (item) return { kind, item };
  }
  return undefined;
}

// The modify tools (tools/modify) work on a view's detail items too: they ask which ids are items,
// and for a name and kind to show. A listed item has the shape of an element's `el` for that.
// A straight detail line gives its two stored points too, for Align and Offset (tools/modify/lines.js).
C.detailOf = (id) => {
  const found = itemOf(id);
  if (!found) return undefined;
  const straight = found.kind.type === 'line' && found.item.kind !== 'arc' && found.item.points?.length === 2;
  return { id, name: `${found.kind.label} ${id}`, kind: `detail ${found.kind.type}`, ...(straight ? { points: found.item.points } : {}) };
};

/**
 * An entry of the log arrived. The view's items are asked for again when it can have changed them: a
 * detail command, a modify command, an undo or a redo, a view command, or anything at all while a spot
 * slope is held (it reads a floor or a roof, which any edit may change). Nothing else asks the server.
 */
function detailChanged(entry) {
  if (!detailKey() || /^element[.](claim|release)$/.test(entry.cmd)) return;
  if (!/^(detail|modify|view)[.]|^edit[.](undo|redo)$/.test(entry.cmd) && !DL.listing?.slopes.length) return;
  clearTimeout(DL.timer);
  DL.timer = setTimeout(loadDetail, 120);
}

function forgetDetail() {
  Object.assign(DL, { wanted: null, listing: null, hover: null });
  clearTimeout(DL.timer);
}

/** Asks the server for the open view's detail items, worked out at the log's head. */
async function loadDetail() {
  const key = detailKey();
  if (!key) return;
  DL.fetches += 1;
  const started = DL.fetches;
  let answer;
  try {
    answer = await api(`${modelUrl(C.model.id)}/views/${encodeURIComponent(C.openView)}/detail`);
  } catch (error) {
    if (error.status !== 404) console.warn(`The detail items couldn’t be read: ${error.message}`);
    answer = null;
  }
  if (!answer || detailKey() !== key || started < DL.applied) return;
  DL.applied = started;
  const had = itemOf(S.sel);
  DL.listing = answer;
  // The picked item is gone (another person deleted it, or an undo took it back): nothing is picked.
  if (had && !itemOf(S.sel)) {
    S.sel = null;
    renderRibbon();
  }
  refreshSide();
  queueDraw();
}

/** Every item of the open view, to be picked, and the halo of the picked one; the plan's drawing calls this. */
function detailSvg(scale) {
  const key = detailKey();
  if (DL.wanted !== key) {
    Object.assign(DL, { wanted: key, listing: null });
    if (key) loadDetail();
  }
  if (!key || !DL.listing) return '';
  let svg = '';
  for (const kind of KINDS) {
    for (const item of kind.items(DL.listing)) {
      const picked = S.sel === item.id;
      const claim = claimedByOther(item.id);
      let g = kind.draw(item, scale, picked);
      if (claim) {
        const [x, y] = kind.anchor(item);
        g += TX(x, y + 330 * scale, scale, `${esc(claim.name)} editing`, 'claimt', 260);
      }
      svg += `<g class="dtl own" data-id="${esc(item.id)}" data-detail="${esc(item.id)}" data-detail-type="${kind.type}"${picked ? ' data-picked="yes"' : ''}>${g}</g>`;
    }
  }
  return svg;
}

/** The band a thin item is picked by, and its halo when picked: `shapes` is a function of the stroke's width. */
function band(scale, picked, shapes) {
  let g = shapes(`fill="none" stroke="transparent" stroke-width="${n0(260 * scale)}" pointer-events="stroke"`);
  if (picked) g += shapes(`fill="none" stroke="#1a73e8" stroke-opacity=".55" stroke-width="${n0(90 * scale)}" pointer-events="none"`);
  return g;
}

/** A select of a view's line styles: `current` chosen, `none` the words of no style (for a boundary), if any. */
function styleSelect(key, change, current, label, none) {
  const styles = DL.listing?.styles ?? [];
  const options = styles.map((s) => `<option value="${esc(s.style)}"${s.style === current ? ' selected' : ''}>${esc(s.name)}</option>`);
  if (none) options.unshift(`<option value=""${!current ? ' selected' : ''}>${esc(none)}</option>`);
  return `<select class="inp" data-chg="${change}" data-key="${key}" aria-label="${esc(label)}">${options.join('')}</select>`;
}

// In the plan, before the elements' own handlers: a click on an item's band with the select tool
// picks it.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select' || !event.target.closest?.('#pv-canvas svg')) return;
    const hit = event.target.closest('g.dtl.own');
    if (!hit) return;
    event.stopPropagation();
    select(hit.dataset.detail);
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  if (S.screen !== 'plan' || !SKETCHES.some((sketch) => sketch.under()) || !$('#pv-canvas svg')) return;
  const at = toModel(event);
  DL.hover = snapped(at, { from: SKETCHES.find((sketch) => sketch.under())?.last() ?? null });
  queueDraw();
});

// Delete removes the picked item.
const deleteBelow = ACT.stackdelete;
ACT.stackdelete = () => {
  const found = itemOf(S.sel);
  if (!found) {
    deleteBelow();
    return;
  }
  if (!canEdit()) return;
  const { kind, item } = found;
  manage(kind.remove.cmd, { [kind.remove.key]: item.id }, `detail:${item.id}`);
  S.sel = null;
  refresh();
};

/** The ribbon: Delete for a picked item. */
function detailRibbon(config) {
  const found = itemOf(S.sel);
  if (!found || !canEdit() || S.screen !== 'plan') return;
  config.contextual?.push({
    id: 'sel',
    key: `sel:${S.sel}`,
    group: 'Modify',
    label: 'Detail',
    panels: [
      { label: 'Detail', items: [{ label: 'Delete', icon: 'del', act: 'stackdelete', kbd: 'Delete' }] },
      { label: 'Selection', items: [{ label: 'Deselect', icon: 'x', act: 'deselect' }] },
    ],
  });
}

/** Puts a tool's button into the Annotate tab's Detail panel, after those already there from the tools. */
function annotateButton(config, id) {
  const panel = config.tabs?.find((tab) => tab.id === 'ann')?.panels.find((p) => p.label === 'Detail');
  if (!panel || panel.items.some((item) => item.a === `architecture:${id}`)) return;
  const own = panel.items.filter((item) => String(item.a).startsWith('architecture:detail-')).length;
  panel.items.splice(own, 0, DT_('architecture', id));
}

// What the shared part plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.layers({ id: 'detail-items', order: 42, over: (scale) => detailSvg(scale) });
register.picks({ id: 'detail-items', order: 42, pick: 'g.dtl.own', key: 'detail', kind: 'detail item' });
register.selections({
  id: 'detail-items',
  order: 30,
  selection: (id) => {
    const found = itemOf(id);
    return found ? found.kind.properties(found.item) : undefined;
  },
});
register.logs({ id: 'detail-items', order: 50, entry: (entry) => detailChanged(entry) });
register.models({ id: 'detail-items', order: 80, forget: () => forgetDetail() });
register.ribbons({ id: 'detail-items', order: 1030, ribbon: (config) => detailRibbon(config) });

export { DL, annotateButton, band, detailKey, mmOf, pointOf, registerKind, registerSketch, styleSelect, typedPoint };
