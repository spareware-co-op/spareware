// Tool: a floor's shape edits (job 14.15): points, split lines, supports and its type's variable layer.

import { provide } from '../../core/late.js';
import { manage } from '../../core/problems.js';
import { floorTypes, isFloor } from './floor.js';
import { slabShape } from './slab-shape.js';

// --- A floor's shape edits ---
// The points, split lines, supports, heights and reset are the shared slab shape tool's
// (slab-shape.js, `floor.shape.*`; piece A121 made it shared with ceilings and flat roofs). What a
// floor adds is its type's variable layer: a floor type with one layer marked variable keeps its
// structure flat and lets that layer take up the falls (`floor.type.layers` with one layer
// marked), shown as a row of its Shape part. The floor tool's palette asks for the part
// (`late.floorTopHtml`); the plan draws it as a layer over the elements.

/** The row that chooses the floor type's variable layer, once the type's layers have come. */
function floorVariableRow(e) {
  const ty = floorTypes()?.types.find((t) => t.id === e.props?.['@type']);
  if (!ty) return '';
  const chosen = ty.layers.findIndex((l) => l.variable);
  const options = [`<option value=""${chosen < 0 ? ' selected' : ''}>None: every layer follows the top</option>`];
  ty.layers.forEach((l, k) => {
    if (l.function !== 'membrane') options.push(`<option value="${k}"${k === chosen ? ' selected' : ''}>Layer ${k + 1}: ${esc(l.function)}, ${esc(l.thickness)}</option>`);
  });
  return prow('Variable layer', `<select class="inp" data-chg="stackfloorvariable" data-type="${esc(ty.id)}" data-key="floor-top-variable" aria-label="The floor type’s variable layer">${options.join('')}</select>`);
}

CHG.stackfloorvariable = (select) => {
  const ty = floorTypes()?.types.find((t) => t.id === select.dataset.type);
  if (!ty) return;
  const k = select.value === '' ? -1 : Number(select.value);
  const layers = ty.layers.map((l, at) => ({ function: l.function, thickness: l.thickness, material: l.material, ...(at === k ? { variable: true } : {}) }));
  manage('floor.type.layers', { type: ty.id, layers }, 'floor-top');
};

const floor = slabShape({ name: 'floor', isKind: isFloor, height: '-20 mm', extraRows: floorVariableRow });

// What files loaded before this one use from it, bound once it has loaded.
provide({ get floorTopHtml() { return floor.html; } });
