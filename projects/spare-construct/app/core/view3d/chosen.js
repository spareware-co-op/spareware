// The properties palette for an element the 3D view draws and the plan does not (piece A155, plan
// job 25.11): one chosen in the 3D view on another level than the plan shows, or outside the plan's box.
//
// The plan's palette (core/plan.js) shows an element the page holds (`C.elements`, the plan's level)
// from its record. One the page does not hold has only what the 3D view was handed for it (its ID,
// kind and place: feeders/model.js) and what the server reads of it, so its palette is that: its kind,
// category and type (the type changed there, `element.type`), its parameters (an instance value typed
// there, `element.param`), and Delete, which sends it as a selection of one (`modify.delete`, which
// deletes it by its own kind's command). What its own tool adds to the palette (a wall's joins, a
// roof's pitches) is there when its level's plan is open.
//
// Depends on: the 3D view's store (`C.three.store.elementOf`), core/parameters.js (the parameters and
// the type, read as the plan's palette reads them), core/problems.js (a refusal of Delete, under it),
// the page's `typeSel`, `prow` and `esc`, and the registry's `selections` kind, after every tool's. It
// registers itself when it loads (core/view3d/index.js lists it).

import { register } from '../registry.js';
import { C } from '../state.js';
import { canEdit, problem } from '../problems.js';
import { parametersTable, paramsFor, typeCell } from '../parameters.js';

/** Where a refusal of Delete is shown: core/selection.js's place for it. */
const WHERE = 'selection';

/** The palette for element `id` when the 3D view draws it and the page does not hold it, else undefined. */
function drawnIn3d(id) {
  const el = C.three?.store.elementOf(id);
  if (!el || C.elements.has(id)) return undefined;
  const view = paramsFor({ el: { id, kind: el.kind }, hash: '3d' });
  const icon = ['wall', 'door', 'window'].includes(el.kind) ? el.kind : 'family';
  let html = typeSel(icon, esc(el.kind), `<b>${esc(id)}</b>`);
  html += `<table class="props" data-held-in-3d="${esc(id)}">${prow('Shown', 'In the 3D view: the plan shown does not draw it')}`;
  if (view) html += prow('Category', esc(view.category?.name || 'None')) + prow('Type', typeCell(view));
  html += '</table>';
  if (view?.parameters.length) html += parametersTable(view);
  const off = canEdit() ? '' : ' disabled';
  html += `<div class="pad"><button class="btn sm" data-act="stackdeletemany"${off}>Delete</button> <button class="btn sm" data-act="deselect">Deselect</button></div>`;
  return html + problem(WHERE);
}

register.selections({ id: 'drawn-in-3d', order: 90, selection: drawnIn3d });
