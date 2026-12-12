// The wall tool's ways of drawing (plan job 25.28; construct-standard 02, part B: the Draw panel and
// the options bar's Offset, Radius and Sides), as plain geometry the page sends: each shape is the
// walls it makes, each `{ start, end }` with, for a curved one, `centre` and `turn` (`left`,
// anticlockwise, or `right`), as `wall.draw` takes them (construct-api's walls.rs). Points are
// `[x, y]` in millimetres in the model's plan; the server rounds each to its grid and works out
// every face, join and length, so nothing here is stored. Walking from a wall's start to its end
// its exterior is on the right, the server's rule, so a closed shape is walked the way that puts
// every exterior outside. No page, no state: the two-browser test drives the tool, and
// server/tests/browser/check_wall_shapes.mjs checks this file in Node.

const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
const times = (a, k) => [a[0] * k, a[1] * k];
const lengthOf = (a) => Math.hypot(a[0], a[1]);
const unit = (a) => times(a, 1 / lengthOf(a));
// The right of a direction, as the server reads a wall's sides: (dy, -dx).
const rightOf = (d) => [d[1], -d[0]];
const leftOf = (d) => [-d[1], d[0]];
const cross = (a, b) => a[0] * b[1] - a[1] * b[0];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1];
// Points are sent to a hundredth of a millimetre. The server takes a typed length only when its
// grid holds it exactly (6400 steps a millimetre, core/shapes.js's STEPS_PER_MM), and holds every
// hundredth; a thousandth it may not (a polygon's corners at 0.001 mm were turned away). Two walls
// that share a corner send the same text for it, so they meet.
const kept = (p) => p.map((v) => Math.round(v * 100) / 100);

/** A closed run of corners as walls, walked so that every wall's right, its exterior, is outside. */
function loop(corners) {
  let area = 0;
  for (let k = 0; k < corners.length; k += 1) area += cross(corners[k], corners[(k + 1) % corners.length]);
  // Walked anticlockwise (area above 0), the right of each side is outside; walk a clockwise run the other way.
  const walked = area < 0 ? [...corners].reverse() : corners;
  return walked.map((start, k) => ({ start: kept(start), end: kept(walked[(k + 1) % walked.length]) }));
}

/** Four walls on the rectangle with corners `a` and `b`, its sides along x and y; null if it has no area. */
function rectangle(a, b) {
  if (a[0] === b[0] || a[1] === b[1]) return null;
  return loop([a, [b[0], a[1]], b, [a[0], b[1]]]);
}

/**
 * The walls of a regular polygon of `sides` round `centre`: inscribed, a corner at `at`; or
 * circumscribed, the middle of a side at `at`. Null for fewer than three sides or no size.
 */
function polygon(centre, at, sides, circumscribed) {
  const n = Math.trunc(sides);
  const out = sub(at, centre);
  if (!(n >= 3) || lengthOf(out) === 0) return null;
  const step = (2 * Math.PI) / n;
  // A circumscribed polygon's corner is half a step round from the middle of a side, further out.
  const radius = circumscribed ? lengthOf(out) / Math.cos(step / 2) : lengthOf(out);
  const first = Math.atan2(out[1], out[0]) + (circumscribed ? step / 2 : 0);
  const corners = [];
  for (let k = 0; k < n; k += 1) {
    const angle = first + k * step;
    corners.push([centre[0] + radius * Math.cos(angle), centre[1] + radius * Math.sin(angle)]);
  }
  return loop(corners);
}

/** A circle round `centre` through `at`: two half circles, anticlockwise, so the exterior is outside. */
function circle(centre, at) {
  const out = sub(at, centre);
  if (lengthOf(out) === 0) return null;
  const far = sub(centre, out);
  return [
    { start: kept(at), end: kept(far), centre: kept(centre), turn: 'left' },
    { start: kept(far), end: kept(at), centre: kept(centre), turn: 'left' },
  ];
}

/** Round `centre` from `start` to the direction of `end`, the short way round (the centre-ends arc). */
function centreArc(centre, start, end) {
  const turn = cross(sub(start, centre), sub(end, centre)) >= 0 ? 'left' : 'right';
  return { start: kept(start), end: kept(end), centre: kept(centre), turn };
}

/**
 * The arc from `start` through `through` to `end` (the start-end-radius arc), as a centre and a
 * turn; null for three points in a line or two the same.
 */
function throughArc(start, end, through) {
  const a = sub(end, start);
  const b = sub(through, start);
  const across = 2 * cross(a, b);
  if (Math.abs(across) < 1e-9) return null;
  const centre = add(start, [(b[1] * dot(a, a) - a[1] * dot(b, b)) / across, (a[0] * dot(b, b) - b[0] * dot(a, a)) / across]);
  // Through the third point on its way: the turn that passes it before it reaches the end.
  const turn = cross(sub(through, start), sub(end, through)) > 0 ? 'left' : 'right';
  return { start: kept(start), end: kept(end), centre: kept(centre), turn };
}

/** A curved wall moved `offset` to its right (its exterior): further from its centre when it turns left. */
function offsetArc(arc, offset) {
  if (!offset) return arc;
  const out = (p) => {
    const radial = sub(p, arc.centre);
    const r = lengthOf(radial) + (arc.turn === 'left' ? offset : -offset);
    return r > 0 ? kept(add(arc.centre, times(unit(radial), r))) : null;
  };
  const start = out(arc.start);
  const end = out(arc.end);
  return start && end ? { ...arc, start, end } : null;
}

/**
 * The arc from `start`, leaving along `along` (the direction the wall before it ended in), to
 * `end`: its centre is on the line square to `along` at the start, as far from the end as from the
 * start. A plain wall when `end` lies straight ahead, null when it lies straight behind or is the start.
 */
function tangentArc(start, along, end) {
  const chord = sub(end, start);
  if (lengthOf(chord) === 0 || lengthOf(along) === 0) return null;
  const d = unit(along);
  const n = leftOf(d);
  const side = dot(n, chord);
  if (Math.abs(side) < 1e-9) return dot(d, chord) > 0 ? { start: kept(start), end: kept(end) } : null;
  const t = dot(chord, chord) / (2 * side);
  return { start: kept(start), end: kept(end), centre: kept(add(start, times(n, t))), turn: t > 0 ? 'left' : 'right' };
}

/** The direction a wall leaves its end in: along it, or square to its radius at the end for an arc. */
function endDirection(wall) {
  if (!wall.centre) return unit(sub(wall.end, wall.start));
  const out = sub(wall.end, wall.centre);
  return unit(wall.turn === 'left' ? leftOf(out) : rightOf(out));
}

/** A straight wall moved `offset` to its right (its exterior side); a negative offset moves it left. */
function offsetLine(start, end, offset) {
  const shift = times(rightOf(unit(sub(end, start))), offset);
  return { start: kept(add(start, shift)), end: kept(add(end, shift)) };
}

/** A closed shape's walls moved `offset` outward (to their exteriors), each corner where the moved sides meet. */
function offsetLoop(walls, offset) {
  if (!offset) return walls;
  const lines = walls.map((wall) => offsetLine(wall.start, wall.end, offset));
  const corner = (a, b) => meet(a.start, a.end, b.start, b.end) ?? a.end;
  return lines.map((line, k) => ({
    start: corner(lines[(k + lines.length - 1) % lines.length], line),
    end: corner(line, lines[(k + 1) % lines.length]),
  }));
}

/** Where the line through `a1` and `a2` meets the line through `b1` and `b2`; null if they run side by side. */
function meet(a1, a2, b1, b2) {
  const da = sub(a2, a1);
  const db = sub(b2, b1);
  const across = cross(da, db);
  if (Math.abs(across) < 1e-9) return null;
  const t = cross(sub(b1, a1), db) / across;
  return kept(add(a1, times(da, t)));
}

/**
 * A chain's corner at `corner`, between the wall from `from` and the next to `to`, rounded with an
 * arc of `radius` (the options bar's Radius): where the first wall now ends, the arc, and where the
 * next now starts. Null where the walls run on in a line or back on themselves, or the radius does
 * not fit on either wall.
 */
function fillet(from, corner, to, radius) {
  const a = sub(corner, from);
  const b = sub(to, corner);
  if (!(radius > 0) || lengthOf(a) === 0 || lengthOf(b) === 0) return null;
  const da = unit(a);
  const db = unit(b);
  const turning = Math.acos(Math.max(-1, Math.min(1, dot(da, db))));
  if (turning < 1e-9 || Math.PI - turning < 1e-9) return null;
  const back = radius * Math.tan(turning / 2);
  if (back > lengthOf(a) || back > lengthOf(b)) return null;
  const left = cross(da, db) > 0;
  const end = sub(corner, times(da, back));
  const start = add(corner, times(db, back));
  const centre = add(end, times(left ? leftOf(da) : rightOf(da), radius));
  return { end: kept(end), arc: { start: kept(end), end: kept(start), centre: kept(centre), turn: left ? 'left' : 'right' }, start: kept(start) };
}

// --- The Placement panel: walls placed along what is there (construct-standard 02, part B) ---
// Each wall placed here has its exterior finish face on the line it is placed along (`line`
// `exterior-finish-face`) and its body on its left, away from what it is placed against.

/**
 * Place by room: a wall along every side of a room's boundary, inside it. `loops` are the room's
 * loops as the server fills them, in millimetres: the outer loop anticlockwise, then each hole
 * clockwise, so the room is on the left of every side, where each wall's body goes.
 */
function roomWalls(loops) {
  const walls = [];
  for (const corners of loops) {
    corners.forEach((start, k) => {
      const end = corners[(k + 1) % corners.length];
      if (lengthOf(sub(end, start)) > 0) walls.push({ start: kept(start), end: kept(end), line: 'exterior-finish-face' });
    });
  }
  return walls;
}

/** Whether `p` is inside a room's loops: inside an odd number of them (the outer loop and no hole). */
function inLoops(loops, p) {
  let inside = false;
  for (const corners of loops) {
    corners.forEach((a, k) => {
      const b = corners[(k + 1) % corners.length];
      if (a[1] > p[1] !== b[1] > p[1] && p[0] < a[0] + ((p[1] - a[1]) * (b[0] - a[0])) / (b[1] - a[1])) inside = !inside;
    });
  }
  return inside;
}

/** A wall's face `offset` to the right of its line (`{start, end}`, with `centre` and `turn` when curved); null if it has none. */
function faceOf(wall, offset) {
  return wall.centre ? offsetArc(wall, offset) : offsetLine(wall.start, wall.end, offset);
}

/** How far `p` is from a face (`{start, end}`, curved with `centre` and `turn`), measured to its nearest point. */
function faceDistance(face, p) {
  if (!face.centre) {
    const d = sub(face.end, face.start);
    const t = Math.max(0, Math.min(1, dot(sub(p, face.start), d) / dot(d, d)));
    return lengthOf(sub(p, add(face.start, times(d, t))));
  }
  const angle = (q) => Math.atan2(q[1] - face.centre[1], q[0] - face.centre[0]);
  const round = (from, to) => ((((face.turn === 'left' ? to - from : from - to) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI));
  const from = angle(face.start);
  const radius = lengthOf(sub(face.start, face.centre));
  if (round(from, angle(p)) <= round(from, angle(face.end))) return Math.abs(lengthOf(sub(p, face.centre)) - radius);
  return Math.min(lengthOf(sub(p, face.start)), lengthOf(sub(p, face.end)));
}

/**
 * Place by segment: a wall along a face of `wall` (its line in millimetres, as `faceOf` takes it),
 * the face `offset` to the right of the line, its other finish face `other`: the new wall's
 * exterior on that face and its body on the side away from `wall`. Null if the face has no length.
 */
function faceWall(wall, offset, other) {
  const face = faceOf(wall, offset);
  if (!face || !(lengthOf(sub(face.end, face.start)) > 0)) return null;
  // Walking a wall, its body is on the left. The face is the wall's right side when it lies to
  // the right of the other face: walked the other way, its left is then away from the wall.
  if (offset < other) return { ...face, line: 'exterior-finish-face' };
  const back = { start: face.end, end: face.start, line: 'exterior-finish-face' };
  if (face.centre) Object.assign(back, { centre: face.centre, turn: face.turn === 'left' ? 'right' : 'left' });
  return back;
}

export {
  centreArc, circle, endDirection, faceDistance, faceOf, faceWall, fillet, inLoops, meet, offsetArc, offsetLine, offsetLoop, polygon, rectangle, roomWalls, tangentArc, throughArc,
};
