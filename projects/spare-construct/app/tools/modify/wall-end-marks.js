// Tool: the marks by each end of a chosen layered wall, as the other program shows them (its 2027,
// read and pictured on 12 Dec 2026; construct-standard 02-walls, "Wrapping at each end of one wall").
//
// - Wrapping at an end: where the wall's type wraps at ends, a small mark just inside each end on the
//   wall's INTERIOR side shows what a click will give: three straight bars where that end wraps
//   (click: it stops wrapping, ending square), a layer folded round another where it does not (click:
//   it wraps again). One `wall.wrap` edit, `{element, at, wrap}`; the server refuses it, in the other
//   program's words, where the type does not wrap at ends ("End wrapping is disabled in wall type."),
//   and a type that does not shows no such mark.
// - Allow Join: at an end where joins are disallowed, a small T on its side just inside that end on
//   the wall's EXTERIOR side; a click allows joins there again, one `wall.join.end` edit (Disallow
//   Join is on the end dot's right-click menu, wall-grips.js).
//
// Each is one undo step; a refusal is the server's reason, under the wall's handles in its properties
// (`grips:<id>`, wall-grips.js). Nothing is worked out here beyond where to draw the marks: which ends
// wrap is the server's (`filled`'s `wrap`), what a click sends is the wall's own record.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { LAYERED, STEPS_PER_MM, lineOf } from '../../core/shapes.js';
import { canEdit, manage } from '../../core/problems.js';
import { claimedByOther, planReplaced } from '../../core/plan.js';
import { many } from '../../core/selection.js';
import { ENDS, endsOf } from './wall-grips.js';

/** The chosen layered wall, which has the marks; null while none is, or another person holds it. */
function chosenWall() {
  if (S.screen !== 'plan' || planReplaced() || S.tool !== 'select' || !canEdit() || many()) return null;
  const piece = S.sel ? C.elements.get(S.sel) : null;
  if (piece?.el.recipe?.op !== LAYERED || claimedByOther(piece.el.id)) return null;
  return piece;
}

/** Whether `piece`'s wrapping is switched off at `at` (`start` or `end`), as its record keeps it. */
const switchedOff = (piece, at) => (piece.el.recipe.args?.wrapping?.off ?? []).includes(at);
/** Whether joins are disallowed at `at`, as its record keeps it. */
const disallowed = (piece, at) => (piece.el.recipe.args?.joining?.disallow ?? []).includes(at);
/** Whether `piece`'s type wraps at ends, as the server filled it. */
const wrapsAtEnds = (piece) => {
  const ends = piece.fill?.recipe?.args?.wrap?.ends;
  return Boolean(ends) && ends !== 'none';
};

/**
 * A mark's frame at end `k` of the wall from `a` to `b` (model millimetres): its centre, just inside
 * the end and off the face on `side` (+1 exterior, -1 interior), and the unit vectors along the wall
 * (`t`, into it from that end) and out from the face (`n`). Walking from the start to the end the
 * exterior is on the right; flipped, on the left (as the flip arrows, wall-grips.js).
 */
function frame(piece, [a, b], k, side, s) {
  const run = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (!run) return null;
  const along = [(b[0] - a[0]) / run, (b[1] - a[1]) / run];
  const flipped = piece.el.props?.['wall.flipped'] === 'yesno:yes' ? -1 : 1;
  const n = [along[1] * flipped * side, -along[0] * flipped * side];
  const t = k === 0 ? along : [-along[0], -along[1]];
  const line = lineOf(piece);
  // How far the face on that side is from the wall's line.
  const face = line ? Math.abs(side > 0 ? line.exterior : line.interior) / STEPS_PER_MM : 150;
  const end = k === 0 ? a : b;
  // Clear of the end dot (110 across, wall-grips.js) whatever the wall's thickness.
  const inset = 130 * s;
  const off = face + 180 * s;
  return { c: [end[0] + t[0] * inset + n[0] * off, end[1] + t[1] * inset + n[1] * off], t, n };
}

/** A point of a mark, `u` along the wall and `v` out from the face, about its centre. */
const at = ({ c, t, n }, u, v) => `${n0(c[0] + t[0] * u + n[0] * v)},${n0(c[1] + t[1] * u + n[1] * v)}`;
/** A closed outline through points of a mark. */
const ring = (f, points) => `M${points.map(([u, v]) => at(f, u, v)).join('L')}Z`;

/** The wrapping mark: three straight bars (click: stop wrapping), or a layer folded round a nested one (click: wrap). */
function wrapMark(f, wraps, s) {
  const [w, h] = [100 * s, 70 * s];
  let d = ring(f, [[-w, -h], [w, -h], [w, h], [-w, h]]);
  if (wraps) {
    for (const v of [-h / 3, h / 3]) d += `M${at(f, -w, v)}L${at(f, w, v)}`;
  } else {
    // A layer folded round the end: a U open towards the face, and a smaller one inside it.
    d += `M${at(f, -w * 0.6, -h)}L${at(f, -w * 0.6, h * 0.45)}L${at(f, w * 0.6, h * 0.45)}L${at(f, w * 0.6, -h)}`;
    d += `M${at(f, -w * 0.2, -h)}L${at(f, -w * 0.2, -h * 0.05)}L${at(f, w * 0.2, -h * 0.05)}L${at(f, w * 0.2, -h)}`;
  }
  return d;
}

/** The Allow Join mark: a T on its side, its bar square to the wall at the end's side, its stem into the wall's length. */
function joinMark(f, s) {
  const [bar, stem, thick] = [60 * s, 110 * s, 30 * s];
  return ring(f, [
    [-thick, -bar],
    [thick, -bar],
    [thick, -thick / 2],
    [thick + stem, -thick / 2],
    [thick + stem, thick / 2],
    [thick, thick / 2],
    [thick, bar],
    [-thick, bar],
  ]);
}

/** The marks of the chosen wall, over its handles. */
function marksSvg(s) {
  const piece = chosenWall();
  const ends = piece && endsOf(piece.el);
  if (!ends) return '';
  const points = ends.map((end) => end.mm);
  let g = '';
  for (const [k, end] of ENDS.entries()) {
    if (wrapsAtEnds(piece)) {
      const f = frame(piece, points, k, -1, s);
      const wraps = !switchedOff(piece, end);
      const words = wraps ? `Stop wrapping at its ${end}` : `Wrap at its ${end}`;
      if (f) {
        g += `<path class="ln ap pf wall-wrap-mark" data-wall-wrap-end="${end}" data-wraps="${wraps}" role="button" aria-label="${words}" d="${wrapMark(f, wraps, s)}"/>`;
      }
    }
    if (disallowed(piece, end)) {
      const f = frame(piece, points, k, 1, s);
      if (f) g += `<path class="ln ap pf wall-join-mark" data-wall-join-end="${end}" role="button" aria-label="Allow Join at its ${end}" d="${joinMark(f, s)}"/>`;
    }
  }
  return g ? `<g class="wall-marks" data-grips="${esc(piece.el.id)}">${g}</g>` : '';
}

// In the plan, before the elements' own handlers: a mark clicked.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select') return;
    const mark = event.target.closest?.('#pv-canvas svg g.wall-marks [data-wall-wrap-end], #pv-canvas svg g.wall-marks [data-wall-join-end]');
    if (!mark) return;
    event.stopPropagation();
    const piece = chosenWall();
    if (!piece || piece.el.id !== mark.closest('g.wall-marks').dataset.grips) return;
    const claim = claimedByOther(piece.el.id);
    if (claim) {
      say(`${claim.name} is working on this.`);
      return;
    }
    const id = piece.el.id;
    if (mark.dataset.wallWrapEnd) {
      const end = mark.dataset.wallWrapEnd;
      manage('wall.wrap', { element: id, at: end, wrap: switchedOff(piece, end) }, `grips:${id}`);
    } else {
      manage('wall.join.end', { element: id, at: mark.dataset.wallJoinEnd, allow: true }, `grips:${id}`);
    }
  },
  true,
);

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md): drawn
// just above the wall's handles.
register.layers({ id: 'wall-end-marks', order: 91, over: (scale) => marksSvg(scale) });
