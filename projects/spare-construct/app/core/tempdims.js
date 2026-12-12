// Temporary dimensions (plan job 25.3; construct-standard 01-the-page.md section 8 line 1,
// 02-walls.md part E): drawn while one element is selected, and while a door or an opening is being
// placed, from the element to the nearest elements square to it on each side.
//
// - A selected straight layered wall: its length, and its distance to the nearest parallel wall or
//   grid line on each side, measured square to it.
// - A selected door, window or opening in a straight layered wall: its distance along its wall to
//   the nearest wall that crosses that wall, or to the wall's end, on each side.
// - While the door or opening tool is over a wall: the same distances for the one a click would
//   place there (the tools say how wide it is: register.placing).
//
// A click on a distance's value opens a box: the distance typed and Enter moves the element by the
// difference, one undoable edit, sent to the server exactly (a wall square to its line, `element.move`;
// what a wall hosts along it, its own move command). Each end of a distance has a handle: a click
// steps it through the references of its element (centre line, faces, core), a drag puts it on the
// reference nearest where it is let go. A small mark by each value makes the distance a kept
// dimension of the open view (`dimension.create`, aligned, bound to the same two references).
//
// What a distance is measured from is the person's setting (the Temporary dimensions dialog, act
// `stacktempdims`): walls from their centre lines (the default), faces, the centre of the core or
// the faces of the core; doors, windows and openings from their centre lines (the default) or their
// openings' edges. With faces or edges, from the one of each element nearer the other. A wall's
// faces are read from its filling (each layer's offsets from its line), its core from its type's
// layers. Which walls are parallel is decided exactly, in grid steps; a distance is shown to a tenth
// of a millimetre.

import { entries, firstAnswer, register } from './registry.js';
import { C, say } from './state.js';
import { edit } from './channel.js';
import { LAYERED, hostOf, lineOf } from './shapes.js';
import { STEPS_PER_MM, storedPlacement, typedMm } from './placement.js';
import { queueDraw, toModel } from './plan.js';
import { typedSteps } from './listening.js';
import { lastAsked } from './snaps.js';
import { late } from './late.js';
import { newId } from './problems.js';

/** How far from the wall, in screen pixels, its length and a hosted element's distances are drawn. */
const LENGTH_OFFSET_PX = 22;
/** Half the size of a witness line's handle, in screen pixels. */
const HANDLE_PX = 3;
/** How near a reference, in screen pixels, a witness handle must be let go to take it. */
const REACH_PX = 12;
/** How far a press may move, in screen pixels, and still be a click. */
const CLICK_PX = 4;
/** Where the settings are kept in this browser. */
const SETTINGS = 'spare.tempdims.v1';
/** What a wall's distances may be measured from, and their words in the dialog. */
const WALLS_FROM = [
  ['centre', 'Wall centre lines'],
  ['faces', 'Wall faces'],
  ['core-centre', 'Centre of core'],
  ['core-faces', 'Faces of core'],
];
/** What a door's, a window's or an opening's distances may be measured from. */
const OPENINGS_FROM = [
  ['centre', 'Centre lines'],
  ['openings', 'Edges of the opening'],
];
/** The references of a wall each setting measures from (the core's fall back to the faces' when the type has no core). */
const WALL_KEYS = { centre: ['centre'], faces: ['exterior', 'interior'], 'core-centre': ['core-centre'], 'core-faces': ['core-exterior', 'core-interior'] };
const WALL_FALLBACK = { 'core-centre': ['centre'], 'core-faces': ['exterior', 'interior'] };
const OPENING_KEYS = { centre: ['centre'], openings: ['edge.start', 'edge.end'] };

const T_ = {
  shown: [], // the distances drawn, by index: see `distances`
  box: null,
  dragging: false, // the selected element is being dragged: its distances are not drawn
  pins: { for: null, sides: {} }, // a handle clicked or dragged: per side, `{ mine: key, theirs: { id, key } }`
  witness: null, // a handle being pressed: `{ k, end, x, y }`
};

function settings() {
  let kept = {};
  try {
    kept = JSON.parse(localStorage.getItem(SETTINGS) || '{}') || {};
  } catch {
    kept = {};
  }
  return {
    walls: WALLS_FROM.some(([id]) => id === kept.walls) ? kept.walls : 'centre',
    openings: OPENINGS_FROM.some(([id]) => id === kept.openings) ? kept.openings : 'centre',
  };
}

/** Millimetres in the model per screen pixel, from the plan as it is now; null with none. */
function pixelMm() {
  const ctm = document.querySelector('#pv-canvas svg')?.getScreenCTM?.();
  return ctm && ctm.a ? 1 / Math.abs(ctm.a) : null;
}

/** A stored length (`length:q0:<steps>`) or a number of millimetres, in grid steps; null when neither. */
function stepsOf(value) {
  if (typeof value === 'number') return Number.isFinite(value) ? Math.round(value * STEPS_PER_MM) : null;
  const read = Number(String(value ?? '').split(':').pop());
  return String(value ?? '').startsWith('length:') && Number.isFinite(read) ? read : null;
}

/** The core's two faces of a wall, offsets to the right of its line in steps, from its type's layers; null when its type does not say. */
function coreFaces(piece) {
  const layers = piece.fill?.recipe?.args?.layers;
  const type = C.wallTypes?.view?.types?.find?.((t) => t.id === piece.el.props?.['@type']);
  const core = type?.assembly?.core;
  if (!Array.isArray(layers) || !core) return null;
  const outer = layers[core.exterior];
  const inner = layers[core.interior - 1];
  if (!outer || !inner) return null;
  return [stepsOf(outer.exterior), stepsOf(inner.interior)];
}

/**
 * A straight layered wall in the model, in steps: its line's start `a` and direction `d` (whole
 * numbers), its length `span`, its unit direction `u` and unit normal `n` (to the left of `d`), and
 * its references, each `{ key, feature, at }` with `at` its offset along `n`: the centre line, the
 * two faces and, when its type has a core, the core's centre and faces (no kept dimension binds to
 * those yet, so their `feature` is null). Null for any other element.
 */
function wallLine(piece) {
  if (piece?.el?.recipe?.op !== LAYERED) return null;
  const line = lineOf(piece);
  const at = piece.el.placement;
  if (!line || !at) return null;
  const a = [Math.round(at.x * STEPS_PER_MM) + line.start[0], Math.round(at.y * STEPS_PER_MM) + line.start[1]];
  const { d } = line;
  const span = Math.hypot(d[0], d[1]);
  if (!span) return null;
  const u = [d[0] / span, d[1] / span];
  // The layers' offsets are to the right of the line as drawn, exterior first: along `n`, the other way.
  const [exterior, interior] = [-line.exterior, -line.interior];
  const refs = [
    { key: 'centre', feature: 'wall.centre', at: (exterior + interior) / 2 },
    { key: 'exterior', feature: 'wall.face.exterior', at: exterior },
    { key: 'interior', feature: 'wall.face.interior', at: interior },
  ];
  const core = coreFaces(piece);
  if (core && core.every(Number.isFinite)) {
    const [ce, ci] = [-core[0], -core[1]];
    refs.push({ key: 'core-centre', feature: null, at: (ce + ci) / 2 }, { key: 'core-exterior', feature: null, at: ce }, { key: 'core-interior', feature: null, at: ci });
  }
  return { id: piece.el.id, a, d, span, u, n: [-u[1], u[0]], refs, thick: Math.abs(exterior - interior) };
}

/** Which of a wall's references the setting measures from. */
function wallKeys(refs, from) {
  const keys = WALL_KEYS[from] ?? WALL_KEYS.centre;
  return keys.every((key) => refs.some((r) => r.key === key)) ? keys : WALL_FALLBACK[from] ?? WALL_KEYS.centre;
}

/** Whether two directions, in steps, are parallel: exactly, in whole numbers. */
const parallel = (d, e) => BigInt(d[0]) * BigInt(e[1]) === BigInt(d[1]) * BigInt(e[0]);
const dot = (p, q) => p[0] * q[0] + p[1] * q[1];
const minus = (p, q) => [p[0] - q[0], p[1] - q[1]];

/** The open model's grid lines, each `{ id, segment }` in steps, as the snaps read them. */
function gridLines() {
  const found = [];
  for (const entry of entries('snapItems')) {
    for (const item of entry.more?.() ?? []) {
      if (item.of === 'grid' && item.shape?.segment) found.push({ id: item.element, segment: item.shape.segment });
    }
  }
  return found;
}

/**
 * What a selected wall measures to: every parallel wall and grid line, each `{ id, refs }` with its
 * references' offsets along the wall's normal, from its line's start.
 */
function wallNeighbours(wall, from) {
  const found = [];
  for (const piece of C.elements.values()) {
    if (piece.el.id === wall.id) continue;
    const other = wallLine(piece);
    if (!other || !parallel(wall.d, other.d)) continue;
    const base = dot(minus(other.a, wall.a), wall.n);
    const turn = dot(other.n, wall.n);
    const keys = wallKeys(other.refs, from);
    found.push({ id: other.id, refs: other.refs.map((r) => ({ ...r, at: base + r.at * turn })), keys });
  }
  for (const grid of gridLines()) {
    if (!parallel(wall.d, minus(grid.segment[1], grid.segment[0]))) continue;
    found.push({ id: grid.id, refs: [{ key: 'line', feature: 'grid.line', at: dot(minus(grid.segment[0], wall.a), wall.n) }], keys: ['line'] });
  }
  return found;
}

/**
 * What a door, window or opening at `along` (steps, from its wall's line's start, its near edge)
 * and `width` (steps) on `host` (a `wallLine`) measures to: every wall that crosses the host's line
 * near the host, and the host's two ends, each `{ id, refs }` with its references' offsets along
 * the host from its line's start.
 */
function hostNeighbours(host, from) {
  const found = [];
  for (const piece of C.elements.values()) {
    if (piece.el.id === host.id) continue;
    const other = wallLine(piece);
    if (!other || parallel(host.d, other.d)) continue;
    const across = dot(host.u, other.n);
    const base = dot(minus(host.a, other.a), other.n);
    const refs = other.refs.map((r) => ({ ...r, at: (r.at - base) / across }));
    // Only a wall that reaches the host's line, near the host.
    const centre = refs.find((r) => r.key === 'centre').at;
    const reach = Math.max(host.thick, other.thick);
    const on = dot(minus([host.a[0] + host.u[0] * centre, host.a[1] + host.u[1] * centre], other.a), other.u);
    if (centre < -reach || centre > host.span + reach || on < -reach || on > other.span + reach) continue;
    found.push({ id: other.id, refs, keys: wallKeys(other.refs, from) });
  }
  found.push({ id: host.id, refs: [{ key: 'start', feature: 'wall.end.start', at: 0 }], keys: ['start'] });
  found.push({ id: host.id, refs: [{ key: 'end', feature: 'wall.end.end', at: host.span }], keys: ['end'] });
  return found;
}

/** A door's, window's or opening's own references along its host: its centre line and its two edges. */
const openingRefs = (along, width) => [
  { key: 'centre', feature: 'centre', at: along + width / 2 },
  { key: 'edge.start', feature: 'edge.start', at: along },
  { key: 'edge.end', feature: 'edge.end', at: along + width },
];

const refAt = (refs, key) => refs.find((r) => r.key === key);
const centreOf = (refs) => refAt(refs, 'centre')?.at ?? refs[0].at;

/**
 * The nearest neighbour on each side and the distance to it, each `{ side, value (mm), mine,
 * theirs, other, otherRefs }`: from `mine`, the element's reference the setting (or a handle)
 * chose nearer that side, to `theirs`, the neighbour's nearer the element. `pins` holds what a
 * handle chose, per side.
 */
function nearest(selfRefs, selfKeys, neighbours, pins = {}) {
  const shown = [];
  const middle = centreOf(selfRefs);
  for (const side of [1, -1]) {
    const pin = pins[side];
    let best = null;
    const pinned = pin?.theirs && neighbours.find((o) => o.id === pin.theirs.id && refAt(o.refs, pin.theirs.key));
    if (pinned) best = pinned;
    else {
      let gap = Infinity;
      for (const other of neighbours) {
        const away = (centreOf(other.refs) - middle) * side;
        if (away > 0 && away < gap) [best, gap] = [other, away];
      }
    }
    if (!best) continue;
    const mineKeys = pin?.mine && refAt(selfRefs, pin.mine) ? [pin.mine] : selfKeys;
    const theirKeys = pinned ? [pin.theirs.key] : best.keys;
    const pick = (refs, keys, sign) =>
      refs.filter((r) => keys.includes(r.key)).reduce((a, b) => (b.at * sign > a.at * sign ? b : a));
    const mine = pick(selfRefs, mineKeys, side);
    const theirs = pick(best.refs, theirKeys, -side);
    shown.push({ side, value: ((theirs.at - mine.at) * side) / STEPS_PER_MM, mine, theirs, other: best.id, otherRefs: best.refs });
  }
  return shown;
}

/** The selected element, when one element is selected and nothing is being placed or dragged. */
function selectedPiece() {
  if (S.tool !== 'select' || !S.sel || T_.dragging) return null;
  return C.elements.get(S.sel) ?? null;
}

/** A hosted element's place on its straight layered host: `{ host, along, width }` in steps, or null. */
function hostedOn(piece) {
  const along = stepsOf(piece.el.props?.['@host.along']);
  const hosted = along === null ? null : hostOf(piece.el);
  const host = hosted && wallLine(hosted.host);
  const width = stepsOf(piece.el.recipe?.args?.width);
  return host && width !== null ? { host, along, width } : null;
}

/**
 * What is measured now: `{ kind, id, frame, selfRefs, shown, placing }`, where `frame` holds the
 * line's start `a` and the unit `along` the distances are measured on and `across` square to it,
 * or null when nothing is.
 */
function distances() {
  const set = settings();
  // While a door or an opening is being placed over a wall: the one a click would place there.
  const width = firstAnswer('placing', (entry) => entry.hosted());
  if (width !== undefined) {
    const asked = lastAsked();
    const wall = asked?.point && late.wallAt?.({ x: asked.point[0], y: asked.point[1] });
    const host = wall && wallLine(wall);
    if (!host) return null;
    const p = asked.point.map((mm) => mm * STEPS_PER_MM);
    // As the tools place it: its middle where the click is, its near edge on a whole millimetre.
    const along = Math.round((dot(minus(p, host.a), host.u) / STEPS_PER_MM) - width / 2) * STEPS_PER_MM;
    const selfRefs = openingRefs(along, width * STEPS_PER_MM);
    const shown = nearest(selfRefs, OPENING_KEYS[set.openings], hostNeighbours(host, set.walls));
    return { kind: 'hosted', id: null, frame: { a: host.a, along: host.u, across: host.n, d: host.d, at: host }, selfRefs, shown, placing: true };
  }
  const piece = selectedPiece();
  if (!piece) return null;
  if (T_.pins.for !== piece.el.id) T_.pins = { for: piece.el.id, sides: {} };
  const wall = wallLine(piece);
  if (wall) {
    const shown = nearest(wall.refs, wallKeys(wall.refs, set.walls), wallNeighbours(wall, set.walls), T_.pins.sides);
    return { kind: 'wall', id: wall.id, frame: { a: wall.a, along: wall.n, across: wall.u, d: [-wall.d[1], wall.d[0]], at: wall }, selfRefs: wall.refs, shown };
  }
  const hosted = hostedOn(piece);
  if (hosted) {
    const { host, along, width: wide } = hosted;
    const selfRefs = openingRefs(along, wide);
    const shown = nearest(selfRefs, OPENING_KEYS[set.openings], hostNeighbours(host, set.walls), T_.pins.sides);
    return { kind: 'hosted', id: piece.el.id, frame: { a: host.a, along: host.u, across: host.n, d: host.d, at: host }, selfRefs, shown, along };
  }
  return null;
}

const text = (mm) => (Math.round(mm * 10) / 10).toFixed(1);
/** The angle to turn text by so it reads along `[x, y]`, never upside down. */
function upright([x, y]) {
  const turn = (Math.atan2(y, x) * 180) / Math.PI;
  return turn > 90 ? turn - 180 : turn <= -90 ? turn + 180 : turn;
}

/** A handle on a witness line: a small square the person clicks or drags. */
const handleSvg = (k, end, [x, y], mm) => {
  const h = HANDLE_PX * mm;
  return `<rect class="tempdim-witness" data-tempdim="${k}" data-end="${end}" x="${x - h}" y="${y - h}" width="${2 * h}" height="${2 * h}"/>`;
};

/** The mark that makes a distance a kept dimension: a small dimension sign. */
const keepSvg = (k, [x, y], mm) => {
  const h = 4 * mm;
  return `<g class="tempdim-keep" data-tempdim="${k}"><title>Keep this as a dimension</title><rect x="${x - h}" y="${y - h}" width="${2 * h}" height="${2 * h}"/><line x1="${x - h * 0.6}" y1="${y}" x2="${x + h * 0.6}" y2="${y}"/></g>`;
};

/** The drawing: a wall's length beside it, and each distance with its handles, value and mark. */
function dimensionsSvg() {
  const mm = pixelMm();
  const found = mm ? distances() : null;
  T_.shown = [];
  if (!found) return '';
  const { frame, shown, kind } = found;
  const host = frame.at;
  T_.shown = shown.map((s) => ({ ...s, found }));
  const toMm = (q) => q / STEPS_PER_MM;
  // A point `m` along the measuring line and `c` across it, from the line's start, in millimetres.
  const point = (m, c) => [toMm(frame.a[0] + frame.along[0] * m + frame.across[0] * c), toMm(frame.a[1] + frame.along[1] * m + frame.across[1] * c)];
  const font = 11 * mm;
  const px = mm * STEPS_PER_MM; // steps per screen pixel
  let svg = '';
  const faces = host.refs.filter((r) => r.key === 'exterior' || r.key === 'interior').map((r) => r.at);
  if (kind === 'wall') {
    // The length, on the wall's interior side, off that face: its flip arrows are off the exterior.
    const exteriorAt = refAt(host.refs, 'exterior')?.at ?? 0;
    const interiorAt = refAt(host.refs, 'interior')?.at ?? 0;
    const side = interiorAt >= exteriorAt ? 1 : -1;
    const face = side > 0 ? Math.max(...faces) : Math.min(...faces);
    const off = face + side * LENGTH_OFFSET_PX * px;
    const centre = centreOf(host.refs);
    // Here the measuring line is the wall's normal: a point is (across the wall, along it).
    const [l0, l1] = [point(off, 0), point(off, host.span)];
    const [w0, w1] = [point(centre, 0), point(centre, host.span)];
    const lm = point(off + side * 4 * mm * STEPS_PER_MM, host.span / 2);
    const turn = upright(host.u);
    const keep = point(off + side * 4 * mm * STEPS_PER_MM, host.span / 2 + 34 * px);
    svg += `<g class="tempdim" data-tempdim="length"><line class="dim-w" x1="${w0[0]}" y1="${w0[1]}" x2="${l0[0]}" y2="${l0[1]}"/><line class="dim-w" x1="${w1[0]}" y1="${w1[1]}" x2="${l1[0]}" y2="${l1[1]}"/><line class="dim-line" x1="${l0[0]}" y1="${l0[1]}" x2="${l1[0]}" y2="${l1[1]}"/><text class="dimt" x="${lm[0]}" y="${lm[1]}" font-size="${font}" text-anchor="middle" transform="rotate(${turn} ${lm[0]} ${lm[1]})">${text(host.span / STEPS_PER_MM)}</text>${keepSvg('length', keep, mm)}</g>`;
    shown.forEach((s, k) => {
      // A distance runs square to the wall a little along from its middle, clear of the flip arrows.
      const along = host.span / 2 + 48 * px;
      const [p, q] = [point(s.mine.at, along), point(s.theirs.at, along)];
      const t = point((s.mine.at + s.theirs.at) / 2, along + 6 * px);
      const keepAt = point((s.mine.at + s.theirs.at) / 2, along + 22 * px);
      const across = upright(frame.along);
      const keepable = s.mine.feature && s.theirs.feature;
      svg += `<g class="tempdim" data-tempdim="${k}" data-side="${s.side}" data-to="${s.other}" data-mine="${s.mine.key}" data-theirs="${s.theirs.key}"><line class="dim-line" x1="${p[0]}" y1="${p[1]}" x2="${q[0]}" y2="${q[1]}"/>${handleSvg(k, 'mine', p, mm)}${handleSvg(k, 'theirs', q, mm)}<text class="dimt ${found.placing ? 'tempdim-shown' : 'tempdim-value'}" data-tempdim="${k}" x="${t[0]}" y="${t[1]}" font-size="${font}" text-anchor="middle" transform="rotate(${across} ${t[0]} ${t[1]})">${text(s.value)}</text>${keepable ? keepSvg(k, keepAt, mm) : ''}</g>`;
    });
    return svg;
  }
  // Along a wall, for what it hosts: on the side of its first face, off it.
  const off = Math.max(...faces) + LENGTH_OFFSET_PX * px;
  const centre = centreOf(host.refs);
  const turn = upright(frame.along);
  shown.forEach((s, k) => {
    const [p, q] = [point(s.mine.at, off), point(s.theirs.at, off)];
    const [wp, wq] = [point(s.mine.at, centre), point(s.theirs.at, centre)];
    const t = point((s.mine.at + s.theirs.at) / 2, off + 6 * px);
    const keepAt = point((s.mine.at + s.theirs.at) / 2, off + 20 * px);
    const keepable = !found.placing && s.mine.feature && s.theirs.feature;
    const handles = found.placing ? '' : handleSvg(k, 'mine', p, mm) + handleSvg(k, 'theirs', q, mm);
    svg += `<g class="tempdim${found.placing ? ' placing' : ''}" data-tempdim="${k}" data-side="${s.side}" data-to="${s.other}" data-mine="${s.mine.key}" data-theirs="${s.theirs.key}"><line class="dim-w" x1="${wp[0]}" y1="${wp[1]}" x2="${p[0]}" y2="${p[1]}"/><line class="dim-w" x1="${wq[0]}" y1="${wq[1]}" x2="${q[0]}" y2="${q[1]}"/><line class="dim-line" x1="${p[0]}" y1="${p[1]}" x2="${q[0]}" y2="${q[1]}"/>${handles}<text class="dimt ${found.placing ? 'tempdim-shown' : 'tempdim-value'}" data-tempdim="${k}" x="${t[0]}" y="${t[1]}" font-size="${font}" text-anchor="middle" transform="rotate(${turn} ${t[0]} ${t[1]})">${text(s.value)}</text>${keepable ? keepSvg(k, keepAt, mm) : ''}</g>`;
  });
  return svg;
}

function closeBox() {
  T_.box?.remove();
  T_.box = null;
}

/** The command that moves a hosted element along its host: its kind's own, else `hosted.move`. */
const moveCommand = (el) => entries('elements').find((entry) => entry.move && entry.owns(el))?.move ?? 'hosted.move';

/** Moves the element so the distance `k` reads `typed`; the reason is said when it does not read. */
function useTyped(k, typed) {
  const s = T_.shown[k];
  const piece = s && C.elements.get(s.found.id);
  if (!piece) return;
  const read = typedSteps(typed);
  if (read.refused) {
    say(read.refused);
    return;
  }
  closeBox();
  // Moved by the difference, away from the neighbour for a greater distance.
  const by = read.steps - Math.round((s.theirs.at - s.mine.at) * s.side);
  if (by === 0) return;
  if (s.found.kind === 'hosted') {
    edit(moveCommand(piece.el), { element: piece.el.id, along: typedMm((s.found.along - s.side * by) / STEPS_PER_MM) });
  } else {
    const away = s.found.frame.along;
    const at = piece.el.placement;
    const [x, y] = [Math.round(at.x * STEPS_PER_MM) - Math.round(away[0] * s.side * by), Math.round(at.y * STEPS_PER_MM) - Math.round(away[1] * s.side * by)];
    edit('element.move', { element: piece.el.id, placement: storedPlacement({ x: x / STEPS_PER_MM, y: y / STEPS_PER_MM, z: at.z ?? 0 }) });
  }
  queueDraw();
}

/** The box a distance is typed in, over its value. */
function openBox(k, where) {
  closeBox();
  const s = T_.shown[k];
  if (!s) return;
  const box = document.createElement('input');
  box.className = 'inp tempdim-box';
  box.setAttribute('aria-label', 'Distance');
  box.dataset.tempdim = String(k);
  box.value = text(s.value);
  Object.assign(box.style, { position: 'fixed', left: `${Math.round(where.left)}px`, top: `${Math.round(where.top - 4)}px`, width: '96px', zIndex: 50 });
  box.addEventListener('keydown', (event) => {
    event.stopPropagation();
    if (event.key === 'Enter') {
      event.preventDefault();
      useTyped(k, box.value);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeBox();
    }
  });
  box.addEventListener('blur', () => setTimeout(() => (T_.box === box ? closeBox() : null), 0));
  document.body.appendChild(box);
  T_.box = box;
  box.focus();
  box.select();
}

/** The smallest whole vector along `[x, y]` (steps), as an aligned dimension's direction is sent. */
function wholeDirection([x, y]) {
  const gcd = (p, q) => (q ? gcd(q, p % q) : Math.abs(p));
  const g = gcd(Math.round(x), Math.round(y)) || 1;
  return { x: typedMm(Math.round(x) / g / STEPS_PER_MM), y: typedMm(Math.round(y) / g / STEPS_PER_MM) };
}

/** Makes the distance `k` (or the wall's length) a kept dimension of the open view, bound to its two references. */
function keep(k) {
  if (!C.openView) {
    say('Open a plan view in the project browser first: a dimension belongs to one view.');
    return;
  }
  const found = k === 'length' ? distances() : T_.shown[Number(k)]?.found;
  if (!found?.id) return;
  const { frame } = found;
  let references;
  let middle;
  if (k === 'length') {
    // The wall's two ends, measured along it.
    const host = frame.at;
    references = [{ element: found.id, feature: 'wall.end.start' }, { element: found.id, feature: 'wall.end.end' }];
    const p = [host.a[0] + host.u[0] * (host.span / 2), host.a[1] + host.u[1] * (host.span / 2)];
    edit('dimension.create', {
      dimension: newId('DIM'),
      view: C.openView,
      layout: { kind: 'aligned', through: { x: typedMm(p[0] / STEPS_PER_MM), y: typedMm(p[1] / STEPS_PER_MM) }, direction: wholeDirection(host.d) },
      references,
    });
    return;
  }
  const s = T_.shown[Number(k)];
  // In order along the measuring line, as an aligned dimension's references are sent.
  const ends = [{ element: found.id, ...s.mine }, { element: s.other, ...s.theirs }].sort((a, b) => a.at - b.at);
  references = ends.map(({ element, feature }) => ({ element, feature }));
  const m = (s.mine.at + s.theirs.at) / 2;
  const c = found.kind === 'wall' ? frame.at.span / 2 : centreOf(frame.at.refs);
  middle = [frame.a[0] + frame.along[0] * m + frame.across[0] * c, frame.a[1] + frame.along[1] * m + frame.across[1] * c];
  edit('dimension.create', {
    dimension: newId('DIM'),
    view: C.openView,
    layout: { kind: 'aligned', through: { x: typedMm(Math.round(middle[0]) / STEPS_PER_MM), y: typedMm(Math.round(middle[1]) / STEPS_PER_MM) }, direction: wholeDirection(frame.d) },
    references,
  });
}

/** A click on a witness handle: its end steps to the next reference of its element, round again after the last. */
function stepReference(k, end) {
  const s = T_.shown[k];
  if (!s) return;
  const pin = { ...(T_.pins.sides[s.side] ?? {}) };
  const refs = end === 'mine' ? s.found.selfRefs : s.otherRefs;
  const now = end === 'mine' ? s.mine.key : s.theirs.key;
  const next = refs[(refs.findIndex((r) => r.key === now) + 1) % refs.length].key;
  if (end === 'mine') pin.mine = next;
  else pin.theirs = { id: s.other, key: next };
  T_.pins.sides[s.side] = pin;
  queueDraw();
}

/** A witness handle let go at `at` (model millimetres): its end takes the reference nearest there, within reach. */
function dropReference(k, end, at) {
  const s = T_.shown[k];
  const mm = pixelMm();
  if (!s || !mm) return;
  const { frame } = s.found;
  const m = dot(minus([at.x * STEPS_PER_MM, at.y * STEPS_PER_MM], frame.a), frame.along);
  const reach = REACH_PX * mm * STEPS_PER_MM;
  if (end === 'mine') {
    const near = s.found.selfRefs.reduce((a, b) => (Math.abs(b.at - m) < Math.abs(a.at - m) ? b : a));
    if (Math.abs(near.at - m) > reach) return say('Let go of the handle on a line of the element to measure from there.');
    T_.pins.sides[s.side] = { ...(T_.pins.sides[s.side] ?? {}), mine: near.key };
  } else {
    const middle = centreOf(s.found.selfRefs);
    let best = null;
    for (const other of neighboursOf(s.found)) {
      for (const r of other.refs) if (!best || Math.abs(r.at - m) < Math.abs(best.r.at - m)) best = { other, r };
    }
    if (!best || Math.abs(best.r.at - m) > reach) return say('Let go of the handle on a wall or a grid line to measure to it.');
    const side = centreOf(best.other.refs) > middle ? 1 : -1;
    T_.pins.sides[side] = { ...(T_.pins.sides[side] ?? {}), theirs: { id: best.other.id, key: best.r.key } };
  }
  queueDraw();
  return undefined;
}

/** Every reference a distance of what is measured could go to. */
function neighboursOf(found) {
  const { walls } = settings();
  return found.kind === 'wall' ? wallNeighbours(found.frame.at, walls) : hostNeighbours(found.frame.at, walls);
}

// A press on a distance's value opens its box, on its mark keeps it, on a handle takes the handle;
// nothing under any of them is picked.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0) return;
    const value = event.target.closest?.('#pv-canvas .tempdim-value');
    const mark = event.target.closest?.('#pv-canvas .tempdim-keep');
    const handle = event.target.closest?.('#pv-canvas .tempdim-witness');
    if (!value && !mark && !handle) return;
    event.stopPropagation();
    event.preventDefault();
    if (value) openBox(Number(value.dataset.tempdim), value.getBoundingClientRect());
    else if (mark) keep(mark.dataset.tempdim);
    else T_.witness = { k: Number(handle.dataset.tempdim), end: handle.dataset.end, x: event.clientX, y: event.clientY };
  },
  true,
);
// While the element is dragged its distances are not drawn; they come back when it is let go.
document.addEventListener('pointerdown', (event) => {
  if (event.button === 0 && event.target.closest?.('#pv-canvas g.element.sel, #pv-canvas g.element .sel')) T_.dragging = true;
}, true);
window.addEventListener('pointerup', (event) => {
  if (T_.witness) {
    const { k, end, x, y } = T_.witness;
    T_.witness = null;
    if (Math.hypot(event.clientX - x, event.clientY - y) <= CLICK_PX) stepReference(k, end);
    else dropReference(k, end, toModel(event));
  }
  if (!T_.dragging) return;
  T_.dragging = false;
  queueDraw();
});
// While a door or an opening is being placed, the distances follow the pointer.
window.addEventListener('pointermove', (event) => {
  if (S.screen !== 'plan' || !event.target.closest?.('#pv-canvas svg')) return;
  if (firstAnswer('placing', (entry) => entry.hosted()) !== undefined) queueDraw();
});

// --- The Temporary dimensions dialog ---

function openSettings() {
  const { walls, openings } = settings();
  const rows = (name, list, chosen) =>
    list.map(([id, words]) => `<label class="row"><input type="radio" name="${name}" value="${id}"${id === chosen ? ' checked' : ''}> ${words}</label>`).join('');
  openDlg(
    'Temporary dimensions',
    `<div class="stack-tempdims"><p class="small">Temporary dimensions measure from:</p>` +
      `<fieldset><legend>Walls</legend>${rows('tempdim-walls', WALLS_FROM, walls)}</fieldset>` +
      `<fieldset><legend>Doors, windows and openings</legend>${rows('tempdim-openings', OPENINGS_FROM, openings)}</fieldset></div>`,
    '<button class="btn pri" data-act="stacktempdimsapply">OK</button> <button class="btn" data-act="dgclose">Cancel</button>',
  );
}

function applySettings() {
  const walls = $('[name="tempdim-walls"]:checked')?.value ?? 'centre';
  const openings = $('[name="tempdim-openings"]:checked')?.value ?? 'centre';
  try {
    localStorage.setItem(SETTINGS, JSON.stringify({ walls, openings }));
  } catch {
    say('The setting could not be kept in this browser.');
  }
  // A handle's choice gives way to the new setting.
  T_.pins = { for: null, sides: {} };
  closeDlg();
  queueDraw();
}

// The dialog's acts start `stack`, as every act of the page's own does. Its ribbon entry (Manage >
// Additional Settings > Annotations > Temporary Dimensions) is the ribbon's, which another piece
// builds: it calls `stacktempdims`.
ACT.stacktempdims = openSettings;
ACT.stacktempdimsapply = applySettings;

register.layers({ id: 'tempdims', order: 880, over: () => dimensionsSvg() });

export { distances };
