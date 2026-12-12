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

export { centreArc, circle, endDirection, fillet, meet, offsetArc, offsetLine, offsetLoop, polygon, rectangle, tangentArc, throughArc };
