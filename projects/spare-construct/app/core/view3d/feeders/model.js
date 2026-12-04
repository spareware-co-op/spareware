// Feeder: the whole model, by cell, for the 3D view's store (piece A118).
//
// What it feeds. Every built element of the open model, on every level and wherever it stands, from
// the rows and displays the server already stores (core/view3d/whole.js reads them by cell, nearest
// the model's middle first, so the picture fills from the middle out), each stood at its height
// above the project's zero (core/view3d/heights.js). The level being edited stays with
// feeders/level.js, built here ahead of the log, and wins by element: this feeder never puts an
// element that feeder holds, and puts it again when that feeder lets it go (the person goes to
// another level, or deletes it).
//
// What keeps it right. The log: a deletion removes the element, and each checkpoint the server
// writes names the elements it built again, which are read again. A model closing lets it all go, and
// every request waiting or in flight is dropped or aborted with it; leaving the 3D view does the same
// to the requests (`pause`, what is held stays) and showing it again carries on (`resume`). Words
// for the view say what could not be loaded (`notice`).
//
// It starts on the first frame the 3D view is shown for a model, not before: a model nobody looks at
// in 3D costs nothing. It fits the view to the model's cells as soon as they are known and to the
// shapes once they have all come, unless the person has already turned the view (core/viewport3d.js).
//
// Interim: every element is drawn at its finest display; the coarser one the server also stores is
// for the detail step (plan job 15.6). Everything is held until the model closes; the memory step (plan
// job 15.7) lets far cells go. Each frame this feeder asks the store about every element it holds (a map lookup
// each), which is under a millisecond for a few thousand and is the first thing to replace with a
// list of what the other feeder let go when models are in the hundreds of thousands.
//
// Depends on: the page's state, `late` (the kinds that are not drawn), `storedMm`, the registry
// (`feeders3d`, `checkpoints`, `logs`), and whole.js and heights.js beside it.

import { late } from '../../late.js';
import { register } from '../../registry.js';
import { C, api, modelUrl } from '../../state.js';
import { storedMm } from '../../shapes.js';
import { forgetElement, know, levelRange, levelsKnown, levelsReady } from '../heights.js';
import { createWhole, paced, pieceFor } from '../whole.js';

const OWNER = 'model';
const HEADROOM = 4000; // mm above the highest level the first fit makes room for

let whole = null; // the keeper of the open model's elements
let forModel = null; // the model it keeps
let fitted = false; // whether the view was fitted to the cells' box
let fittedAll = false; // whether it was fitted to the shapes, once they had all come

const ask = () => C.three?.update();
const PACE = 250; // ms: while the model arrives the view is asked for a frame at most this often (see `paced`)

/** Whether the server's element is one the 3D view draws: not a room, a datum or a workshop part, and with triangles. */
const drawn = (entry) =>
  !late.isRoom(entry) && !late.isDatum(entry) && !late.isWorkshop(entry) && entry.display?.mesh?.indices?.length > 0;

/** The piece the store takes for what the server says of an element: its shape, standing at its height. */
function make(entry) {
  if (!drawn(entry)) {
    forgetElement(entry.id);
    return null;
  }
  know(entry.id, entry.elevation ? storedMm(entry.elevation) : 0);
  return pieceFor(entry, storedMm);
}

function start(model) {
  whole?.clear();
  forModel = model;
  fitted = false;
  fittedAll = false;
  whole = createWhole({
    get: (path, options) => api(path, options), // the options carry the signal that aborts the request
    make,
    kindOf: (id) => whole?.pieces.get(id)?.el.kind ?? C.elements.get(id)?.el.kind,
    changed: paced(ask, PACE),
  });
  whole.load(modelUrl(model));
}

/** Fits the view to the model's cells once they and the levels are known, so it stands where the model is while the shapes come. */
function fitToCells() {
  if (fitted || !whole?.box || !levelsKnown()) return;
  fitted = true;
  const [low, high] = levelRange() ?? [0, 0];
  const { min, max } = whole.box;
  C.three?.fitTo?.({ min: [min[0], min[1], Math.min(0, low)], max: [max[0], max[1], high + HEADROOM] });
}

register.feeders3d({
  id: 'model',
  order: 20,
  feed(store) {
    const model = C.model?.id;
    if (!model) return;
    levelsReady();
    if (model !== forModel) start(model);
    whole.resume(); // the view is shown (this runs only on a frame that shows it): it carries on if a pause stopped it
    fitToCells();
    const taken = whole.take();
    try {
      const changed = new Set(taken.dirty);
      const lost = taken.gone.filter((id) => store.ownerOf(id) === OWNER);
      if (lost.length > 0) store.dropMany(lost);
      // Each piece the store lacks (the level feeder let it go) or this feeder holds in an older form.
      const put = [];
      for (const [id, piece] of whole.pieces) {
        const owner = store.ownerOf(id);
        if (owner === undefined || (owner === OWNER && changed.has(id))) put.push(piece);
      }
      if (put.length > 0) store.putMany(put, OWNER);
      // The shapes have all come and are in the store: the view is fitted to them (as before it was fitted to the cells).
      if (!fittedAll && whole.stats().done !== null && !whole.stats().error) {
        fittedAll = true;
        C.three?.fit?.();
      }
    } catch (error) {
      whole.giveBack(taken);
      throw error;
    }
  },
  forget(store) {
    whole?.clear();
    whole = null;
    forModel = null;
    store.clear(OWNER);
  },
  // The 3D view is left: what was being fetched is stopped, and nothing more is asked for until it is shown again.
  pause() {
    whole?.pause();
  },
  resume() {
    whole?.resume();
  },
  // Words for the view when part of the model could not be loaded, or null.
  notice() {
    const figures = whole?.stats();
    if (!figures || (!figures.error && !figures.failed && !figures.groups_failed)) return null;
    const lacking = [];
    if (figures.groups_failed) lacking.push(`${figures.groups_failed} of ${figures.groups} parts of the model could not be read`);
    if (figures.failed) lacking.push(`${figures.failed} elements could not be loaded`);
    if (lacking.length === 0) return `The model could not be loaded (${figures.error}).`;
    return `${lacking.join(' and ')}, so they are missing from this view. The rest is shown. (${figures.error})`;
  },
  stats: () => (whole ? { ...whole.stats(), model: forModel } : null),
});

// What the server built again is read again, element by element (or every cell, when many).
register.checkpoints({
  id: 'view3d-model',
  checkpoint(entry) {
    if (whole && entry.target === forModel) whole.refresh(Object.keys(entry.args?.bodies ?? {}));
  },
});

// A deleted element goes at once, from the entry that says so.
register.logs({
  id: 'view3d-model',
  entry(entry) {
    if (!whole || entry.target !== forModel) return;
    for (const change of entry.changes ?? []) {
      if (change.after) continue;
      whole.remove(change.piece);
      forgetElement(change.piece);
    }
  },
});
