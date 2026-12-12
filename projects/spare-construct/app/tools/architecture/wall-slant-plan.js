// Tool: a slanted wall in the plan (job 28.32, pieces A253 and A254), and a wall joined with one, as
// the other program draws it (read in its 2027, 12 Dec 2026; construct-standard 02-walls, "Slanted
// wall in plan"): its cut where the open plan's cut plane crosses it, each layer between its outline
// at its base and at its top (the shape's parts give both, `outline` and `top`, and its display its
// whole outline at both, built by the server and by this page's stand-in alike), in its material's
// cut colour; and what of it lies below the cut plane outside that cut, in projection lines: its
// base's far edge and its ends from there to the cut. Nothing above the cut plane is drawn. The cut
// planes come from the server (`/plan-cuts`), the wall's base height from the page's heights
// (core/view3d/heights.js); the page works out only where between its base and its top the cut is,
// a straight line between two outlines the server built, to the millimetre.

import { register } from '../../core/registry.js';
import { C, levelOf, ofOpen, openKey, readInBackground } from '../../core/state.js';
import { placementOf, storedMm } from '../../core/shapes.js';
import { queueDraw } from '../../core/plan.js';
import { elevationMm } from '../../core/view3d/heights.js';

C.planCuts = null; // { key, view } of the open model: every floor plan's cut plane, as the server reads it
C.planCutsEpoch = 0; // goes up when an entry may change a plan's cut plane

/** Every floor plan's cut plane in the open model; null until they have come. */
function planCuts() {
  if (!C.model) return null;
  const key = `${openKey()}/${C.planCutsEpoch}`;
  if (C.planCuts?.key !== key && C.planCutsLoading !== key) {
    readInBackground('plan-cuts', 'planCutsLoading', key, (view) => {
      C.planCuts = { key, view };
      queueDraw();
    });
  }
  return ofOpen(C.planCuts?.key) ? C.planCuts.view : null;
}

/** The open plan's cut plane above the project's zero, mm; null until it is known. */
function cutMm() {
  const cuts = planCuts();
  const plan = cuts?.find((p) => p.view === C.openView) ?? cuts?.find((p) => p.level === levelOf());
  return plan ? storedMm(plan.cut.value) : null;
}

/**
 * The convex hull of `points`, anticlockwise: the outline of a wall's outline swept from its base to
 * the cut. Our own, a handful of points for a drawing: the page holds no geometry library (the
 * held libraries are three.js's alone), and this is the textbook monotone chain.
 */
function hull(points) {
  const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const turn = (o, a, b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const chain = (list) => {
    const out = [];
    for (const p of list) {
      while (out.length >= 2 && turn(out[out.length - 2], out[out.length - 1], p) <= 0) out.pop();
      out.push(p);
    }
    out.pop();
    return out;
  };
  return [...chain(sorted), ...chain([...sorted].reverse())];
}

/** A slanted wall where the open plan cuts it (register.planCuts); undefined for any other shape. */
function slantedCut(piece) {
  const display = piece.shape?.displays?.[0];
  // Its plan pieces where they are apart from its solids (piece A259), else its parts.
  const parts = display?.plan?.length ? display.plan : display?.parts;
  if (!parts?.some((part) => part.top?.length)) return undefined;
  const cut = cutMm();
  const base = elevationMm(piece.el);
  const [low, high] = [piece.shape.bounds.min[2], piece.shape.bounds.max[2]];
  if (cut === null || base === null || high <= low) return undefined;
  const t = Math.min(1, Math.max(0, (cut - base - low) / (high - low)));
  const moved = (from, to) => from.map(([x, y], i) => {
    const [tx, ty] = to[i] ?? [x, y];
    return [Math.round(x + t * (tx - x)), Math.round(y + t * (ty - y))];
  });
  const cutParts = parts.map((part) => (part.top?.length ? { ...part, outline: moved(part.outline, part.top) } : part));
  // The whole wall's outline between its outline at its base and at its top (piece A254: joined,
  // its ends are where its neighbours' faces stand, so not one move), corner for corner.
  const outline = display.top?.length === display.outline.length ? moved(display.outline, display.top) : display.outline;
  let beyond = '';
  if (t > 0) {
    const { x, y } = placementOf(piece.el);
    const swept = hull([...display.outline, ...outline]);
    beyond = `<polygon class="beyond" points="${swept.map(([px, py]) => `${x + px},${y + py}`).join(' ')}"/>`;
  }
  return { parts: cutParts, outline, beyond };
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.planCuts({ id: 'wall-slanted', cut: (piece) => slantedCut(piece) });
register.logs({
  id: 'plan-cuts',
  order: 50,
  entry: (entry) => {
    if (/^(level|view)\.|^edit\.(undo|redo)$/.test(entry.cmd)) C.planCutsEpoch += 1;
  },
});

export { cutMm, hull, slantedCut };
