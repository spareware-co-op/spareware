// Tool: Wall Joins (plan job 28.36, piece A215; construct-standard 02-walls, "Wall joins (the tool)").
// On the Modify tab's Geometry panel. In a plan, a square marks the joint under the pointer: a point
// where walls' ends meet (a corner, or more walls at one point) or where a wall's end meets another
// wall along its length (a T). A click picks it, and its panel changes it, each change one edit and
// one undo step, which the plan redraws as the server builds it:
//
// - Previous and Next: which wall of a corner of two runs through (`wall.join` with `first`, the
//   kind kept). A mitre has no wall that runs through, so there they are greyed.
// - Butt, Mitre, Square off: the corner's kind (`wall.join` with `kind`). A T and a cross have no
//   kind to choose (the server's joins make a T by its layers' priorities).
// - Allow join, Disallow join: joins allowed or not at the ends of every wall at the joint, all in
//   one edit (`wall.join.end` with `joint`).
// - Display: the view's setting, Clean join, Don't clean join (`wall.join` with `display`), at a
//   corner or a T of two walls; a joint not cleaned draws both walls whole along each other.
//
// What the panel shows is the walls' own records (each joint's choice is kept by the wall of the
// lower ID) and, for which wall runs through, the server's filling (`joins.through`), so a corner
// with no choice shows the wall the server runs through. Nothing about the joint is worked out here
// beyond where it is.
//
// Not here yet (to confirm against the other program, STATUS.md): the order of three or more walls
// at one point, Tab for alternates, Ctrl to add joints and Shift to take them away.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { ARC, LAYERED } from '../../core/shapes.js';
import { hint, queueDraw, toModel } from '../../core/plan.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { endsOf } from './wall-grips.js';

const TOOL = 'wall-joins';
/** Where a refusal of the tool's edits shows, in its panel. */
const WHERE = 'wall-joins';
/** How near the pointer a joint is picked, in millimetres at the plan's first scale. */
const REACH = 300;
/** How far apart two points are and still one point, in millimetres (the model's tolerance). */
const SAME = 0.01;
/** A stacked wall's op (as wall-grips.js names it). */
const STACKED = 'wall.stacked';

TOOLNAME[TOOL] = 'Wall Joins';

/** The walls a joint is made of: layered, stacked and curved walls. */
const isWall = (piece) => [LAYERED, STACKED, ARC].includes(piece?.el.recipe?.op);

const near = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) <= SAME;

/** Whether `p` lies on the segment `a`-`b` away from its ends. */
function inside(p, a, b) {
  const run = [b[0] - a[0], b[1] - a[1]];
  const span = run[0] * run[0] + run[1] * run[1];
  if (!span) return false;
  const t = ((p[0] - a[0]) * run[0] + (p[1] - a[1]) * run[1]) / span;
  const off = Math.abs((p[0] - a[0]) * run[1] - (p[1] - a[1]) * run[0]) / Math.sqrt(span);
  const along = t * Math.sqrt(span);
  return off <= SAME && along > SAME && along < Math.sqrt(span) - SAME;
}

/**
 * Every joint of the open plan's walls, from their records: each point where two or more walls'
 * ends meet (`ends`, each wall's ID and end there), and each wall end that lies along another wall
 * (`ends` that one end, `along` the wall it meets).
 */
function joints() {
  const walls = [...C.elements.values()].filter(isWall);
  const found = [];
  for (const piece of walls) {
    for (const [k, end] of (endsOf(piece.el) ?? []).entries()) {
      const at = end.mm;
      const here = { id: piece.el.id, at: k ? 'end' : 'start' };
      const same = found.find((joint) => !joint.along && near(joint.at, at));
      if (same) {
        same.ends.push(here);
        continue;
      }
      found.push({ at, ends: [here] });
    }
  }
  const out = [];
  for (const joint of found) {
    if (joint.ends.length > 1) {
      out.push(joint);
      continue;
    }
    const [{ id }] = joint.ends;
    const host = walls.find((piece) => {
      if (piece.el.id === id || piece.el.recipe.op === ARC) return false;
      const ends = endsOf(piece.el);
      return ends && inside(joint.at, ends[0].mm, ends[1].mm);
    });
    if (host) out.push({ ...joint, along: host.el.id });
  }
  return out;
}

/** The joint nearest `at` (model millimetres) within reach, or null. */
function jointAt(at) {
  const reach = REACH * (AS[S.scale] || 1);
  let best = null;
  for (const joint of joints()) {
    const d = Math.hypot(joint.at[0] - at.x, joint.at[1] - at.y);
    if (d <= reach && (!best || d < best.d)) best = { d, joint };
  }
  return best?.joint ?? null;
}

/** The walls of a joint, by ID: each wall whose end is there, then the wall a T's end meets. */
const wallsOf = (joint) => [...joint.ends.map((end) => end.id), ...(joint.along ? [joint.along] : [])];

/** The picked joint, held in `S.pend` (which the core clears when the tool changes). */
const picked = () => (S.tool === TOOL ? (S.pend?.wallJoint ?? null) : null);
/** The joint under the pointer, for its square. */
let hover = null;

/** A record's own join choices, as its recipe keeps them. */
const joiningOf = (id) => C.elements.get(id)?.el.recipe?.args?.joining ?? {};

/** The two walls of a joint of two, the keeper (the lower ID, as the server keeps it) first. */
function pair(joint) {
  const walls = wallsOf(joint);
  if (walls.length !== 2) return null;
  return walls[0] <= walls[1] ? walls : [walls[1], walls[0]];
}

/** What a joint of two holds now: its kind, the wall that runs through, its display. */
function stateOf(joint) {
  const two = pair(joint);
  if (!two) return null;
  const [keeper, other] = two;
  const kept = joiningOf(keeper);
  const kind = joint.along ? null : (kept.with?.[other]?.kind ?? 'butt');
  const through = C.elements.get(keeper)?.fill?.recipe?.args?.joins?.through?.[other] ?? null;
  return { keeper, other, kind, through, display: kept.display?.[other] ?? 'view' };
}

/** Whether joins are allowed at every end of the joint, as each wall's record keeps it. */
const allowed = (joint) => joint.ends.every((end) => !(joiningOf(end.id).disallow ?? []).includes(end.at));

function place(at, event) {
  if (!canEdit()) return;
  const joint = jointAt(event ? toModel(event) : at);
  if (!joint) {
    say('Click where walls meet: a corner, or a wall’s end against another wall.');
    return;
  }
  S.pend = { wallJoint: joint };
  hover = null;
  refreshSide();
  queueDraw();
  $('#hint').innerHTML = hint();
}

// The square follows the pointer over the plan while the tool is on.
document.addEventListener('pointermove', (event) => {
  if (S.tool !== TOOL || S.screen !== 'plan' || !event.target.closest?.('#pv-canvas svg')) return;
  const joint = jointAt(toModel(event));
  if ((joint?.at ?? null)?.join() === (hover?.at ?? null)?.join()) return;
  hover = joint;
  queueDraw();
});

/** The squares: the joint under the pointer, and the picked one. */
function squares(scale) {
  if (S.tool !== TOOL) return '';
  const half = 180 * scale;
  const square = (joint, what) =>
    joint
      ? `<rect class="ln ap ${what === 'picked' ? 'pf' : 'dsh'}" data-wall-joint="${what}" data-at="${joint.at.map(n0).join(',')}" x="${n0(joint.at[0] - half)}" y="${n0(joint.at[1] - half)}" width="${n0(half * 2)}" height="${n0(half * 2)}" fill="none"/>`
      : '';
  return square(picked(), 'picked') + (hover && hover.at.join() !== picked()?.at.join() ? square(hover, 'hover') : '');
}

/** Sends `wall.join` for the picked joint of two, with `args` added. */
function sendJoin(args) {
  const joint = picked();
  const state = joint && stateOf(joint);
  if (!state) return;
  manage('wall.join', { element: state.keeper, with: state.other, ...args }, WHERE);
}

ACT.walljoinkind = (button) => {
  const state = picked() && stateOf(picked());
  if (!state?.kind) return;
  const kind = button.dataset.a;
  sendJoin(kind === 'mitre' ? { kind } : { kind, first: state.through ?? state.keeper });
};

// Previous and Next: at a corner of two walls, the other wall runs through.
ACT.walljoinorder = () => {
  const state = picked() && stateOf(picked());
  if (!state?.kind || state.kind === 'mitre') return;
  const now = state.through ?? state.keeper;
  sendJoin({ kind: state.kind, first: now === state.keeper ? state.other : state.keeper });
};

ACT.walljoinallow = (button) => {
  const joint = picked();
  if (!joint) return;
  const ends = joint.ends.map((end) => ({ element: end.id, at: end.at }));
  manage('wall.join.end', { joint: ends, allow: button.dataset.a === 'allow' }, WHERE);
};

CHG.walljoindisplay = (control) => sendJoin({ display: control.value });

/** A button of the panel, pressed or greyed as given. */
const button = (act, a, words, { pressed = false, disabled = false } = {}) =>
  `<button class="btn sm${pressed ? ' on' : ''}" data-act="${act}" data-a="${a}" data-key="wall-joins-${a}" aria-pressed="${pressed}"${disabled ? ' disabled' : ''}>${esc(words)}</button>`;

/** Its panel: the joint's walls, its order and kind, whether it joins, how it is drawn. */
function jointPanel() {
  if (S.tool !== TOOL || !canEdit()) return undefined;
  const joint = picked();
  const head = typeSel('wall', 'Modify', '<b>Wall Joins</b>');
  if (!joint) {
    return `${head}<table class="props" data-wall-joins><tr><td class="faint">Click a joint in the plan: where walls meet.</td></tr></table>`;
  }
  const names = wallsOf(joint).map((id) => esc(C.elements.get(id)?.el.name ?? id)).join(', ');
  const state = stateOf(joint);
  const kind = state?.kind ?? null;
  const ordered = Boolean(kind) && kind !== 'mitre';
  let rows = prow('Walls', `<span data-wall-joins-walls="${esc(wallsOf(joint).join(','))}">${names}</span>`);
  rows += prow(
    'Order',
    button('walljoinorder', 'previous', 'Previous', { disabled: !ordered }) + ' ' + button('walljoinorder', 'next', 'Next', { disabled: !ordered }) +
      (state?.through ? ` <span class="faint" data-wall-joins-through="${esc(state.through)}">${esc(C.elements.get(state.through)?.el.name ?? state.through)} runs through</span>` : ''),
  );
  rows += prow(
    'Kind',
    ['butt', 'mitre', 'square-off']
      .map((k) => button('walljoinkind', k, { butt: 'Butt', mitre: 'Mitre', 'square-off': 'Square off' }[k], { pressed: kind === k, disabled: !kind }))
      .join(' '),
  );
  const joins = allowed(joint);
  rows += prow('Joins', button('walljoinallow', 'allow', 'Allow join', { pressed: joins }) + ' ' + button('walljoinallow', 'disallow', 'Disallow join', { pressed: !joins }));
  const shown = state?.display ?? 'view';
  rows += prow(
    'Display',
    `<select class="inp" data-chg="walljoindisplay" data-key="wall-joins-display" aria-label="Display"${state ? '' : ' disabled'}>${[
      ['view', 'Use view setting'],
      ['clean', 'Clean join'],
      ['dont-clean', 'Don’t clean join'],
    ]
      .map(([value, words]) => `<option value="${value}"${shown === value ? ' selected' : ''}>${words}</option>`)
      .join('')}</select>`,
  );
  const note = state ? '' : '<div class="pad faint" data-wall-joins-note>Three or more walls at one point: only Allow join and Disallow join here yet.</div>';
  return `${head}<table class="props" data-wall-joins="${joint.at.map(n0).join(',')}">${rows}</table>${note}${problem(WHERE)}`;
}

/** The tool's button, in the Modify tab's Geometry panel, which it brings before the Modify panel. */
function geometryRibbon(config) {
  const tab = config.tabs?.find((one) => one.id === 'mod');
  if (!tab) return;
  let panel = tab.panels.find((one) => one.label === 'Geometry');
  if (!panel) {
    panel = { label: 'Geometry', items: [] };
    const at = tab.panels.findIndex((one) => one.label === 'Modify');
    tab.panels.splice(at < 0 ? tab.panels.length : at, 0, panel);
  }
  panel.items.push({
    label: 'Wall Joins',
    icon: 'wall',
    act: 'dtool',
    a: `architecture:${TOOL}`,
    tip: 'Change how walls meet at a joint: which runs through, butt, mitre or square off, joined or not, cleaned or not.',
    pressed: S.tool === TOOL,
    disabled: !canEdit(),
  });
}

register.tools({ id: TOOL, discipline: 'architecture', order: 210, place, commands: ['wall.join', 'wall.join.end'] });
register.ribbons({ id: TOOL, order: 1170, ribbon: geometryRibbon });
register.palettes({ id: TOOL, order: 270, palette: jointPanel });
register.layers({ id: TOOL, order: 92, over: (scale) => squares(scale) });
register.hints({
  id: TOOL,
  order: 290,
  hint: () => (S.tool === TOOL ? '<b>Wall Joins:</b> click where walls meet to change their joint; Esc to stop.' : undefined),
});
