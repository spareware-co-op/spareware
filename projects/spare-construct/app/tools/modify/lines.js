// The lines a Modify tool can pick on an element (plan job 25.6, Align and Offset): a layered
// wall's two finish faces and its centre line, a straight grid line, a reference plane drawn in
// plan, and a straight detail line. Each line is two points in the model's grid steps, as the
// records hold them; a wall's face at an angle is rounded to the nearest step at each end, which
// the server allows for (modify.align takes lines parallel within 0.01 mm over their length).
//
// Nothing here is sent: align.js and offset.js send the lines as typed lengths, and the server
// works out the move.

import { C } from '../../core/state.js';
import { LAYERED, STEPS_PER_MM, lineOf, steps } from '../../core/shapes.js';

/** A length in grid steps as typed, exact in eight places (as the grid tool writes one). */
function stepsText(n) {
  const whole = Math.floor(Math.abs(n) / STEPS_PER_MM);
  const rest = Math.abs(n) % STEPS_PER_MM;
  const fraction = rest ? `.${String(rest * 15625).padStart(8, '0').replace(/0+$/, '')}` : '';
  return `${n < 0 ? '-' : ''}${whole}${fraction} mm`;
}

/** A line of steps as a command takes it: two typed points. */
const typedLine = (points) => points.map(([x, y]) => [stepsText(x), stepsText(y)]);

/** A point of the plan (millimetres) as a typed point. */
const typedPoint = (at) => [stepsText(Math.round(at.x * STEPS_PER_MM)), stepsText(Math.round(at.y * STEPS_PER_MM))];

/** The element a press landed on, by its own point: an element, a view's detail item, or a grid or plane. */
function idUnder(event) {
  const hit = document.elementFromPoint(event.clientX, event.clientY) || event.target;
  return hit?.closest?.('[data-id]')?.dataset.id ?? hit?.closest?.('[data-datum]')?.dataset.datum ?? null;
}

/**
 * The lines of an element: `[{ what, points }]`, `what` one of `face` (a wall's finish face),
 * `centre` (a wall's centre line), `end` (a wall's end face, square to it through its start or its
 * end, `end` 0 or 1: Align moves that end alone, piece A212) or `line` (a grid, a plane or a detail
 * line). None for an element with no straight line.
 */
function linesOf(id) {
  const piece = C.elements.get(id);
  if (piece?.el.recipe.op === LAYERED) {
    const line = lineOf(piece);
    if (!line) return [];
    const { x, y } = piece.el.placement;
    const [ox, oy] = [Math.round(x * STEPS_PER_MM), Math.round(y * STEPS_PER_MM)];
    const [dx, dy] = line.d;
    const size = Math.hypot(dx, dy);
    if (!size) return [];
    // A line `across` steps from the wall's reference line, to the side `wallFeature` counts as
    // positive (tools/architecture/dimension.js): along (-dy, dx).
    const at = (across) => {
      const [nx, ny] = [Math.round((-dy * across) / size), Math.round((dx * across) / size)];
      return [
        [ox + line.start[0] + nx, oy + line.start[1] + ny],
        [ox + line.end[0] + nx, oy + line.end[1] + ny],
      ];
    };
    return [
      { what: 'face', points: at(line.exterior) },
      { what: 'face', points: at(line.interior) },
      { what: 'centre', points: at((line.exterior + line.interior) / 2) },
      ...[line.start, line.end].map((p, end) => ({
        what: 'end',
        end,
        points: [
          [ox + p[0], oy + p[1]],
          [ox + p[0] - dy, oy + p[1] + dx],
        ],
      })),
    ];
  }
  const datum = C.datums?.get(C.model?.id)?.get(id);
  const args = datum?.el.recipe.args;
  if (args && ['x0', 'y0', 'x1', 'y1'].every((k) => typeof args[k] === 'string') && datum.el.recipe.op !== 'grid.arc') {
    return [{ what: 'line', points: [[steps(args.x0), steps(args.y0)], [steps(args.x1), steps(args.y1)]] }];
  }
  const item = C.detailOf?.(id);
  if (item?.points?.length === 2) return [{ what: 'line', points: item.points.map((p) => [steps(p.x), steps(p.y)]) }];
  return [];
}

/** How far a point (steps) is from the line through `points`, in steps. */
function distanceTo([[ax, ay], [bx, by]], [px, py]) {
  const [dx, dy] = [bx - ax, by - ay];
  return Math.abs(dx * (py - ay) - dy * (px - ax)) / (Math.hypot(dx, dy) || 1);
}

/** Whether two lines run the same way, to within a thousandth of a radian. */
function parallel([[ax, ay], [bx, by]], [[cx, cy], [ex, ey]]) {
  const [u, v] = [[bx - ax, by - ay], [ex - cx, ey - cy]];
  const cross = u[0] * v[1] - u[1] * v[0];
  return Math.abs(cross) <= 1e-3 * Math.hypot(...u) * Math.hypot(...v);
}

/**
 * The line of the element under a press nearest the press (a wall's faces, its centre line and its
 * end faces among them), the kind `prefer` names (`faces` or `centres`) where two are as near,
 * of the kinds `only` names when it is given, and parallel to `along` when it is given; with its
 * element.
 * Null, with the reason, when there is none.
 */
function lineAt(event, at, { prefer = 'centres', along = null, only = null } = {}) {
  const id = idUnder(event);
  if (!id) return { why: 'Click a wall, a grid line, a reference plane or a detail line.' };
  let lines = linesOf(id);
  if (!lines.length) return { why: 'That has no straight line to work with: pick a wall, a grid line, a reference plane or a detail line.' };
  if (only) lines = lines.filter((line) => only.includes(line.what));
  if (!lines.length) return { why: 'That has no line this tool works with: pick a wall, a grid line, a reference plane or a detail line.' };
  if (along) {
    lines = lines.filter((line) => parallel(line.points, along));
    if (!lines.length) return { why: 'That does not run the same way as the reference: pick a line parallel to it.' };
  }
  // The line nearest the click, as the other program takes it; where two are as near, the kind
  // Prefer names.
  const wanted = prefer === 'centres' ? 'centre' : 'face';
  const click = [at.x * STEPS_PER_MM, at.y * STEPS_PER_MM];
  const order = (line) => [Math.round(distanceTo(line.points, click)), line.what === wanted ? 0 : 1];
  const [nearest] = lines.slice().sort((a, b) => {
    const [da, pa] = order(a);
    const [db, pb] = order(b);
    return da - db || pa - pb;
  });
  return { id, points: nearest.points, what: nearest.what, end: nearest.end };
}

export { idUnder, lineAt, linesOf, parallel, typedLine, typedPoint };
