// The wall tool's ways of drawing (app/tools/architecture/wall-shapes.js, plan job 25.28): each shape
// is walked so that every wall's exterior, on its right as the server reads it, is outside; the
// polygons have their corners and sides where they are picked; the circle is two half circles;
// the arcs turn the right way; an offset moves walls to their exteriors and a closed shape outward;
// a chain's corner is rounded with the radius asked for; the Placement panel's walls run inside a
// room's boundary and against a wall's face, each body away from what it is placed against. The tool that sends them is driven in the
// two-browser test's section "The wall tool's tab and options bar". No browser needed.
//
//   node check_wall_shapes.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const shapes = await import(pathToFileURL(resolve(here, '../../../app/tools/architecture/wall-shapes.js')).href);
const { centreArc, circle, endDirection, faceDistance, faceWall, fillet, inLoops, meet, offsetArc, offsetLine, offsetLoop, polygon, rectangle, roomWalls, tangentArc, throughArc } = shapes;

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${JSON.stringify(detail)})` : ''}`);
  passed += 1;
};
const near = (a, b, within = 1e-6) => Math.abs(a - b) <= within;
// Points are sent to a hundredth of a millimetre (wall-shapes.js), so they are compared to that.
const same = (p, q, within = 0.01) => near(p[0], q[0], within) && near(p[1], q[1], within);
// The exterior side of a straight wall, as the server reads it: walking from start to end, the right.
const rightOf = (wall) => {
  const d = [wall.end[0] - wall.start[0], wall.end[1] - wall.start[1]];
  return [d[1], -d[0]];
};
// Every wall's right points away from the middle of the shape, and each starts where the last ended.
const outward = (walls) => {
  const middle = walls.reduce((m, w) => [m[0] + w.start[0] / walls.length, m[1] + w.start[1] / walls.length], [0, 0]);
  return walls.every((wall, k) => {
    const mid = [(wall.start[0] + wall.end[0]) / 2, (wall.end[1] + wall.start[1]) / 2];
    const away = [mid[0] - middle[0], mid[1] - middle[1]];
    const r = rightOf(wall);
    return r[0] * away[0] + r[1] * away[1] > 0 && same(walls[(k + 1) % walls.length].start, wall.end);
  });
};

// --- Rectangles, picked either way round ---
for (const [a, b] of [[[0, 0], [4000, 3000]], [[4000, 3000], [0, 0]], [[0, 3000], [4000, 0]], [[4000, 0], [0, 3000]]]) {
  const walls = rectangle(a, b);
  check(`a rectangle from ${a} to ${b} is four walls, each exterior outside, corner to corner`, walls.length === 4 && outward(walls), walls);
  const corners = walls.map((w) => w.start.join()).sort();
  check(`its corners are the rectangle's (${a} to ${b})`, corners.join(' ') === ['0,0', '0,3000', '4000,0', '4000,3000'].sort().join(' '), corners);
}
check('a rectangle with no width or no depth makes no wall', rectangle([0, 0], [0, 3000]) === null && rectangle([0, 0], [4000, 0]) === null);

// --- Polygons ---
const hex = polygon([0, 0], [3000, 0], 6, false);
check('an inscribed hexagon is six walls, each exterior outside', hex.length === 6 && outward(hex), hex);
check('its corners are on the circle through the point picked, one of them that point', hex.every((w) => near(Math.hypot(...w.start), 3000, 0.01)) && hex.some((w) => same(w.start, [3000, 0])), hex);
const square = polygon([0, 0], [0, 2000], 4, true);
check('a circumscribed square has the middle of a side at the point picked', square.length === 4 && outward(square) && square.some((w) => same([(w.start[0] + w.end[0]) / 2, (w.start[1] + w.end[1]) / 2], [0, 2000])), square);
check('and every side touches the circle through it', square.every((w) => near(Math.hypot((w.start[0] + w.end[0]) / 2, (w.start[1] + w.end[1]) / 2), 2000, 0.01)), square);
check('a polygon of fewer than three sides, or no size, makes no wall', polygon([0, 0], [1000, 0], 2, false) === null && polygon([0, 0], [0, 0], 6, false) === null);
check('a polygon of 5.7 sides is one of five', polygon([0, 0], [1000, 0], 5.7, false).length === 5);

// --- Circles and arcs ---
const round = circle([1000, 1000], [3000, 1000]);
check('a circle is two half circles round its centre, turning left, end to end', round.length === 2 && round.every((w) => w.turn === 'left' && same(w.centre, [1000, 1000])) && same(round[0].end, round[1].start) && same(round[1].end, round[0].start) && same(round[0].start, [3000, 1000]) && same(round[0].end, [-1000, 1000]), round);
check('a circle of no size makes no wall', circle([0, 0], [0, 0]) === null);
check('a centre-ends arc turns the short way round: left', centreArc([0, 0], [1000, 0], [0, 1000]).turn === 'left');
check('and right the other way', centreArc([0, 0], [0, 1000], [1000, 0]).turn === 'right');
const through = throughArc([0, 0], [2000, 0], [1000, -1000]);
check('a start-end-radius arc through a point has its centre on the circle through all three', same(through.centre, [1000, 0]) && through.turn === 'left', through);
check('and turns right through a point on the other side', throughArc([0, 0], [2000, 0], [1000, 1000]).turn === 'right');
check('three points in a line make no arc', throughArc([0, 0], [2000, 0], [1000, 0]) === null);

// --- Tangent end arcs ---
const tangent = tangentArc([0, 0], [1, 0], [1000, 1000]);
check('a tangent arc leaving along x to a point up and ahead turns left round a centre above its start', same(tangent.centre, [0, 1000]) && tangent.turn === 'left', tangent);
check('one to a point below turns right', tangentArc([0, 0], [1, 0], [1000, -1000]).turn === 'right');
check('a point straight ahead is a straight wall, one straight behind none', !tangentArc([0, 0], [1, 0], [3000, 0]).centre && tangentArc([0, 0], [1, 0], [-3000, 0]) === null);
check('a wall leaves its end along it', same(endDirection({ start: [0, 0], end: [0, 5000] }), [0, 1]));
check('an arc turning left leaves its end square to its radius, anticlockwise', same(endDirection({ start: [1000, 0], end: [0, 1000], centre: [0, 0], turn: 'left' }), [-1, 0]));
check('and turning right, clockwise', same(endDirection({ start: [0, 1000], end: [1000, 0], centre: [0, 0], turn: 'right' }), [0, -1]));

// --- Offsets ---
check('an offset moves a wall to its right, its exterior', same(offsetLine([0, 0], [4000, 0], 200).start, [0, -200]) && same(offsetLine([0, 0], [4000, 0], -200).end, [4000, 200]));
const grown = offsetLoop(rectangle([0, 0], [4000, 3000]), 100);
const box = grown.flatMap((w) => [w.start, w.end]);
check('an offset rectangle grows outward on every side, its corners meeting', outward(grown) && Math.min(...box.map((p) => p[0])) === -100 && Math.max(...box.map((p) => p[0])) === 4100 && Math.min(...box.map((p) => p[1])) === -100 && Math.max(...box.map((p) => p[1])) === 3100, grown);
check('no offset leaves a shape as it is', offsetLoop(hex, 0) === hex);
check('a curve turning left moves out from its centre', near(Math.hypot(...offsetArc({ start: [1000, 0], end: [0, 1000], centre: [0, 0], turn: 'left' }, 200).start), 1200, 0.01));
check('and one turning right moves in', near(Math.hypot(...offsetArc({ start: [0, 1000], end: [1000, 0], centre: [0, 0], turn: 'right' }, 200).end), 800, 0.01));
check('an offset that would cross the centre gives none', offsetArc({ start: [0, 100], end: [100, 0], centre: [0, 0], turn: 'right' }, 200) === null);
check('two lines meet where they cross, side by side lines nowhere', same(meet([0, -100], [4000, -100], [4100, 0], [4100, 3000]), [4100, -100]) && meet([0, 0], [1, 0], [0, 1], [1, 1]) === null);

// --- A chain's corner rounded ---
const corner = fillet([0, 0], [4000, 0], [4000, 3000], 1000);
check('a corner turning left is rounded back 1000 on each wall, the arc round a centre inside it', same(corner.end, [3000, 0]) && same(corner.start, [4000, 1000]) && same(corner.arc.centre, [3000, 1000]) && corner.arc.turn === 'left', corner);
const right = fillet([0, 0], [4000, 0], [4000, -3000], 500);
check('a corner turning right is rounded the other way', right.arc.turn === 'right' && same(right.arc.centre, [3500, -500]), right);
check('a radius too large for a wall, a straight run or a turn back is not rounded', fillet([0, 0], [4000, 0], [4000, 500], 1000) === null && fillet([0, 0], [4000, 0], [8000, 0], 1000) === null && fillet([0, 0], [4000, 0], [0, 0], 1000) === null && fillet([0, 0], [4000, 0], [4000, 3000], 0) === null);

// --- The Placement panel: Place by room and Place by segment ---
// A point just to the left of a wall's middle: where its body is (its exterior is on its right).
const leftOfMiddle = (wall, by = 1) => {
  const r = rightOf(wall);
  const k = by / Math.hypot(r[0], r[1]);
  return [(wall.start[0] + wall.end[0]) / 2 - r[0] * k, (wall.start[1] + wall.end[1]) / 2 - r[1] * k];
};
// A room 4 m by 3 m, its outer loop anticlockwise, with a column's hole clockwise, as the server fills it.
const outer = [[0, 0], [4000, 0], [4000, 3000], [0, 3000]];
const hole = [[1000, 1000], [1000, 1500], [1500, 1500], [1500, 1000]];
const room = [outer, hole];
check('a point in the room is inside its loops, one in its hole or outside it is not', inLoops(room, [500, 500]) && !inLoops(room, [1200, 1200]) && !inLoops(room, [5000, 500]));
const roomed = roomWalls(room);
check('Place by room places a wall along every side, the hole too', roomed.length === 8, roomed);
check('each wall placed by room has its exterior finish face on the boundary', roomed.every((wall) => wall.line === 'exterior-finish-face'));
check('each wall placed by room has its body inside the room', roomed.every((wall) => inLoops(room, leftOfMiddle(wall)) && !inLoops(room, leftOfMiddle(wall, -1))), roomed);
check('the walls placed by room run end to end round each loop', roomed.every((wall, k) => same(roomed[k < 4 ? (k + 1) % 4 : 4 + ((k - 3) % 4)].start, wall.end)), roomed);
check('a side of no length places no wall', roomWalls([[[0, 0], [0, 0], [1000, 0], [1000, 1000]]]).length === 3);
// A wall from 0,0 to 4000,0: its right (its exterior) at y below 0; finish faces at 100 and -150.
const host = { start: [0, 0], end: [4000, 0] };
const onExterior = faceWall(host, 100, -150);
check('a wall placed against the exterior face runs along it', same(onExterior.start, [4000, -100]) && same(onExterior.end, [0, -100]) && onExterior.line === 'exterior-finish-face', onExterior);
check('its body is away from the wall it is placed against', leftOfMiddle(onExterior)[1] < -100, onExterior);
const onInterior = faceWall(host, -150, 100);
check('a wall placed against the interior face runs along it, its body away', same(onInterior.start, [0, 150]) && same(onInterior.end, [4000, 150]) && leftOfMiddle(onInterior)[1] > 150, onInterior);
// A curved wall round 0,0 from 1000,0 to 0,1000 anticlockwise: its right is outward.
const curved = { start: [1000, 0], end: [0, 1000], centre: [0, 0], turn: 'left' };
const outside = faceWall(curved, 100, -100);
check('a wall placed outside a curved wall runs round its outer face, turning back on itself', same(outside.start, [0, 1100]) && same(outside.end, [1100, 0]) && same(outside.centre, [0, 0]) && outside.turn === 'right', outside);
const inside = faceWall(curved, -100, 100);
check('a wall placed inside a curved wall runs round its inner face the same way', same(inside.start, [900, 0]) && same(inside.end, [0, 900]) && inside.turn === 'left', inside);
check('a face of no length places no wall', faceWall({ start: [0, 0], end: [0, 0] }, 100, -100) === null);
check('the distance to a straight face is to its nearest point, its ends past them', near(faceDistance(host, [2000, 300]), 300) && near(faceDistance(host, [4300, 400]), 500));
check('the distance to a curved face is from its circle within its sweep, its ends past them', near(faceDistance(curved, [0, 1200]), 200) && near(faceDistance(curved, [0, -300]), Math.hypot(1000, 300)), curved);

// --- Every point sent is one the server's length grid holds ---
// The server takes a typed length only when its grid (6400 steps a millimetre) holds it exactly; a
// polygon's corners sent to a thousandth of a millimetre were turned away.
const onGrid = (walls) => walls.every((wall) => ['start', 'end', 'centre'].every((key) => !wall[key] || wall[key].every((v) => Number.isInteger(Math.round(v * 6400 * 1e6) / 1e6))));
const sent = [
  ['an inscribed hexagon', hex],
  ['a circumscribed square', square],
  ['a heptagon', polygon([123, 457], [1987, 1003], 7, false)],
  ['a circle', round],
  ['an arc through a point', [throughArc([0, 0], [2000, 0], [700, -1100])]],
  ['a tangent arc', [tangentArc([0, 0], [1, 0], [1300, 900])]],
  ['an offset pentagon', offsetLoop(polygon([0, 0], [1000, 0], 5, false), 137)],
  ['a rounded corner', [fillet([0, 0], [4000, 0], [1000, 3000], 700).arc]],
  ['the walls of a room', roomWalls([[[0.00015625, 0], [4000.3, 0], [4000.3, 2999.99984375]]])],
];
for (const [what, walls] of sent) check(`${what} is sent at points on the server's length grid`, onGrid(walls), walls);

console.log(`check_wall_shapes: ${passed} checks passed`);
