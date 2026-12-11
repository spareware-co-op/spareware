// The outline handles of floor openings and shafts (plan job 25.5, piece A153; the handles
// themselves are boundary-grips.js). Each holds its outline as its recipe's `outline`: corners
// `[x, y]` in grid steps in its own frame (construct-openings' FORMAT.md), read here as corners in the
// model's grid steps; its edges have no IDs of their own. A drag sends `opening.outline` or
// `shaft.outline` with every corner typed exactly, and the server checks the rest: that it still
// lies inside its floor, clear of the floor's edge, of the other openings and of what is put on it.

import { register } from '../../core/registry.js';
import { STEPS_PER_MM, placementOf } from '../../core/shapes.js';
import { typedLength } from '../architecture/grid.js';

const VOIDS = [
  { id: 'floor-opening', order: 40, op: 'opening.floor', cmd: 'opening.outline' },
  { id: 'shaft', order: 50, op: 'shaft', cmd: 'shaft.outline' },
];

/** The element's own placement in grid steps: what its stored corners are measured from. */
function origin(el) {
  const { x, y } = placementOf(el);
  return [x, y].map((v) => Math.round(v * STEPS_PER_MM));
}

/** A stored outline as one loop of corners in the model, or why it has no handles. */
function loopsOf(el) {
  const outline = el.recipe?.args?.outline;
  const whole = (v) => Number.isSafeInteger(v);
  if (!Array.isArray(outline) || outline.length < 3 || !outline.every((p) => Array.isArray(p) && p.length === 2 && p.every(whole))) {
    return { why: 'Its outline is not one these handles read.' };
  }
  const [ox, oy] = origin(el);
  return { loops: [outline.map(([x, y]) => ({ at: [x + ox, y + oy] }))] };
}

/** The kind's command and arguments that give it `loops`, each corner typed exactly in its own frame. */
function sent(kind, el, [loop]) {
  const [ox, oy] = origin(el);
  const outline = loop.map((corner) => [corner.at[0] - ox, corner.at[1] - oy].map((steps) => typedLength(`length:q0:${steps}`)));
  return [kind.cmd, { element: el.id, outline }];
}

for (const kind of VOIDS) {
  register.grips({
    id: `${kind.id}-outline`,
    order: kind.order,
    outline: (el) => (el.recipe?.owner === 'construct' && el.recipe.op === kind.op ? loopsOf(el) : undefined),
    send: (el, loops) => sent(kind, el, loops),
  });
}
