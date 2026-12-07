// Tool: the handles of a selected boundary (plan job 25.5, piece A153). A selected element of any kind
// that registers its outline (`register.grips`, core/registry.js: floors, ceilings and roofs in
// grips-slabs.js, floor openings and shafts in grips-voids.js) shows a dot at each corner of each of
// its loops and a bar at the middle of each edge. Drag a dot and let go: that corner goes there. Drag
// a bar: that edge moves square to itself, its two corners with it. Each is one edit of the kind's own
// boundary command, so one undo step; the loops are drawn dashed where they would go until the server
// answers. A dragged corner keeps to the plan's snap, and an edge moves by whole snap steps. Nothing
// is checked here: a refusal is the server's reason, in the element's properties. While a tool waits
// for a click on the element (a floor's slope arrow or edges, a slab's shape points, registered as
// `register.picking`), the handles are not drawn, so the click reaches that tool.

import { entries, register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { edit } from '../../core/channel.js';
import { STEPS_PER_MM } from '../../core/shapes.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { claimedByOther, queueDraw, toModel } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { many } from '../../core/selection.js';
import { late } from '../../core/late.js';

// drag: a corner or an edge being dragged, { id, loop, corner | edge, from, loops }; held: the loops
// let go of, drawn until the server answers, { id, loops, counter }
const B = { drag: null, held: null };

/**
 * The selected element's piece, the grips entry that outlines it and its outline; null for none, and
 * while a tool waits for a click on it (`register.picking`), so the click reaches that tool.
 */
function outlined(id) {
  const piece = id ? C.elements.get(id) : null;
  if (!piece || entries('picking').some((pick) => pick.busy(piece.el))) return null;
  for (const entry of entries('grips')) {
    const outline = entry.outline(piece.el);
    if (outline !== undefined) return { piece, entry, outline };
  }
  return null;
}

const mmOf = (at) => at.map((v) => v / STEPS_PER_MM);
const ring = (loop) => `M${loop.map((corner) => mmOf(corner.at).map(n0).join(',')).join('L')}Z`;

/** The handles of the selected element, over everything else in the plan; none while more than one thing is chosen. */
function gripsSvg(s) {
  if (S.screen !== 'plan' || S.tool !== 'select' || !canEdit() || many()) return '';
  const found = outlined(S.sel);
  if (!found?.outline.loops || claimedByOther(found.piece.el.id)) return '';
  const id = found.piece.el.id;
  // Loops let go of are drawn where they went while their edit is out; a refusal ends that.
  const held = B.held?.id === id && C.asked.has(B.held.counter) ? B.held : null;
  const moving = (B.drag?.id === id && B.drag.loops ? B.drag : null) ?? held;
  const loops = moving?.loops ?? found.outline.loops;
  let g = moving ? `<path class="ln ap dd" d="${loops.map(ring).join('')}"/>` : '';
  const r = 90 * s;
  for (const [l, loop] of loops.entries()) {
    for (const [k, corner] of loop.entries()) {
      const [ax, ay] = mmOf(corner.at);
      const [bx, by] = mmOf(loop[(k + 1) % loop.length].at);
      const turn = (Math.atan2(by - ay, bx - ax) * 180) / Math.PI;
      const [mx, my] = [(ax + bx) / 2, (ay + by) / 2];
      g += `<rect class="ln ap pf bound-edge" data-loop="${l}" data-edge="${k}" x="${n0(mx - 2 * r)}" y="${n0(my - r / 2)}" width="${n0(4 * r)}" height="${n0(r)}" transform="rotate(${turn.toFixed(3)} ${n0(mx)} ${n0(my)})"/>`;
    }
    for (const [k, corner] of loop.entries()) {
      const [x, y] = mmOf(corner.at);
      g += `<circle class="ln ap pf bound-corner" data-loop="${l}" data-corner="${k}" cx="${n0(x)}" cy="${n0(y)}" r="${n0(r)}"/>`;
    }
  }
  return `<g class="bound-grips" data-grips="${esc(id)}">${g}</g>`;
}

/** The loops with the dragged corner where the pointer is, or the dragged edge moved square to itself. */
function dragged(drag, at, loops) {
  const moved = loops.map((loop) => loop.map((corner) => ({ ...corner, at: [...corner.at] })));
  const loop = moved[drag.loop];
  if (drag.corner !== undefined) {
    // From where the corner was: by whole increments, as a point drawn from one moves (core/snaps.js).
    const was = loops[drag.loop][drag.corner].at.map((v) => v / STEPS_PER_MM);
    loop[drag.corner].at = snapped(at, { from: was, skip: drag.id }).map((v) => Math.round(v * STEPS_PER_MM));
    return moved;
  }
  const next = (drag.edge + 1) % loop.length;
  const [a, b] = [loop[drag.edge].at, loop[next].at];
  const run = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (!run) return moved;
  // Square to the edge, by the pointer's travel that way, where the snaps put it from where the edge
  // was grabbed (core/snaps.js: a snap in reach, else whole length increments).
  const n = [-(b[1] - a[1]) / run, (b[0] - a[0]) / run];
  const travel = (at.x - drag.from.x) * n[0] + (at.y - drag.from.y) * n[1];
  const to = snapped({ x: drag.from.x + n[0] * travel, y: drag.from.y + n[1] * travel }, { from: [drag.from.x, drag.from.y], skip: drag.id });
  const by = (to[0] - drag.from.x) * n[0] + (to[1] - drag.from.y) * n[1];
  const step = n.map((v) => Math.round(v * by * STEPS_PER_MM));
  for (const k of [drag.edge, next]) loop[k].at = loop[k].at.map((v, axis) => v + step[axis]);
  return moved;
}

/** A corner or an edge let go: the loops go to the server by the kind's own command. */
function letGo() {
  const drag = B.drag;
  if (!drag) return;
  B.drag = null;
  const found = outlined(drag.id);
  const before = found?.outline.loops;
  if (!before || !drag.loops || JSON.stringify(drag.loops) === JSON.stringify(before)) {
    queueDraw();
    return;
  }
  const [cmd, args] = found.entry.send(found.piece.el, drag.loops);
  // The counter the edit is about to take: the loops are drawn where they went until the server answers.
  const counter = C.counter + 1;
  B.held = { id: drag.id, loops: drag.loops, counter };
  const answered = () => {
    if (B.held?.counter === counter) B.held = null;
    queueDraw();
  };
  manage(cmd, args, `grips:${drag.id}`, answered);
  queueDraw();
}

// In the plan, before the elements' own handlers: a corner dot or an edge bar taken.
document.addEventListener(
  'pointerdown',
  (event) => {
    // While a dimension is being added a press picks what it measures to, never a handle.
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select' || late.DM.adding) return;
    const grips = event.target.closest?.('#pv-canvas svg g.bound-grips');
    if (!grips) return;
    event.stopPropagation();
    const found = outlined(grips.dataset.grips);
    if (!found?.outline.loops || !canEdit()) return;
    const claim = claimedByOther(found.piece.el.id);
    if (claim) {
      say(`${claim.name} is working on this.`);
      return;
    }
    const handle = event.target.closest('[data-corner],[data-edge]');
    if (!handle) return;
    edit('element.claim', { element: found.piece.el.id });
    B.held = null;
    const at = toModel(event);
    const which = handle.dataset.corner !== undefined ? { corner: Number(handle.dataset.corner) } : { edge: Number(handle.dataset.edge) };
    B.drag = { id: found.piece.el.id, loop: Number(handle.dataset.loop), ...which, from: { x: at.x, y: at.y }, loops: null };
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  if (!B.drag || !$('#pv-canvas svg')) return;
  const before = outlined(B.drag.id)?.outline.loops;
  if (!before) return;
  B.drag.loops = dragged(B.drag, toModel(event), before);
  queueDraw();
});
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', letGo);

/** What a selected element's properties say of its handles, or why it has none, and a refusal. */
function gripsRow(piece) {
  if (piece.el.id !== S.sel || S.tool !== 'select' || !canEdit() || many()) return undefined;
  const found = outlined(piece.el.id);
  if (!found) return undefined;
  const words = found.outline.loops
    ? 'Drag a corner dot to move that corner, or an edge’s bar to move that edge square to itself.'
    : found.outline.why;
  return `<p class="pad small faint" data-bound-grips-help>${esc(words)}</p>${problem(`grips:${piece.el.id}`)}`;
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.layers({ id: 'boundary-grips', order: 91, over: (scale) => gripsSvg(scale) });
register.handleRows({ id: 'boundary-grips', order: 10, rows: (piece) => gripsRow(piece) });
