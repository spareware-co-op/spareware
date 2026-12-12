// Tool: a chosen wall's shape arrows in a section or an elevation (plan job 25.5, piece A243), as the
// other program's (read in its 2027, 12 Dec 2026; construct-standard/02-walls.md, "Once it is
// placed"). A press on a wall's lines in an open section or elevation chooses it, its properties then
// the palette. A chosen wall the view looks at square on (its line along the view's) shows four
// arrows out from the middle of its edges: top, base and each end; one the view cuts square (its line
// along the way the view looks) shows the top and base arrows only. With them, temporary dimensions
// to a tenth, as the other program writes them (2500.0): the length of a wall seen square on above
// it, its height to its left while its top is unconnected, and under it the distance from each of its
// sides to the nearest end or face of another wall the view sees on that side. Drag the top arrow: an
// unconnected wall's Unconnected Height changes; a wall up to a level keeps the level and its Top
// Offset changes. Drag the base arrow: its Base Offset changes and its top stays where it was. Drag an
// end arrow: its line runs on along itself to where it is let go (`wall.ends`, the other end as it
// is). Each is one edit and one undo step, drawn dashed where it was let go until the server answers;
// a refusal is the server's, in the wall's Constraints. The drag is free, to a tenth of a millimetre,
// as the other program's (its 450.3 and -368.3). A wall the view cuts square whose type has layers
// unlocked at their top or bottom (job 28.35) shows, as the other program's (read 12 Dec 2026), an
// arrow over those layers at their own top and one at their own bottom; dragged, they change its Top
// or Base Extension Distance. Not read yet, so not drawn: the arrows of a wall the view sees at an
// angle, those layers' arrows on a wall seen square on, the make-permanent mark of a temporary
// dimension, and the arrows in 3D.

import { register } from '../../core/registry.js';
import { C } from '../../core/state.js';
import { canEdit, manage } from '../../core/problems.js';
import { STEPS_PER_MM, around, storedMm } from '../../core/shapes.js';
import { claimedByOther, queueDraw, toModel } from '../../core/plan.js';
import { DRAG_PX, many } from '../../core/selection.js';
import { typedLength } from './grid.js';
import { ENDS, endsOf } from '../modify/wall-grips.js';
import { extendsAt, extensionOf, hasReach, ownHeight, reachOf, shown } from './wall-constraints.js';
import { lineOf, mm, openLine, viewing } from '../views/sectionview.js';
import { modelLevels } from '../project/levels.js';

// press: an arrow pressed, { id, which, from, x, y } (which: 'top', 'base', '0', '1', or 'ltop' and
// 'lbase' for the layers unlocked at the top and at the bottom); drag, once it
// moves DRAG_PX, { id, which, by } in millimetres; held, a drag let go of, until the server answers.
const D = { press: null, drag: null, held: null };
/** The arrows dragged up and down. */
const UPRIGHT = new Set(['top', 'base', 'ltop', 'lbase']);

/**
 * The open section or elevation in the plan: the direction to the right on its sheet, the way it
 * looks, where its line starts and how far it sees.
 */
function sheetFrame() {
  const view = viewing() ? lineOf(openLine()) : null;
  if (!view) return null;
  const { from, to, look, depth } = view.line;
  const start = [mm(from.x), mm(from.y)];
  const run = Math.hypot(mm(to.x) - start[0], mm(to.y) - start[1]);
  if (!run) return null;
  const d = [(mm(to.x) - start[0]) / run, (mm(to.y) - start[1]) / run];
  // The way it looks: the line turned a quarter to the left, or to the right; the sheet's right is
  // that turned a quarter clockwise (construct-drawing's `Looking::right`).
  const toward = look === 'right' ? [d[1], -d[0]] : [-d[1], d[0]];
  return { right: [toward[1], -toward[0]], toward, start, depth: mm(depth) };
}

/** The least and the most of `along` over a piece's box in the plan, from `from`. */
function spanOf(piece, along, from = [0, 0]) {
  const b = around(piece);
  const xs = [[b.x, b.y], [b.x + b.w, b.y], [b.x, b.y + b.d], [b.x + b.w, b.y + b.d]].map(
    ([x, y]) => (x - from[0]) * along[0] + (y - from[1]) * along[1],
  );
  return [Math.min(...xs), Math.max(...xs)];
}

/** A length as a temporary dimension writes it: to a tenth, always with the tenth (2500.0). */
const tenth = (v) => (Math.round(v * 10) / 10).toFixed(1);

/**
 * Where a wall is on the open view's sheet: `along` when the view looks at it square on, its two
 * ends' x in the order of its ends; `across` when the view cuts it square, its two sides' x; its
 * base's and its top's height; the direction of its line and how that runs on the sheet (1 to the
 * right, -1 to the left); null for a wall the view sees at an angle.
 */
function onSheet(piece) {
  const frame = sheetFrame();
  const ends = endsOf(piece.el);
  if (!frame || !ends || !piece.shape) return null;
  const { right } = frame;
  const [a, b] = ends.map((end) => end.mm);
  const run = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (!run) return null;
  const u = [(b[0] - a[0]) / run, (b[1] - a[1]) / run];
  const runs = u[0] * right[0] + u[1] * right[1];
  const along = Math.abs(Math.abs(runs) - 1) < 1e-9;
  if (!along && Math.abs(runs) > 1e-9) return null;
  const reach = reachOf(piece);
  const level = modelLevels()?.find((one) => one.id === reach.base);
  if (!level) return null;
  const base = storedMm(level.elevation) + reach.offset;
  const top = base + ownHeight(piece);
  const xs = along ? [a, b].map((p) => p[0] * right[0] + p[1] * right[1]) : spanOf(piece, right);
  return { kind: along ? 'along' : 'across', xs, base, top, u, runs: Math.sign(runs), reach, frame, layers: along ? null : layerSpans(piece, a, u, right) };
}

/**
 * Across the sheet, the span of the layers of a wall the view cuts square that run past its top
 * (`top`) and past its base (`bottom`), each null where none does: a layer's faces lie its filled
 * offsets to the right of the wall's line from `a` along `u`.
 */
function layerSpans(piece, a, u, right) {
  const { layers } = extensionOf(piece);
  const across = [u[1], -u[0]];
  const x = (offset) => (a[0] + across[0] * offset) * right[0] + (a[1] + across[1] * offset) * right[1];
  const span = (edge) => {
    const xs = layers.filter((layer) => extendsAt(layer, edge)).flatMap((layer) => [x(storedMm(layer.exterior)), x(storedMm(layer.interior))]);
    return xs.length ? [Math.min(...xs), Math.max(...xs)] : null;
  };
  return { top: span('top'), bottom: span('bottom') };
}

/**
 * The nearest end or face of another wall the view sees on each side of `[left, right]` on the
 * sheet: its x, or null where there is none.
 */
function neighbours(id, [left, right], frame) {
  let near = [null, null];
  for (const [other, piece] of C.elements) {
    if (other === id || !hasReach(piece.el) || !piece.shape) continue;
    const [nearest, farthest] = spanOf(piece, frame.toward, frame.start);
    if (farthest < 0 || nearest > frame.depth) continue;
    for (const x of spanOf(piece, frame.right)) {
      if (x < left - 0.05 && (near[0] === null || x > near[0])) near = [x, near[1]];
      if (x > right + 0.05 && (near[1] === null || x < near[1])) near = [near[0], x];
    }
  }
  return near;
}

/** The wall chosen in the open view whose arrows are shown, or null. */
function chosenWall() {
  if (!viewing() || S.tool !== 'select' || !canEdit() || many()) return null;
  const piece = S.sel ? C.elements.get(S.sel) : null;
  if (!piece || !hasReach(piece.el) || claimedByOther(piece.el.id)) return null;
  return piece;
}

/** One arrow: a triangle out from `[x, y]` (sheet millimetres, y down) along `out`, named by `which`. */
function arrow(which, [x, y], out, s) {
  const [gap, len, wide] = [40 * s, 200 * s, 110 * s];
  const across = [-out[1], out[0]];
  const base = [x + out[0] * gap, y + out[1] * gap];
  const tip = [base[0] + out[0] * len, base[1] + out[1] * len];
  const corners = [tip, [base[0] + across[0] * wide, base[1] + across[1] * wide], [base[0] - across[0] * wide, base[1] - across[1] * wide]];
  const words = { top: 'the top of the wall', base: 'the base of the wall', ltop: 'the top of its unlocked layers', lbase: 'the base of its unlocked layers' }[which] ?? 'the end of the wall';
  return `<polygon class="ln ap af wall-shape" data-wall-shape="${which}" role="button" aria-label="Drag ${words}" points="${corners.map(([px, py]) => `${n0(px)},${n0(py)}`).join(' ')}"/>`;
}

/**
 * A temporary dimension `what` from `a` to `b` (sheet millimetres, y down): its length to a tenth, on
 * the side `side` of the line; a dimension up the sheet reads up it, turned a quarter.
 */
function dimension(what, a, b, side, s) {
  const tick = 120 * s;
  const along = [b[0] - a[0], b[1] - a[1]];
  const run = Math.hypot(along[0], along[1]) || 1;
  const n = [(-along[1] / run) * tick, (along[0] / run) * tick];
  let g = L(a, b, 'ln ap tempdim');
  for (const p of [a, b]) g += L([p[0] - n[0], p[1] - n[1]], [p[0] + n[0], p[1] + n[1]], 'ln ap tempdim');
  const mid = [(a[0] + b[0]) / 2 + side[0] * 160 * s, (a[1] + b[1]) / 2 + side[1] * 160 * s];
  const turned = Math.abs(along[0]) < Math.abs(along[1]) ? ` transform="rotate(-90 ${n0(mid[0])} ${n0(mid[1])})"` : '';
  return `<g data-dim="${what}">${g}${TX(mid[0], mid[1], s, tenth(run), 'tf tempdim', 220, 'middle', turned)}</g>`;
}

/** The chosen wall's arrows and temporary dimensions over the open view. */
function arrowsSvg(s) {
  const piece = chosenWall();
  const at = piece && onSheet(piece);
  if (!at) return '';
  const id = piece.el.id;
  let { base, top } = at;
  const xs = [...at.xs];
  const held = D.held?.id === id && C.asked.has(D.held.counter) ? D.held : null;
  const moving = (D.drag?.id === id ? D.drag : null) ?? held;
  const ext = extensionOf(piece);
  let [lifted, lowered] = [at.top + ext.top, at.base + ext.base];
  if (moving?.which === 'top') top += moving.by;
  else if (moving?.which === 'base') base += moving.by;
  else if (moving?.which === 'ltop') lifted += moving.by;
  else if (moving?.which === 'lbase') lowered += moving.by;
  else if (moving) xs[Number(moving.which)] += moving.by;
  const [left, right] = [Math.min(...xs), Math.max(...xs)];
  // The sheet's y runs down: a height is written negated, as the server's picture is.
  let g = '';
  if (moving) g += PL([[left, -base], [right, -base], [right, -top], [left, -top]], 'ln ap dd', true);
  else g += PL([[left, -base], [right, -base], [right, -top], [left, -top]], 'ln ap hv', true);
  const middle = (left + right) / 2;
  g += arrow('top', [middle, -top], [0, -1], s) + arrow('base', [middle, -base], [0, 1], s);
  // The layers unlocked at the top and at the bottom: an arrow over them at their own top and base.
  if (at.layers?.top && ext.open.top) g += arrow('ltop', [(at.layers.top[0] + at.layers.top[1]) / 2, -lifted], [0, -1], s);
  if (at.layers?.bottom && ext.open.base) g += arrow('lbase', [(at.layers.bottom[0] + at.layers.bottom[1]) / 2, -lowered], [0, 1], s);
  if (at.kind === 'along') {
    for (const [end, x] of xs.entries()) g += arrow(String(end), [x, -(base + top) / 2], [x === left && xs[1 - end] !== left ? -1 : 1, 0], s);
  }
  const gap = 600 * s;
  if (at.kind === 'along') g += dimension('length', [left, -top - gap], [right, -top - gap], [0, -1], s);
  if (!at.reach.top) g += dimension('height', [left - gap, -base], [left - gap, -top], [-1, 0], s);
  const [before, after] = neighbours(id, [left, right], at.frame);
  if (before !== null) g += dimension('before', [before, -base + gap], [left, -base + gap], [0, -1], s);
  if (after !== null) g += dimension('after', [right, -base + gap], [after, -base + gap], [0, -1], s);
  return `<g class="wall-shape-grips" data-grips="${esc(id)}" data-wall-sheet="${esc(id)}">${g}</g>`;
}

/** A drag let go: the change goes to the server, as the other program's palette would take it. */
function letGo() {
  const drag = D.drag;
  D.press = null;
  D.drag = null;
  const piece = drag && C.elements.get(drag.id);
  const at = piece && onSheet(piece);
  if (!at || !drag.by) {
    queueDraw();
    return;
  }
  const counter = C.counter + 1;
  D.held = { ...drag, counter };
  const answered = () => {
    if (D.held?.counter === counter) D.held = null;
    queueDraw();
  };
  const { reach } = at;
  const where = `wallcon:${drag.id}`;
  if (drag.which === 'top') {
    const args = reach.top ? { top_offset: shown(reach.topOffset + drag.by) } : { height: shown(reach.height + drag.by) };
    manage('wall.levels', { element: drag.id, ...args }, where, answered);
  } else if (drag.which === 'base') {
    // The top stays where it was: a top on a level stays there; an unconnected one is that much less high.
    const args = { offset: shown(reach.offset + drag.by) };
    if (!reach.top) args.height = shown(reach.height - drag.by);
    manage('wall.levels', { element: drag.id, ...args }, where, answered);
  } else if (drag.which === 'ltop' || drag.which === 'lbase') {
    const ext = extensionOf(piece);
    const args = drag.which === 'ltop' ? { top_extension: shown(ext.top + drag.by) } : { base_extension: shown(ext.base + drag.by) };
    manage('wall.levels', { element: drag.id, ...args }, where, answered);
  } else if (at.kind === 'along') {
    const end = Number(drag.which);
    const along = drag.by * at.runs;
    const steps = endsOf(piece.el)[end].steps.map((v, axis) => Math.round(v + at.u[axis] * along * STEPS_PER_MM));
    manage('wall.ends', { element: drag.id, [ENDS[end]]: steps.map((v) => typedLength(`length:q0:${v}`)) }, where, answered);
  }
  queueDraw();
}

// A press on a wall's lines in an open section or elevation chooses the wall; a press on a chosen
// wall's arrow starts its drag. Both are this tool's, before the plan's own press.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || !viewing() || S.tool !== 'select') return;
    const pressed = event.target.closest?.('[data-wall-shape]');
    if (pressed) {
      const piece = chosenWall();
      if (!piece) return;
      event.stopPropagation();
      event.preventDefault();
      D.press = { id: piece.el.id, which: pressed.dataset.wallShape, from: toModel(event), x: event.clientX, y: event.clientY };
      return;
    }
    if (event.shiftKey || event.ctrlKey || event.metaKey) return;
    const id = event.target.closest?.('#pv-canvas [data-section-view] [data-element]')?.dataset.element;
    if (!id || !hasReach(C.elements.get(id)?.el)) return;
    event.stopPropagation();
    if (S.sel !== id) select(id);
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  const press = D.press;
  if (!press || !$('#pv-canvas svg')) return;
  if (!(event.buttons & 1)) {
    D.press = null;
    D.drag = null;
    queueDraw();
    return;
  }
  if (!D.drag && Math.hypot(event.clientX - press.x, event.clientY - press.y) < DRAG_PX) return;
  const at = toModel(event);
  const by = UPRIGHT.has(press.which) ? press.from.y - at.y : at.x - press.from.x;
  D.drag = { id: press.id, which: press.which, by: Math.round(by * 10) / 10 };
  queueDraw();
});
window.addEventListener('pointerup', () => {
  if (D.press) letGo();
});
window.addEventListener('pointercancel', () => {
  if (!D.press) return;
  D.press = null;
  D.drag = null;
  queueDraw();
});

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.layers({ id: 'wall-shape', order: 95, over: (scale) => arrowsSvg(scale) });

export { onSheet };
