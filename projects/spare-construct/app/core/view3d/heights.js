// How high an element stands, for the 3D view (piece A118): the one place the level feeder and the
// model feeder agree on a height, so an element looks the same whichever of them holds it.
//
// What it holds. The open model's levels (id -> height above the project's zero, mm), read from the
// server's `/levels` once the 3D view first asks and again when a log entry changes a level; and the
// height the server itself built each element at (`known`), which the model feeder fills from the
// rows it reads. The server's is the truth: its elevation is the level's height plus the element's
// offset, and for a ceiling it is lifted by its type's thickness, which a page cannot work out. For
// an element the server has not built yet (one just drawn on the level being edited) the height is
// the level's plus the element's own offset (`@level.offset`), as the server will work it out for
// everything but a ceiling.
//
// What it promises. `elevationMm(el)` is a number of millimetres, or null while the levels have not
// come (the level feeder then waits rather than draw an element at the ground and move it). An
// element on no level stands at 0. A `/levels` that fails counts as having come with no levels, so a
// failing server leaves the 3D view as it was before levels counted, not empty.
//
// Depends on: the page's state (`C`, `api`, `levelIdOf`), the registry (`logs`, `models`), `storedMm`.
// Nothing here draws; a change asks the 3D view for a frame (`C.three.update`), which feeds again,
// and the plan for a redraw (a slanted wall there is cut at a height above its base).

import { register } from '../registry.js';
import { C, api, levelIdOf, modelUrl } from '../state.js';
import { storedMm } from '../shapes.js';
import { UNDOING } from '../undo.js';
import { drawPlan } from '../plan.js';

let levels = null; // id -> mm, or null until the open model's levels have come
let loadedFor = null; // the model `levels` are of, or being fetched for
const known = new Map(); // element id -> mm the server built it at

// The plan draws a slanted wall where its cut plane crosses it, from its base's height
// (tools/architecture/wall-slant-plan.js): it is drawn again too.
const ask = () => {
  C.three?.update();
  drawPlan();
};

/** Reads the open model's levels, once per model and again after `again()`. */
function load(model) {
  loadedFor = model;
  api(`${modelUrl(model)}/levels`)
    .then((list) => {
      if (loadedFor !== model) return;
      levels = new Map(list.map((level) => [level.id, storedMm(level.elevation)]));
    })
    .catch((error) => {
      console.error(`The 3D view could not read the levels: ${error.message}`);
      if (loadedFor === model) levels = new Map();
    })
    .finally(ask);
}

/** Starts reading the levels of the open model if that has not begun; true once they have come. */
export function levelsReady() {
  const model = C.model?.id;
  if (!model) return false;
  if (loadedFor !== model) {
    levels = null;
    known.clear();
    load(model);
  }
  return levels !== null;
}

/** Whether the levels have come (or failed to: then there are none). */
export const levelsKnown = () => levels !== null;

/** The height of level `id`, mm, or undefined for one the model does not list. */
export const heightOf = (id) => levels?.get(id);

/** Every level's height, mm, as `[lowest, highest]`, or null when there are none yet. */
export function levelRange() {
  if (!levels?.size) return null;
  const heights = [...levels.values()];
  return [Math.min(...heights), Math.max(...heights)];
}

/**
 * How high `el`'s base stands above the project's zero, mm: what the server built it at when it
 * has, else its level's height plus its own offset; null while the levels are still on their way.
 */
export function elevationMm(el) {
  if (known.has(el.id)) return known.get(el.id);
  if (!levelsReady()) return null;
  const level = levelIdOf(el);
  if (!level) return 0;
  const base = levels.get(level) ?? 0;
  const offset = el.props?.['@level.offset'];
  return base + (offset === undefined ? 0 : storedMm(offset));
}

/** Notes that the server built element `id` with its base at `mm`. */
export const know = (id, mm) => known.set(id, mm);

/** Forgets what the server built element `id` at (it was deleted, or it no longer builds). */
export const forgetElement = (id) => known.delete(id);

// A level made, moved, renamed or deleted, or an undo or redo (which may be of one), changes the
// heights: read them again.
register.logs({
  id: 'view3d-heights',
  order: 5,
  entry(entry) {
    if (loadedFor && (/^level\./.test(entry.cmd) || UNDOING.has(entry.cmd))) load(loadedFor);
  },
});

// A model closing: what was read of it goes.
register.models({
  id: 'view3d-heights',
  order: 91,
  forget() {
    levels = null;
    loadedFor = null;
    known.clear();
  },
});
