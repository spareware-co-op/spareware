// Tool: a selected wall's handles (plan job 25.5, piece A153). A selected straight wall (layered or
// stacked) shows a dot at each end: drag one and let go, and that end goes there, one `wall.ends`
// edit; the walls that end on it go with it, and what the wall hosts keeps its distance from the end
// that stayed (the server works that out, construct-modify's `ends`). A selected layered wall shows
// a pair of flip arrows off its exterior face: click them, or press Space, and it flips about its
// location line, one `wall.flip` edit. Each is one undo step. While an end is dragged it keeps to the
// plan's snap, or lands exactly on the end of another wall near the pointer, so the two join; the
// wall's new line is drawn dashed until the server answers. Nothing is worked out here beyond where
// the pointer is: a refusal is the server's reason, in the wall's properties. Press the chosen wall itself
// and pull, and it moves square to its line only, as the other program's does (piece A240): one
// `wall.drag` edit, the walls joined to it at its ends or abutting it going with it. Right-click an end dot of a
// selected layered wall and the menu offers Disallow Join or Allow Join there, as the other program's
// (piece A239), with the wall's own rows: Change wall's orientation and Select Joined Elements.

import { late } from '../../core/late.js';
import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS, edit } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { ARC, LAYERED, STEPS_PER_MM, lineOf } from '../../core/shapes.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { claimedByOther, planReplaced, queueDraw, snap, toModel } from '../../core/plan.js';
import { DRAG_PX, changeBy, kindNamed, many } from '../../core/selection.js';
import { typedLength } from '../architecture/grid.js';

const STACKED = 'wall.stacked';
const ENDS = ['start', 'end'];
/** How near an end of another wall the pointer is, in paper millimetres at 1:1, for the end to land on it. */
const REACH = 300;

Object.assign(WORDS, { 'wall.ends': 'moved an end of', 'wall.flip': 'flipped', 'wall.drag': 'moved' });
Object.assign(STEP_WORDS, { 'wall.ends': 'moving an end of a wall', 'wall.flip': 'flipping a wall', 'wall.drag': 'moving a wall' });

// drag: an end being dragged, { id, end, to }; held: an end let go of, drawn until the server answers
const H = { drag: null, held: null };
// The chosen wall pressed away from its handles (piece A240): press, { id, x, y, from } until it moves
// DRAG_PX; body, { id, by } once it is a drag, `by` the pull square to its line in millimetres; held,
// a drag let go of, drawn until the server answers.
const B = { press: null, body: null, held: null };

/** A straight wall of the open model, which has end handles: layered or stacked. */
function straightWall(id) {
  const piece = id ? C.elements.get(id) : null;
  const op = piece?.el.recipe?.op;
  return op === LAYERED || op === STACKED ? piece : null;
}

/** A wall's two ends in the model, each as grid steps and millimetres; null for a record without them. */
function endsOf(el) {
  const args = el.recipe?.args;
  if (!args?.start || !args?.end) return null;
  const { x, y } = el.placement;
  return ENDS.map((name) => {
    const steps = args[name].map((text, axis) => Number(String(text).split(':').pop()) + (axis ? y : x) * STEPS_PER_MM);
    return { steps, mm: steps.map((v) => v / STEPS_PER_MM) };
  });
}

/** Where a dragged end goes: onto the nearest end of another wall within reach, else the plan's snap. */
function landing(at, drag) {
  const reach = REACH * (AS[S.scale] || 1);
  let best = null;
  for (const [id, piece] of C.elements) {
    const op = piece.el.recipe?.op;
    if (id === drag.id || !(op === LAYERED || op === STACKED || op === ARC)) continue;
    for (const end of endsOf(piece.el) ?? []) {
      const d = Math.hypot(end.mm[0] - at.x, end.mm[1] - at.y);
      if (d <= reach && (!best || d < best.d)) best = { d, end };
    }
  }
  if (best) return best.end;
  const mm = [snap(at.x), snap(at.y)];
  return { steps: mm.map((v) => v * STEPS_PER_MM), mm };
}

/** The flip arrows: two heads pointing apart across the wall, off the middle of its exterior face. */
function flipArrows(piece, [a, b], s) {
  const run = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (!run) return '';
  const t = [(b[0] - a[0]) / run, (b[1] - a[1]) / run];
  // Walking from the start to the end the exterior is on the right; flipped, on the left.
  const side = piece.el.props?.['wall.flipped'] === 'yesno:yes' ? -1 : 1;
  const n = [t[1] * side, -t[0] * side];
  const line = lineOf(piece);
  const half = line ? Math.max(Math.abs(line.exterior), Math.abs(line.interior)) / STEPS_PER_MM : 150;
  const off = half + 350 * s;
  const c = [(a[0] + b[0]) / 2 + n[0] * off, (a[1] + b[1]) / 2 + n[1] * off];
  const [gap, len, wide] = [40 * s, 160 * s, 90 * s];
  const head = (u) => {
    const base = [c[0] + u[0] * gap, c[1] + u[1] * gap];
    const tip = [base[0] + u[0] * len, base[1] + u[1] * len];
    const corners = [tip, [base[0] + t[0] * wide, base[1] + t[1] * wide], [base[0] - t[0] * wide, base[1] - t[1] * wide]];
    return `<polygon class="ln ap af" points="${corners.map(([x, y]) => `${n0(x)},${n0(y)}`).join(' ')}"/>`;
  };
  return `<g class="wall-flip" data-wall-flip="yes" role="button" aria-label="Flip the wall">${head(n)}${head([-n[0], -n[1]])}</g>`;
}

/** The handles of the selected wall, over everything else in the plan; none while more than one thing is chosen. */
function gripsSvg(s) {
  // A section or an elevation opened in the pane is not the plan: a wall chosen there has its own arrows (wall-shape.js).
  if (S.screen !== 'plan' || planReplaced() || S.tool !== 'select' || !canEdit() || many()) return '';
  const piece = straightWall(S.sel);
  if (!piece || claimedByOther(piece.el.id)) return '';
  const ends = endsOf(piece.el);
  if (!ends) return '';
  const points = ends.map((end) => end.mm);
  // An end let go of is drawn where it landed while its edit is out; a refusal ends that.
  const held = H.held?.id === piece.el.id && C.asked.has(H.held.counter) ? H.held : null;
  const moving = (H.drag?.id === piece.el.id && H.drag.to ? H.drag : null) ?? held;
  const heldBody = B.held?.id === piece.el.id && C.asked.has(B.held.counter) ? B.held : null;
  const body = (B.body?.id === piece.el.id ? B.body : null) ?? heldBody;
  let g = '';
  if (moving) {
    points[moving.end] = moving.to.mm;
    g += L(points[0], points[1], 'ln ap dd');
  } else if (body) {
    for (const point of points) {
      point[0] += body.by[0];
      point[1] += body.by[1];
    }
    g += L(points[0], points[1], 'ln ap dd');
  }
  if (piece.el.recipe.op === LAYERED && !moving && !body) g += flipArrows(piece, points, s);
  const r = 110 * s;
  for (const [end, [x, y]] of points.entries()) {
    g += `<circle class="ln ap pf wall-end" data-wall-end="${end}" cx="${n0(x)}" cy="${n0(y)}" r="${n0(r)}"/>`;
  }
  return `<g class="wall-grips" data-grips="${esc(piece.el.id)}">${g}</g>`;
}

/** Flips a layered wall about its location line. */
function flip(id) {
  manage('wall.flip', { element: id }, `grips:${id}`);
}

/** An end let go: where it landed goes to the server, the other end as it is. */
function letGo() {
  const drag = H.drag;
  if (!drag) return;
  H.drag = null;
  const piece = straightWall(drag.id);
  const from = piece && endsOf(piece.el)?.[drag.end];
  if (!from || !drag.to || drag.to.steps.join() === from.steps.join()) {
    queueDraw();
    return;
  }
  const typed = drag.to.steps.map((steps) => typedLength(`length:q0:${steps}`));
  // The counter the edit is about to take: the end is drawn where it landed until the server answers.
  const counter = C.counter + 1;
  H.held = { ...drag, counter };
  const answered = () => {
    if (H.held?.counter === counter) H.held = null;
    queueDraw();
  };
  manage('wall.ends', { element: drag.id, [ENDS[drag.end]]: typed }, `grips:${drag.id}`, answered);
  queueDraw();
}

/**
 * The part of a pull `[x, y]` (millimetres) square to the line of wall `id`, as the other program moves
 * a wall dragged by its body (construct-standard 02-walls, read 12 Dec 2026): its distance across the
 * line keeps to the plan's snap. The server takes only that part again (construct-modify's `drag`).
 */
function squarePull(id, [x, y]) {
  const ends = endsOf(C.elements.get(id)?.el ?? {});
  if (!ends) return [0, 0];
  const [a, b] = ends.map((end) => end.mm);
  const run = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (!run) return [0, 0];
  const n = [-(b[1] - a[1]) / run, (b[0] - a[0]) / run];
  const across = snap(x * n[0] + y * n[1]);
  return [n[0] * across, n[1] * across];
}

/** A drag of the wall itself let go: the pull square to its line goes to the server. */
function letGoOfBody() {
  // Only a press on a wall is this drag's: any other button let go (a right-click's, a click in a
  // menu) leaves the plan as it is.
  if (!B.press && !B.body) return;
  const body = B.body;
  B.press = null;
  B.body = null;
  if (!body || !body.by.some((v) => Math.abs(v) > 1e-9)) {
    queueDraw();
    return;
  }
  const typed = body.by.map((mm) => typedLength(`length:q0:${Math.round(mm * STEPS_PER_MM)}`));
  const counter = C.counter + 1;
  B.held = { ...body, counter };
  const answered = () => {
    if (B.held?.counter === counter) B.held = null;
    queueDraw();
  };
  manage('wall.drag', { element: body.id, by: typed }, `grips:${body.id}`, answered);
  queueDraw();
}

// A press on a straight wall itself, away from its handles: the plan's own (it chooses the wall), and
// once it moves DRAG_PX a drag of the wall, square to its line, as the other program's.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || event.shiftKey || event.ctrlKey || event.metaKey) return;
    if (S.screen !== 'plan' || S.tool !== 'select' || late.DM.adding || !canEdit() || many()) return;
    if (event.target.closest?.('[data-grips]')) return;
    // The wall pressed, chosen or not: the plan's own press chooses it.
    const piece = straightWall(event.target.closest?.('#pv-canvas svg [data-id]')?.dataset.id);
    if (!piece || claimedByOther(piece.el.id)) return;
    B.press = { id: piece.el.id, x: event.clientX, y: event.clientY, from: toModel(event) };
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  const press = B.press;
  if (!press || !$('#pv-canvas svg')) return;
  if (!(event.buttons & 1)) {
    B.press = null;
    B.body = null;
    queueDraw();
    return;
  }
  if (!B.body && Math.hypot(event.clientX - press.x, event.clientY - press.y) < DRAG_PX) return;
  // The plan's own press claimed the wall (core/plan.js).
  if (!B.body) B.held = null;
  const at = toModel(event);
  B.body = { id: press.id, by: squarePull(press.id, [at.x - press.from.x, at.y - press.from.y]) };
  queueDraw();
});
window.addEventListener('pointerup', letGoOfBody);
window.addEventListener('pointercancel', () => {
  if (!B.press && !B.body) return;
  B.press = null;
  B.body = null;
  queueDraw();
});

// In the plan, before the elements' own handlers: an end dot taken, or the flip arrows clicked.
document.addEventListener(
  'pointerdown',
  (event) => {
    // While a dimension is being added a press picks what it measures to, never a handle.
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select' || late.DM.adding) return;
    const grips = event.target.closest?.('#pv-canvas svg g.wall-grips');
    if (!grips) return;
    event.stopPropagation();
    const piece = straightWall(grips.dataset.grips);
    if (!piece || !canEdit()) return;
    const claim = claimedByOther(piece.el.id);
    if (claim) {
      say(`${claim.name} is working on this.`);
      return;
    }
    if (event.target.closest('[data-wall-flip]')) {
      flip(piece.el.id);
      return;
    }
    const end = event.target.closest('[data-wall-end]');
    if (!end) return;
    edit('element.claim', { element: piece.el.id });
    H.held = null;
    H.drag = { id: piece.el.id, end: Number(end.dataset.wallEnd), to: null };
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  if (!H.drag || !$('#pv-canvas svg')) return;
  H.drag.to = landing(toModel(event), H.drag);
  queueDraw();
});
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', letGo);
// Space flips the selected layered wall, as its flip arrows do.
document.addEventListener('keydown', (event) => {
  if (event.key !== ' ' || S.screen !== 'plan' || S.tool !== 'select' || !canEdit() || many()) return;
  if (event.target.closest?.('input,textarea,select,button,[contenteditable]')) return;
  const piece = straightWall(S.sel);
  if (piece?.el.recipe.op !== LAYERED || claimedByOther(piece.el.id)) return;
  event.preventDefault();
  flip(piece.el.id);
});

/**
 * Its rows of the right-click menu (core/menu.js), in the other program's words (construct-standard
 * 02-walls, read 12 Dec from its 2027 string table and 6 Dec in it), while one layered wall is chosen:
 * on one of its end dots, Disallow Join where joins are allowed there and Allow Join where they are
 * not (J underlined), one `wall.join.end` edit; Change wall's orientation, as its flip arrows; and
 * Select Joined Elements, the walls it is joined with as its properties list them (greyed with none).
 */
function menuRows(event) {
  if (S.screen !== 'plan' || S.tool !== 'select' || many()) return undefined;
  const piece = straightWall(S.sel);
  if (piece?.el.recipe.op !== LAYERED) return undefined;
  const id = piece.el.id;
  const rows = [];
  const editable = canEdit() && !claimedByOther(id);
  const dot = event.target.closest?.('g.wall-grips [data-wall-end]');
  if (dot && editable && dot.closest('g.wall-grips').dataset.grips === id) {
    const at = ENDS[Number(dot.dataset.wallEnd)];
    const allowed = !(piece.el.recipe.args?.joining?.disallow ?? []).includes(at);
    rows.push({
      label: allowed ? 'Disallow Join' : 'Allow Join',
      key: 'J',
      run: () => manage('wall.join.end', { element: id, at, allow: !allowed }, `grips:${id}`),
    });
  }
  if (editable) rows.push({ label: "Change wall's orientation", run: () => flip(id) });
  const joined = piece.fill?.recipe?.args?.joins?.with ?? [];
  rows.push({
    label: 'Select Joined Elements',
    run: () => changeBy('replace', new Map(joined.map((other) => [other, kindNamed(other)])), joined[0]),
    disabled: !joined.length,
  });
  return rows;
}

/** What a selected straight wall's properties say of its handles, and the server's reason for a refusal. */
function gripsRow(piece) {
  if (!straightWall(piece.el.id) || piece.el.id !== S.sel || !canEdit() || many()) return undefined;
  const flips = piece.el.recipe.op === LAYERED ? ' Click its flip arrows, or press Space, to flip it.' : '';
  const joins =
    piece.el.recipe.op === LAYERED
      ? ' Right-click an end dot to allow or disallow joins there. Where its type wraps at ends, click the mark by an end to stop or start wrapping there.'
      : '';
  return `<p class="pad small faint" data-grips-help>Drag an end dot to move that end: the walls that end there go with it. Drag the wall itself to move it square to its line: the walls joined to it go with it.${flips}${joins}</p>${problem(`grips:${piece.el.id}`)}`;
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.layers({ id: 'wall-grips', order: 90, over: (scale) => gripsSvg(scale) });
register.properties({ id: 'wall-grips', order: 70, properties: (piece) => gripsRow(piece) });
register.menus({ id: 'wall-grips', order: 100, items: menuRows });
// A straight wall is dragged by its body here, square to its line, never by the plan's own drag of an
// element's placement (register.elements, `drags`).
register.elements({ id: 'wall-body', owns: (el) => el?.recipe?.op === LAYERED || el?.recipe?.op === STACKED, drags: () => false });

export { ENDS, endsOf };
