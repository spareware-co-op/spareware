// Tool: the wall tool's Placement panel (plan job 25.28; construct-standard 02, part B), its two
// ways of placing walls along what is already there:
// - Place by room: a click inside a room places a wall along every side of its boundary, inside it,
//   holes too. The boundary is the room's loops as the server filled them (the walls' faces toward
//   the room), never worked out here.
// - Place by segment: hovering near a wall's face shows the wall that will run along it; a click
//   places it, against that face, its body away from the wall. Straight and curved walls both;
//   curtain walls and room separation lines are not walls the server fills with layers, so they
//   are never offered.
// Each wall placed has the chosen type and the options bar's top and height, its exterior finish
// face on the line it follows (the geometry is wall-shapes.js), and is one `wall.draw`, sent by
// wall-draw.js like every other wall.

import { register } from '../../core/registry.js';
import { C, inThisPlan } from '../../core/state.js';
import { ARC, LAYERED, STEPS_PER_MM, arcOf, lineOf } from '../../core/shapes.js';
import { queueDraw, toModel } from '../../core/plan.js';
import * as shapes from './wall-shapes.js';

// A room is a record of kind `room` (room.js). It is read here by its kind, not by importing room.js,
// which would load the room tool ahead of the tools index.js lists before it and change the order
// they register their buttons and layers in.
const isRoom = (record) => record?.kind === 'room';

// The two ways, as the Draw panel's: the way's key, its name, and the ribbon's icon for it.
const PLACEMENTS = [
  ['room', 'Place by room', 'zone'],
  ['segment', 'Place by segment', 'wall'],
];
const PLACING = new Set(PLACEMENTS.map(([way]) => way));
// How near a face the pointer must be for the face to be offered, in millimetres.
const REACH_MM = 400;

const placing = () => S.tool === 'wall' && PLACING.has(C.wallTool.shape);
const mm = (stepsXY, at) => [stepsXY[0] / STEPS_PER_MM + at.x, stepsXY[1] / STEPS_PER_MM + at.y];

/**
 * A wall's line in the model, in millimetres (`{start, end}`, with `centre` and `turn` when
 * curved), and its two finish faces' offsets to the right of it; null until it is filled.
 */
function wallLine(piece) {
  const at = piece.el.placement;
  if (piece.el.recipe.op === ARC) {
    const arc = arcOf(piece);
    if (!arc) return null;
    const point = (angle) => mm([arc.centre[0] + arc.radius * Math.cos(angle), arc.centre[1] + arc.radius * Math.sin(angle)], at);
    const to = arc.left ? arc.from + arc.sweep : arc.from - arc.sweep;
    const line = { start: point(arc.from), end: point(to), centre: mm(arc.centre, at), turn: arc.left ? 'left' : 'right' };
    return { line, exterior: arc.exterior / STEPS_PER_MM, interior: arc.interior / STEPS_PER_MM };
  }
  const found = lineOf(piece);
  if (!found) return null;
  return { line: { start: mm(found.start, at), end: mm(found.end, at) }, exterior: found.exterior / STEPS_PER_MM, interior: found.interior / STEPS_PER_MM };
}

/** The wall to place along the face of a wall nearest `p` in this plan, within reach; null for none. */
function segmentAt(p) {
  let best = null;
  for (const piece of C.elements.values()) {
    const op = piece.el.recipe?.op;
    if ((op !== LAYERED && op !== ARC) || !inThisPlan(piece.el)) continue;
    const found = wallLine(piece);
    if (!found) continue;
    for (const [offset, other] of [[found.exterior, found.interior], [found.interior, found.exterior]]) {
      const face = shapes.faceOf(found.line, offset);
      const distance = face ? shapes.faceDistance(face, p) : Infinity;
      if (distance <= REACH_MM && (!best || distance < best.distance)) best = { distance, wall: shapes.faceWall(found.line, offset, other), against: piece.el.id };
    }
  }
  return best?.wall ? best : null;
}

/** The loops, in millimetres, of the room in this plan that `p` is inside; null for none. */
function roomAt(p) {
  for (const piece of C.elements.values()) {
    const loops = piece.fill?.recipe?.args?.loops;
    if (!isRoom(piece.el) || !inThisPlan(piece.el) || !Array.isArray(loops) || !loops.length) continue;
    const rings = loops.map((loop) => loop.map((corner) => corner.at.map((v) => Number(v) / STEPS_PER_MM)));
    if (shapes.inLoops(rings, p)) return { id: piece.el.id, rings };
  }
  return null;
}

/** The walls a click at `p` places in the way chosen, or the words saying why there are none. */
function placed(way, p) {
  if (way === 'room') {
    const room = roomAt(p);
    return room ? { walls: shapes.roomWalls(room.rings) } : { words: 'Click inside a room that has its boundary: its walls are placed along it, inside it.' };
  }
  const found = segmentAt(p);
  return found ? { walls: [found.wall] } : { words: 'Click near a face of a wall: the new wall is placed against it.' };
}

// The pointer, while one of these ways is up, so the plan can show what a click places.
window.addEventListener('pointermove', (event) => {
  if (!placing() || !$('#pv-canvas svg')) return;
  const at = toModel(event);
  C.wallTool.hover = [at.x, at.y];
  queueDraw();
});

/** A wall to come, dashed: a line, or an arc round its centre. */
function dashed(wall) {
  const [sx, sy] = wall.start;
  const [ex, ey] = wall.end;
  if (!wall.centre) return `<line class="ln ap dd floor-sketch" data-wall-placing x1="${sx}" y1="${sy}" x2="${ex}" y2="${ey}"/>`;
  const r = Math.hypot(sx - wall.centre[0], sy - wall.centre[1]);
  const angle = (x, y) => Math.atan2(y - wall.centre[1], x - wall.centre[0]);
  const turn = (((wall.turn === 'left' ? angle(ex, ey) - angle(sx, sy) : angle(sx, sy) - angle(ex, ey)) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
  return `<path class="ln ap dd floor-sketch" data-wall-placing d="M ${sx} ${sy} A ${r} ${r} 0 ${turn > Math.PI ? 1 : 0} ${wall.turn === 'left' ? 1 : 0} ${ex} ${ey}"/>`;
}

/** What a click would place where the pointer is now, drawn dashed over the plan. */
function placingSketch() {
  const p = C.wallTool.hover;
  if (!placing() || !p) return '';
  const { walls } = placed(C.wallTool.shape, p);
  return (walls ?? []).map(dashed).join('');
}

register.layers({ id: 'wall-placing', order: 57, over: () => placingSketch() });

export { PLACEMENTS, PLACING, placed };
