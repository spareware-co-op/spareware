// The boundary handles of floors, ceilings and roofs (plan job 25.5, piece A153; the handles
// themselves are boundary-grips.js). Each keeps its boundary in construct-slabs' stored form
// (construct-slabs' FORMAT.md, "The boundary": a sketch's points and lines, and each loop's edges by
// ID, each edge starting at its line's start), read here as corners in the model's grid steps. One
// held by its sketch's constraints has no handles: its dimensions change it. A drag sends the kind's
// own command with every corner and the ID of the edge from it, so each side keeps its name, a
// floor's slab edges and slope, and what a roof's edge does; the server checks the rest.

import { register } from '../../core/registry.js';
import { STEPS_PER_MM, placementOf } from '../../core/shapes.js';
import { typedLength } from '../architecture/grid.js';

const SLABS = [
  { id: 'floor', order: 10, op: 'floor', arg: 'boundary', cmd: 'floor.boundary', holes: true },
  { id: 'ceiling', order: 20, op: 'ceiling', arg: 'boundary', cmd: 'ceiling.boundary', holes: true },
  { id: 'roof', order: 30, op: 'roof', arg: 'footprint', cmd: 'roof.footprint', holes: false },
];

/** The element's own placement in grid steps: what its stored corners are measured from. */
function origin(el) {
  const { x, y } = placementOf(el);
  return [x, y].map((v) => Math.round(v * STEPS_PER_MM));
}

/** A stored boundary's loops as corners in the model, or why it has no handles. */
function loopsOf(el, arg) {
  const stored = el.recipe?.args?.[arg];
  const sketch = stored?.sketch;
  if (stored?.version !== 1 || !Array.isArray(sketch?.points) || !Array.isArray(sketch?.lines)) {
    return { why: 'Its boundary is not one these handles read.' };
  }
  if (sketch.constraints?.length) {
    return { why: 'Its boundary is held by its sketch’s dimensions and constraints: change those to change it.' };
  }
  const [ox, oy] = origin(el);
  const corners = (edges) => edges.map((edge) => {
    const point = sketch.points[sketch.lines[edge.line]?.start];
    return point && { id: edge.id, at: [point.x + ox, point.y + oy] };
  });
  const loops = [stored.outer ?? [], ...(stored.holes ?? [])].map(corners);
  if (!loops[0].length || loops.some((loop) => loop.some((corner) => !corner))) {
    return { why: 'Its boundary is not one these handles read.' };
  }
  return { loops };
}

/** The kind's command and arguments that give it `loops`, each corner typed exactly in its own frame. */
function sent(slab, el, loops) {
  const [ox, oy] = origin(el);
  const corners = (loop) => loop.map((corner) => ({
    id: corner.id,
    at: [corner.at[0] - ox, corner.at[1] - oy].map((steps) => typedLength(`length:q0:${steps}`)),
  }));
  const [outer, ...holes] = loops;
  const boundary = slab.holes ? { outer: corners(outer), holes: holes.map(corners) } : { outer: corners(outer) };
  return [slab.cmd, { element: el.id, [slab.arg]: boundary }];
}

for (const slab of SLABS) {
  register.grips({
    id: `${slab.id}-boundary`,
    order: slab.order,
    outline: (el) => (el.recipe?.owner === 'construct' && el.recipe.op === slab.op ? loopsOf(el, slab.arg) : undefined),
    send: (el, loops) => sent(slab, el, loops),
  });
}
