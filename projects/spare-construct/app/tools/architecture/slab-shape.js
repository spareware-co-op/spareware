// Shared by the floor, ceiling and roof shape tools: a slab's top face shape-edited by the page (job 14.15, piece A121).

import { register } from '../../core/registry.js';
import { C } from '../../core/state.js';
import { nearestMm, placementOf, storedMm } from '../../core/shapes.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, clearProblems, manage, plural, problem } from '../../core/problems.js';
import { queueDraw, toModel } from '../../core/plan.js';
import { snapped } from '../../core/snaps.js';
import { typedMm } from '../../core/placement.js';

// --- A slab's shape edits, written once ---
// A selected floor's, ceiling's or flat roof's palette edits its top face: a point clicked in the
// plan at the height typed (`<kind>.shape.point`), a split line by two clicks (`<kind>.shape.split`),
// a wall clicked as a support (`<kind>.shape.support`), a point's height typed in its row
// (`<kind>.shape.height`), a row removed (`<kind>.shape.remove`), and Reset shape
// (`<kind>.shape.reset`). A point put on an edge splits the edge; a point's height raises or lowers
// the slab there; a height set on a split line raises or lowers both its ends, so an edge is raised
// or lowered. The page checks nothing and works out no geometry: the plan draws the points and
// lines from the slab's record and the creases of its top from its recipe as the server filled it
// (`faces`), 3D draws what was built, the heights and volumes are the server's read-only rows, and a
// refusal (a point off the slab, lines that cross, a pitch and shape edits on one roof) is the
// server's reason under this part. Each tool file (floor-shape.js, ceiling-shape.js, roof-shape.js)
// calls `slabShape` with its own words and registers nothing else of it; the tool's palette asks for
// the part (`late.<kind>TopHtml`), and the plan draws it as a layer over the elements. What a kind
// adds to its part (a floor type's variable layer) it gives as `extraRows`.

const mmPoint = (stored) => [nearestMm(stored[0]), nearestMm(stored[1])];

/**
 * Makes a kind's shape tool: its words, its palette part, its clicks in the plan and its layer.
 * `config`: `name` (`floor`, `ceiling` or `roof`: its command prefix and its page hooks), `isKind`
 * (whether a record is of the kind), `height` (the height typed for a new point), `noun` (what the
 * slab is called in a label, default `name`), `extraRows(e)` (rows a kind adds after the new
 * height, or ''), `order` (where its plan layer is drawn, default 55). Returns `{ html(piece) }`,
 * the part for the kind's palette.
 */
export function slabShape(config) {
  const { name, isKind, height, extraRows = () => '' } = config;
  const noun = config.noun ?? name;
  const topKey = `${name}-top`;
  const act = (what) => `stack${name}top${what}`;
  const cmd = (what) => `${name}.shape.${what}`;

  Object.assign(WORDS, {
    [cmd('point')]: 'put a point on',
    [cmd('height')]: 'set a height on',
    [cmd('edge')]: 'raised or lowered an edge of',
    [cmd('split')]: 'drew a split line on',
    [cmd('support')]: 'picked a support for',
    [cmd('remove')]: 'took a point or line off',
    [cmd('reset')]: 'reset the shape of',
  });
  Object.assign(STEP_WORDS, {
    [cmd('point')]: `a point on a ${noun}`,
    [cmd('height')]: `a height on a ${noun}`,
    [cmd('edge')]: `an edge of a ${noun}`,
    [cmd('split')]: `a split line on a ${noun}`,
    [cmd('support')]: `a support under a ${noun}`,
    [cmd('remove')]: `taking a point or line off a ${noun}`,
    [cmd('reset')]: `resetting a ${noun}’s shape`,
  });

  // The height typed for a new point, and what the plan is waiting for:
  // { element, what: 'point' | 'split' | 'support', tail } or null.
  const tool = { height };
  const PICK = { now: null };
  register.picking({ id: `${name}-shape`, busy: (el) => PICK.now?.element === el.id });

  /** A slab's shape edits as its record holds them: `{ points: [{ id, at, height }], splits: [{ id, from, to }] }`. */
  function topOf(e) {
    const top = e.recipe?.args?.top;
    if (!top) return { points: [], splits: [] };
    return {
      points: (top.points ?? []).map((p) => ({ id: p.id, at: mmPoint(p.at), height: `${storedMm(p.height)} mm` })),
      splits: top.splits ?? [],
    };
  }

  /** The shape part of a selected slab's palette. */
  function html(piece) {
    const { el: e } = piece;
    const editable = canEdit();
    const { points, splits } = topOf(e);
    let out = `<span class="lbl">Shape</span><table class="props" data-${name}-top-part>`;
    const now = points.length ? `${plural(points.length, 'point')}, ${plural(splits.length, 'split line')}` : 'Plain';
    out += prow('Now', `<span class="${points.length ? 'mono' : 'faint'}" data-${name}-top-now>${esc(now)}</span>`);
    for (const p of points) {
      const row = editable
        ? `<input class="inp" data-chg="${act('height')}" data-point="${esc(p.id)}" data-key="${name}-top-height-${esc(p.id)}" value="${esc(p.height)}" aria-label="Height of point ${esc(p.id)}">`
        : `<span class="mono">${esc(p.height)}</span>`;
      const remove = editable ? ` <button class="btn sm" data-act="${act('remove')}" data-point="${esc(p.id)}" data-key="${name}-top-remove-${esc(p.id)}">Remove</button>` : '';
      out += prow(`Point ${esc(p.id)}`, `<span data-${name}-top-row="${esc(p.id)}">${row}${remove}</span>`);
    }
    const heightOf = new Map(points.map((p) => [p.id, p.height]));
    for (const s of splits) {
      // A split line's height is both its ends': shown when they agree, blank (varies) when not.
      const [a, b] = [heightOf.get(s.from), heightOf.get(s.to)];
      const raise = editable
        ? ` <input class="inp" data-chg="${act('line')}" data-split="${esc(s.id)}" data-key="${name}-top-line-${esc(s.id)}" value="${a === b ? esc(a ?? '') : ''}" placeholder="varies" aria-label="Height of line ${esc(s.id)}, both its ends">`
        : '';
      const remove = editable ? ` <button class="btn sm" data-act="${act('remove')}" data-split="${esc(s.id)}" data-key="${name}-top-remove-${esc(s.id)}">Remove</button>` : '';
      out += prow(`Line ${esc(s.id)}`, `<span data-${name}-top-row="${esc(s.id)}">${esc(s.from)} to ${esc(s.to)}${raise}${remove}</span>`);
    }
    // An edge of the outline, or of a hole, raised or lowered: every point on it takes the height typed,
    // and each end of it that has no point gets one. The edges come from the recipe as the server filled it.
    const args = piece.fill?.recipe?.args;
    const rings = Array.isArray(args?.loops) ? args.loops : Array.isArray(args?.outline) ? [args.outline] : [];
    if (editable) {
      for (const ring of rings) {
        ring.forEach((corner, k) => {
          const next = ring[(k + 1) % ring.length];
          const [from, to] = [mmPoint(corner.at), mmPoint(next.at)];
          const where = `${from[0]}, ${from[1]} to ${to[0]}, ${to[1]}`;
          out += prow(`Edge ${esc(corner.id)}`, `<input class="inp" data-chg="${act('edge')}" data-edge="${esc(corner.id)}" data-key="${name}-top-edge-${esc(corner.id)}" placeholder="height" aria-label="Height of edge ${esc(corner.id)}, from ${esc(where)}"> <span class="faint small">${esc(where)}</span>`);
        });
      }
    }
    if (editable) {
      out += prow('New height', `<input class="inp" data-chg="${act('new')}" data-key="${name}-top-height" value="${esc(tool.height)}" aria-label="Height of a new point, from the ${noun}’s top">`);
      out += extraRows(e);
    }
    out += '</table>';
    if (editable) {
      const waiting = PICK.now?.element === e.id ? PICK.now : null;
      const words = { point: 'Click where the point goes.', split: waiting?.tail ? 'Click where the line ends.' : 'Click where the line starts.', support: `Click the wall that holds the ${noun} up.` };
      if (waiting) out += `<p class="pad small muted" data-${name}-pick="${waiting.what}${waiting.tail ? '-end' : ''}">${words[waiting.what]}</p>`;
      const button = (what, label) => `<button class="btn sm" data-act="${act('pick')}" data-what="${what}" data-key="${name}-top-${what}">${waiting?.what === what ? 'Stop' : label}</button>`;
      out += `<div class="pad">${button('point', 'Add point')} ${button('split', 'Add split line')} ${button('support', 'Pick support')}`;
      if (points.length) out += ` <button class="btn sm" data-act="${act('reset')}" data-key="${name}-top-reset">Reset shape</button>`;
      out += '</div>';
    }
    return out + problem(topKey);
  }

  /** Starts or stops waiting for clicks in the plan for the selected slab. */
  function startPick(what) {
    const stopping = PICK.now?.element === S.sel && PICK.now.what === what;
    PICK.now = stopping || !S.sel ? null : { element: S.sel, what, tail: null };
    clearProblems(new RegExp(`^${topKey}$`));
    refreshSide();
    queueDraw();
  }

  ACT[act('pick')] = (button) => startPick(button.dataset.what);
  ACT[act('reset')] = () => {
    if (S.sel) manage(cmd('reset'), { element: S.sel }, topKey);
  };
  ACT[act('remove')] = (button) => {
    if (!S.sel) return;
    const args = button.dataset.point ? { point: button.dataset.point } : { split: button.dataset.split };
    manage(cmd('remove'), { element: S.sel, ...args }, topKey);
  };
  CHG[act('new')] = (input) => {
    tool.height = input.value;
  };
  CHG[act('height')] = (input) => {
    if (S.sel) manage(cmd('height'), { element: S.sel, point: input.dataset.point, height: input.value }, topKey);
  };
  // Let go of the field once its height is sent, so the palette may be drawn again with what the server made.
  CHG[act('line')] = (input) => {
    if (S.sel && input.value.trim() !== '') manage(cmd('height'), { element: S.sel, split: input.dataset.split, height: input.value }, topKey);
    input.blur();
  };
  CHG[act('edge')] = (input) => {
    if (S.sel && input.value.trim() !== '') manage(cmd('edge'), { element: S.sel, edge: input.dataset.edge, height: input.value }, topKey);
    input.blur();
  };

  /** A click in the plan while a point, a split line or a support is awaited. */
  function click(event) {
    const pick = PICK.now;
    const at = toModel(event);
    const point = snapped(at).map(typedMm);
    if (pick.what === 'point') {
      PICK.now = null;
      manage(cmd('point'), { element: pick.element, at: point, height: tool.height }, topKey);
    } else if (pick.what === 'split' && !pick.tail) {
      pick.tail = point;
    } else if (pick.what === 'split') {
      PICK.now = null;
      manage(cmd('split'), { element: pick.element, from: pick.tail, to: point }, topKey);
    } else {
      const wall = event.target.closest?.('g.element[data-id]')?.dataset.id;
      if (!wall || wall === pick.element) return;
      PICK.now = null;
      manage(cmd('support'), { element: pick.element, wall }, topKey);
    }
    refreshSide();
    queueDraw();
  }

  // Before the plan's own handlers, as the floor tool's slope arrow clicks are.
  document.addEventListener(
    'pointerdown',
    (event) => {
      if (!PICK.now || event.button !== 0 || S.screen !== 'plan' || !event.target.closest?.('#pv-canvas svg')) return;
      if (S.sel !== PICK.now.element || !canEdit()) return;
      event.stopPropagation();
      click(event);
    },
    true,
  );
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && PICK.now) {
      event.preventDefault(); // this Esc ends the pick alone: the element stays chosen
      PICK.now = null;
      refreshSide();
      queueDraw();
    }
  });

  /**
   * A slab's shape edits in the plan: the creases of its top face (each triangle's edges, from its
   * recipe as the server filled it), each split line, and each point with its height.
   */
  function inPlan(piece, scale) {
    const { points, splits } = topOf(piece.el);
    if (!points.length) return '';
    const { x, y } = placementOf(piece.el);
    const faces = piece.fill?.recipe?.args?.faces;
    const mm = (p) => [x + nearestMm(p[0]), y + nearestMm(p[1])];
    let svg = `<g class="slab-top ${name}-top" data-${name}-top="${esc(piece.el.id)}">`;
    const seen = new Set();
    for (const face of Array.isArray(faces) ? faces : []) {
      face.forEach((a, k) => {
        const b = face[(k + 1) % 3];
        const key = [a, b].map((p) => `${p[0]},${p[1]}`).sort().join('|');
        if (seen.has(key)) return;
        seen.add(key);
        const [p, q] = [mm(a), mm(b)];
        svg += `<line class="slab-top-crease ${name}-top-crease" x1="${p[0]}" y1="${p[1]}" x2="${q[0]}" y2="${q[1]}"/>`;
      });
    }
    const where = new Map(points.map((p) => [p.id, [x + p.at[0], y + p.at[1]]]));
    for (const s of splits) {
      const [p, q] = [where.get(s.from), where.get(s.to)];
      if (p && q) svg += `<line class="slab-top-split ${name}-top-split" data-${name}-top-split="${esc(s.id)}" x1="${p[0]}" y1="${p[1]}" x2="${q[0]}" y2="${q[1]}"/>`;
    }
    for (const p of points) {
      const [px, py] = where.get(p.id);
      svg += `<g data-${name}-top-point="${esc(p.id)}"><circle cx="${px}" cy="${py}" r="60"/>${TX(px, py - 120, scale, p.height, 'tf', 220)}</g>`;
    }
    return `${svg}</g>`;
  }

  /** Every shape-edited slab of the kind in the open model, in the plan, over the elements. */
  function layer(scale) {
    let svg = '';
    for (const piece of C.elements.values()) {
      if (isKind(piece.el) && piece.el.recipe?.args?.top) svg += inPlan(piece, scale);
    }
    return svg;
  }

  register.layers({ id: `${name}-shape`, order: config.order ?? 55, over: (scale) => layer(scale) });
  return { html };
}
