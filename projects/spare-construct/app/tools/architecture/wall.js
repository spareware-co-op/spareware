// Tool: the wall tool.

import { provide } from '../../core/late.js';
import { register } from '../../core/registry.js';
import { C, api, levelOf, modelUrl, ofOpen, openKey, readInBackground, say } from '../../core/state.js';
import { ARC, LAYERED, STEPS_PER_MM, arcOf, around, lineOf, onArc, storedMm } from '../../core/shapes.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, capital, manage, newId, problem } from '../../core/problems.js';
import { hint, queueDraw, snap } from '../../core/plan.js';
import { modelLevels } from '../project/levels.js';

// --- The wall tool ---
// A wall is drawn as a line between two clicked points, of the wall type chosen in the properties
// palette, its base on the plan's level and its top on the level chosen there or a height typed
// there: one `wall.draw` edit (construct-model's FORMAT.md, "Walls"). The wall types, their layers
// and the colours their materials are drawn in come from the server; where a model has no wall
// types, the page sends the server's default ones through the log (`wall.type.create`). A refusal
// is the server's reason, under the tool's options.
//
// A curved wall (piece A102) is the same tool with its Shape set to an arc: round a centre (click
// the centre, the start, then the end; it turns the short way round) or through three points
// (click the start, the end, then a point on the arc). The same `wall.draw` edit, with `centre`
// and `turn` or `through`; the server works out the circle and rounds every point.
//
// The options while drawing (piece A243, construct-standard 02-walls.md part B), each set before
// the first click and held from one wall to the next: the base offset from the plan's level, the top
// offset from the top level, the location line the picked points are on, Chain (on at first: each
// wall's end starts the next, so a chain's walls meet, and join, at their corners; Esc ends the
// chain and keeps the tool, a second Esc ends the tool) and Join Status (Allow, or Disallow: joins
// not allowed at either end of each wall drawn). After the first click the top, the height, the
// offsets and the location line are greyed until the chain ends, as the other program greys them.

C.wallTypes = null; // { key, view } of the open model
C.wallTool = {
  type: null,
  top: undefined, // a level's ID, '' for a height, undefined for the level above
  height: '3000 mm',
  shape: 'line',
  points: [],
  offset: '0 mm', // the base offset from the plan's level
  topOffset: '0 mm', // the top offset from the top level
  line: 'wall-centre', // the location line the picked points are on
  chain: true,
  joins: 'allow',
};

// The location lines, as construct-walls names them, in the other program's order.
const LOCATION_LINES = [
  ['wall-centre', 'Wall centreline'],
  ['core-centre', 'Core centreline'],
  ['exterior-finish-face', 'Finish face: exterior'],
  ['interior-finish-face', 'Finish face: interior'],
  ['exterior-core-face', 'Core face: exterior'],
  ['interior-core-face', 'Core face: interior'],
];

// The wall tool's shapes: how many points each takes, and what each click is.
const WALL_SHAPES = [
  ['line', 'Straight', ['start', 'end']],
  ['centre', 'Arc round a centre', ['centre', 'start', 'end']],
  ['three', 'Arc through three points', ['start', 'end', 'point on the arc']],
];
const shapeOf = () => WALL_SHAPES.find(([key]) => key === C.wallTool.shape) ?? WALL_SHAPES[0];
C.madeDefaults = null; // the model the default wall types were sent for

/** The open model's wall types, materials and defaults; null until they have come. */
function wallTypes() {
  if (!C.model) return null;
  const key = `${openKey()}/${C.paramsEpoch}`;
  if (C.wallTypes?.key !== key && C.wallTypesLoading !== key) {
    readInBackground('wall-types', 'wallTypesLoading', key, (view) => {
      C.wallTypes = { key, view };
      refreshSide();
      queueDraw();
    });
  }
  return ofOpen(C.wallTypes?.key) ? C.wallTypes.view : null;
}

/** A material's colour where a view cuts it (`cut`) or seen beyond (`surface`); null for a material not listed. */
function colourOf(material, which) {
  const found = wallTypes()?.materials.find((m) => m.id === material);
  return found ? found[which] : null;
}

const materialName = (view, id) => view.materials.find((m) => m.id === id)?.name ?? id;

function chosenWallType(view) {
  return view.types.find((t) => t.id === C.wallTool.type) ?? view.types[0] ?? null;
}

/** The top the tool draws to: a level's ID, or '' for a height. By default the level above the plan's. */
function wallTop(levels) {
  const here = levelOf();
  const others = (levels || []).filter((level) => level.id !== here);
  const chosen = C.wallTool.top;
  if (chosen === '' || others.some((level) => level.id === chosen)) return chosen;
  const at = (levels || []).findIndex((level) => level.id === here);
  return (at >= 0 && levels[at + 1]?.id) || '';
}

/** Sends the server's default wall types, once for a model, where it has none. */
function makeDefaultWalls(view) {
  if (!canEdit() || C.madeDefaults === C.model.id) return;
  C.madeDefaults = C.model.id;
  for (const args of view.defaults) manage('wall.type.create', args, 'wall-draw');
}

function wallToolHtml() {
  let html = typeSel('wall', 'Wall', '<b>New wall</b>');
  const view = wallTypes();
  if (!view) return `${html}<p class="pad small faint">Loading the wall types.</p>`;
  if (!view.types.length) {
    queueMicrotask(() => makeDefaultWalls(view));
    return `${html}<p class="pad small faint" data-wall-tool="making">This model has no wall types yet, so the default ones are being made.</p>${problem('wall-draw')}`;
  }
  const chosen = chosenWallType(view);
  const levels = modelLevels() || [];
  const here = levelOf();
  const top = wallTop(levels);
  const types = view.types.map((t) => `<option value="${esc(t.id)}"${t.id === chosen.id ? ' selected' : ''}>${esc(t.name)}</option>`);
  const tops = levels
    .filter((level) => level.id !== here)
    .map((level) => `<option value="${esc(level.id)}"${level.id === top ? ' selected' : ''}>${esc(level.name)}</option>`);
  tops.push(`<option value=""${top === '' ? ' selected' : ''}>A height</option>`);
  const base = levels.find((level) => level.id === here)?.name ?? here;
  html += '<table class="props">';
  const shapes = WALL_SHAPES.map(([key, label]) => `<option value="${key}"${key === shapeOf()[0] ? ' selected' : ''}>${label}</option>`);
  html += prow('Shape', `<select class="inp" data-chg="stackwallshape" data-key="wall-shape" aria-label="Shape of the wall">${shapes.join('')}</select>`);
  html += prow('Type', `<select class="inp" data-chg="stackwalltype" data-key="wall-type" aria-label="Wall type">${types.join('')}</select>`);
  html += prow('Thickness', esc(chosen.thickness));
  html += prow('Base', esc(base));
  // Greyed from the first click until the chain ends.
  const busy = S.pend ? ' disabled' : '';
  html += prow('Base offset', `<input class="inp" data-chg="stackwalloffset" data-key="wall-offset" value="${esc(C.wallTool.offset)}" aria-label="Base offset"${busy}>`);
  html += prow('Top', `<select class="inp" data-chg="stackwalltop" data-key="wall-top" aria-label="Top of the wall"${busy}>${tops.join('')}</select>`);
  if (top === '') {
    html += prow('Height', `<input class="inp" data-chg="stackwallheight" data-key="wall-height" value="${esc(C.wallTool.height)}" aria-label="Height of the wall"${busy}>`);
  } else {
    html += prow('Top offset', `<input class="inp" data-chg="stackwalltopoffset" data-key="wall-top-offset" value="${esc(C.wallTool.topOffset)}" aria-label="Top offset"${busy}>`);
  }
  const lines = LOCATION_LINES.map(([key, label]) => `<option value="${key}"${key === C.wallTool.line ? ' selected' : ''}>${label}</option>`);
  html += prow('Location line', `<select class="inp" data-chg="stackwallline" data-key="wall-line" aria-label="Location line"${busy}>${lines.join('')}</select>`);
  if (shapeOf()[0] === 'line') {
    html += prow('Chain', `<input type="checkbox" data-chg="stackwallchain" data-key="wall-chain" aria-label="Chain"${C.wallTool.chain ? ' checked' : ''}>`);
  }
  // Offset from the picked points and the corner Radius: greyed until the other program's reading
  // of them is in (construct-standard 02-walls.md part B), so nothing here guesses their sides.
  html += prow('Offset', '<input class="inp" data-key="wall-pick-offset" value="0 mm" aria-label="Offset from the picked points" disabled>');
  html += prow('Radius', '<input type="checkbox" data-key="wall-radius" aria-label="Radius" disabled> <input class="inp" data-key="wall-radius-value" value="1000 mm" aria-label="Corner radius" disabled>');
  const joins = [['allow', 'Allow'], ['disallow', 'Disallow']].map(([key, label]) => `<option value="${key}"${key === C.wallTool.joins ? ' selected' : ''}>${label}</option>`);
  html += prow('Join status', `<select class="inp" data-chg="stackwalljoins" data-key="wall-joins" aria-label="Join status">${joins.join('')}</select>`);
  html += '</table>';
  html += `<p class="pad small faint" data-wall-tool="not-yet">Offset and Radius are not built yet: they wait for the other program's reading of which side each goes.</p>`;
  html += `<span class="lbl">Layers, exterior first</span><table class="props" data-layers="${esc(chosen.id)}">`;
  for (const layer of chosen.assembly.layers) {
    const wraps = layer.wraps ? ' · wraps' : '';
    html += prow(esc(capital(layer.function)), `${esc(layer.thickness)} · ${esc(materialName(view, layer.material))}${wraps}`);
  }
  html += '</table>';
  const wrap = chosen.assembly.wrap ?? { ends: 'none', inserts: 'none' };
  html += `<span class="lbl">Wrapping of the type</span><table class="props" data-type-wrap="${esc(chosen.id)}">`;
  html += prow('At ends', wrapSelect('stacktypewrap', 'ends', WRAP_ENDS, wrap.ends, ''));
  html += prow('At inserts', wrapSelect('stacktypewrap', 'inserts', WRAP_INSERTS, wrap.inserts, ''));
  html += '</table>';
  const told = {
    line: 'Pick two points in the plan. Walking from the first to the second, the exterior is on the right. Hold Shift on the second for any angle.',
    centre: 'Pick the centre, then the start, then the end: the wall runs the short way round. Walking from the start to the end, the exterior is on the right.',
    three: 'Pick the start, then the end, then a point the arc passes through. Walking from the start to the end, the exterior is on the right.',
  };
  html += `<p class="pad small muted">${told[shapeOf()[0]]}</p>`;
  return html + problem('wall-draw');
}

// --- A layered wall's joins and wrapping (job 6.1) ---
// The server works every joint out (`filled`'s `joins`: the walls joined and why the others are
// not); this palette shows what it says and sends a person's choices: how each joint is made and
// which wall runs through (`wall.join`; a joint's choice is kept by the wall of the lower ID),
// whether joins are allowed at each end (`wall.join.end`), and the wall's own wrapping over its
// type's (`wall.wrap`). The type's wrapping is in the wall tool (`wall.type.wrap`). A refusal is
// the server's reason, under the rows. Nothing is worked out here.

const JOIN_KINDS = [
  ['mitre', 'Mitre'],
  ['butt', 'Butt'],
  ['square-off', 'Square off'],
];
const WRAP_ENDS = [
  ['none', 'None'],
  ['exterior', 'Exterior'],
  ['interior', 'Interior'],
];
const WRAP_INSERTS = [...WRAP_ENDS, ['both', 'Both']];
/** The wall that keeps the choice of the joint of walls `a` and `b`: the one of the lower ID. */
const keeperOf = (a, b) => (a <= b ? a : b);

/** The choice kept for the joint of walls `a` and `b` (`{kind, first}`), or null for none. */
function jointChoice(a, b) {
  const keeper = keeperOf(a, b);
  const other = keeper === a ? b : a;
  return C.elements.get(keeper)?.el.recipe?.args?.joining?.with?.[other] ?? null;
}

/** A select of wrapping choices for `which` (`ends` or `inserts`), `current` chosen. */
function wrapSelect(chg, which, choices, current, extra) {
  const off = canEdit() ? '' : ' disabled';
  const options = choices
    .map(([key, label]) => `<option value="${key}"${key === current ? ' selected' : ''}>${label}</option>`)
    .join('');
  return `<select class="inp" data-chg="${chg}" data-wrap="${which}"${off} aria-label="Wrapping at ${which}">${extra}${options}</select>`;
}

function wallJoinsHtml(piece) {
  const e = piece.el;
  const joins = piece.fill?.recipe?.args?.joins ?? {};
  const own = e.recipe.args.joining ?? {};
  const off = canEdit() ? '' : ' disabled';
  let html = `<span class="lbl">Joins</span><table class="props" data-joins="${esc(e.id)}">`;
  for (const other of joins.with ?? []) {
    const choice = jointChoice(e.id, other);
    const kind = choice?.kind ?? 'mitre';
    const first = choice?.first ?? '';
    const name = C.elements.get(other)?.el.name ?? other;
    const options = JOIN_KINDS.map(([key, label]) => `<option value="${key}"${key === kind ? ' selected' : ''}>${label}</option>`).join('');
    const through = first ? ` <span class="small faint" data-through="${esc(first)}">${esc(C.elements.get(first)?.el.name ?? first)} runs through</span>` : '';
    html += prow(
      `With ${esc(name)}`,
      `<select class="inp" data-chg="stackjoint" data-joint="${esc(other)}" data-kind="${esc(kind)}" data-first="${esc(first)}"${off} aria-label="The joint with ${esc(name)}">${options}</select>${through} <button class="btn sm" data-act="stackjointswitch" data-joint="${esc(other)}"${off}>Switch order</button>`,
    );
  }
  if (!(joins.with ?? []).length) html += prow('Joined with', 'No wall');
  for (const [end, label] of [['start', 'At its start'], ['end', 'At its end']]) {
    const allowed = !(own.disallow ?? []).includes(end);
    html += prow(
      label,
      `<select class="inp" data-chg="stackjoinend" data-end="${end}" data-allowed="${allowed}"${off} aria-label="Joins ${label.toLowerCase()}"><option value="yes"${allowed ? ' selected' : ''}>Joins allowed</option><option value="no"${allowed ? '' : ' selected'}>Joins not allowed</option></select>`,
    );
  }
  html += '</table>';
  for (const why of joins.unjoined ?? []) html += `<p class="pad small faint" data-unjoined>${esc(why)}</p>`;
  html += problem(`joins:${e.id}`);
  const wrapping = e.recipe.args.wrapping ?? {};
  const byType = '<option value="type">By its type</option>';
  html += `<span class="lbl">Wrapping of this wall</span><table class="props" data-wall-wrap="${esc(e.id)}">`;
  html += prow('At ends', wrapSelect('stackwallwrap', 'ends', WRAP_ENDS, wrapping.ends ?? 'type', byType));
  html += prow('At inserts', wrapSelect('stackwallwrap', 'inserts', WRAP_INSERTS, wrapping.inserts ?? 'type', byType));
  html += '</table>';
  return html + problem(`wrap:${e.id}`);
}

CHG.stackjoint = (select) => {
  if (!S.sel) return;
  const kind = select.value;
  const args = { element: S.sel, with: select.dataset.joint, kind };
  // A butt or a square-off keeps the wall that runs through, this one if none was chosen.
  if (kind !== 'mitre') args.first = select.dataset.first || S.sel;
  manage('wall.join', args, `joins:${S.sel}`);
};
ACT.stackjointswitch = (button) => {
  if (!S.sel) return;
  const other = button.dataset.joint;
  const choice = jointChoice(S.sel, other);
  const kind = choice && choice.kind !== 'mitre' ? choice.kind : 'butt';
  // With no choice kept, the wall of the lower ID runs through first.
  const now = choice?.first ?? keeperOf(S.sel, other);
  manage('wall.join', { element: S.sel, with: other, kind, first: now === S.sel ? other : S.sel }, `joins:${S.sel}`);
};
CHG.stackjoinend = (select) => {
  if (S.sel) manage('wall.join.end', { element: S.sel, at: select.dataset.end, allow: select.value === 'yes' }, `joins:${S.sel}`);
};
CHG.stackwallwrap = (select) => {
  if (S.sel) manage('wall.wrap', { element: S.sel, [select.dataset.wrap]: select.value }, `wrap:${S.sel}`);
};
CHG.stacktypewrap = (select) => {
  const view = wallTypes();
  const chosen = view && chosenWallType(view);
  if (chosen) manage('wall.type.wrap', { type: chosen.id, [select.dataset.wrap]: select.value }, 'wall-draw');
};

CHG.stackwalltype = (select) => {
  C.wallTool.type = select.value;
  refreshSide();
};
CHG.stackwalltop = (select) => {
  C.wallTool.top = select.value;
  refreshSide();
};
CHG.stackwallheight = (input) => {
  C.wallTool.height = input.value;
};
// A typed offset is taken and the field let go of, so the palette can redraw (it does not while a
// field of it is being typed in), as a parameter's field does.
CHG.stackwalloffset = (input) => {
  C.wallTool.offset = input.value;
  input.blur();
};
CHG.stackwalltopoffset = (input) => {
  C.wallTool.topOffset = input.value;
  input.blur();
};
CHG.stackwallline = (select) => {
  C.wallTool.line = select.value;
};
CHG.stackwallchain = (box) => {
  C.wallTool.chain = box.checked;
};
CHG.stackwalljoins = (select) => {
  C.wallTool.joins = select.value;
};
CHG.stackwallshape = (select) => {
  C.wallTool.shape = select.value;
  C.wallTool.points = [];
  S.pend = null;
  $('#hint').innerHTML = hint();
  refreshSide();
};

/** The open model's wall types, read now if they have not come yet; null if the model was left before they came. */
async function wallTypesNow() {
  const view = wallTypes();
  if (view) return view;
  const open = openKey();
  const fresh = await api(`${modelUrl(C.model.id)}/wall-types`);
  if (openKey() !== open) return null; // what was open when they were asked was left, even if opened again since: neither kept nor drawn with
  C.wallTypes = { key: `${open}/${C.paramsEpoch}`, view: fresh };
  return fresh;
}

/**
 * The wall tool's second point draws the wall: straight along x or y, whichever the second point
 * is further along, as the plan draws walls, of the chosen type, from the plan's level to the
 * chosen top. What the server makes of it, or its reason for refusing, comes back through the log.
 */
async function placeWall(at, anyAngle = false) {
  const point = [snap(at.x), snap(at.y)];
  // A tool whose first point was let go of (Esc) starts again.
  if (!S.pend) C.wallTool.points = [];
  const [shape, , clicks] = shapeOf();
  if (!S.pend || C.wallTool.points.length + 1 < clicks.length) {
    if (!S.pend) S.pend = point;
    C.wallTool.points.push(point);
    $('#hint').innerHTML = hint();
    // From the first click the top, the offsets and the location line are greyed. A click in the
    // plan does not take the focus, so a palette field still holding it (a tick box just ticked) is
    // let go of first: the palette does not redraw round a field in use.
    if (document.activeElement?.closest?.('#pv-side')) document.activeElement.blur();
    refreshSide();
    return;
  }
  const points = [...C.wallTool.points, point];
  C.wallTool.points = [];
  const [ax, ay] = S.pend;
  S.pend = null;
  const mm = ([x, y]) => [`${x} mm`, `${y} mm`];
  const curve = {};
  let start = [ax, ay];
  let end;
  if (shape === 'centre') {
    // Round the centre from the start to the end's direction, the short way round.
    const [centre, from, to] = points;
    start = from;
    end = to;
    const cross = (from[0] - centre[0]) * (to[1] - centre[1]) - (from[1] - centre[1]) * (to[0] - centre[0]);
    curve.centre = mm(centre);
    curve.turn = cross >= 0 ? 'left' : 'right';
  } else if (shape === 'three') {
    [start, end] = points;
    curve.through = mm(points[2]);
  } else {
    // A wall runs along x or y, whichever is nearer the pointer; with Shift held, to the point itself, at any angle.
    const along = Math.abs(point[0] - ax) >= Math.abs(point[1] - ay);
    end = anyAngle ? point : along ? [point[0], ay] : [ax, point[1]];
  }
  const level = levelOf();
  let view;
  try {
    view = await wallTypesNow();
  } catch (error) {
    say(error.message);
    return;
  }
  if (!view) return; // the model was left while its types came: nothing is drawn in the one open now
  const args = { element: newId('W'), start: mm(start), end: mm(end), level, ...curve };
  const type = chosenWallType(view);
  if (type) args.type = type.id;
  const top = wallTop(modelLevels());
  // Each option is sent only when it is not the default, so a wall drawn with none is written as before.
  const given = (text) => !/^\s*-?0*(\.0*)?\s*(mm|m)?\s*$/.test(text);
  if (top === '') args.height = C.wallTool.height;
  else {
    args.top = top;
    if (given(C.wallTool.topOffset)) args.top_offset = C.wallTool.topOffset;
  }
  if (level && given(C.wallTool.offset)) args.offset = C.wallTool.offset;
  if (C.wallTool.line !== 'wall-centre') args.line = C.wallTool.line;
  if (C.wallTool.joins === 'disallow') args.joins = 'disallow';
  // With Chain, a straight wall's end starts the next: the chain's walls meet at their corners.
  if (shape === 'line' && C.wallTool.chain) {
    S.pend = end;
    C.wallTool.points = [end];
  }
  $('#hint').innerHTML = hint();
  refreshSide();
  manage('wall.draw', args, 'wall-draw');
}

// Esc while a wall is being drawn ends the chain (or lets go of the first point) and keeps the
// tool; with nothing being drawn, the core's Esc ends the tool.
document.addEventListener(
  'keydown',
  (event) => {
    if (event.key !== 'Escape' || S.tool !== 'wall' || !S.pend) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    S.pend = null;
    C.wallTool.points = [];
    $('#hint').innerHTML = hint();
    refreshSide();
    queueDraw();
  },
  true,
);

/**
 * Where a click lands on a wall, for a door: the wall's side clicked (`exterior` or `interior`),
 * how far along the wall from its start the door's near end is when the click is its middle, how
 * thick the wall is, and the axis the wall runs along. A layered wall reads its line and faces from
 * its filled recipe; the old box runs along x, its exterior at its low y side, or along y, its
 * exterior at its high x side.
 */
function onWall(wall, at, width) {
  if (wall.el.recipe.op === ARC) {
    // On a curved wall the offset is along its arc, and the side is the one clicked.
    const arc = arcOf(wall);
    if (!arc) return null;
    const { x, y } = wall.el.placement;
    const on = onArc(arc, snap(at.x) - x, snap(at.y) - y);
    const middle = (arc.exterior + arc.interior) / 2 / STEPS_PER_MM;
    return {
      exterior: on.right > middle === arc.exterior > arc.interior,
      offset: Math.round(on.along - width / 2),
      thickness: Math.ceil(Math.abs(arc.exterior - arc.interior) / STEPS_PER_MM),
      axis: 'x',
    };
  }
  if (wall.el.recipe.op === LAYERED) {
    const line = lineOf(wall);
    if (!line) return null;
    const { x, y } = wall.el.placement;
    const p = [snap(at.x) - x - line.start[0] / STEPS_PER_MM, snap(at.y) - y - line.start[1] / STEPS_PER_MM];
    const length = Math.hypot(line.d[0], line.d[1]);
    const alongIt = (p[0] * line.d[0] + p[1] * line.d[1]) / length;
    const right = (p[0] * line.d[1] - p[1] * line.d[0]) / length;
    const middle = (line.exterior + line.interior) / 2 / STEPS_PER_MM;
    const exterior = right > middle === line.exterior > line.interior;
    return {
      exterior,
      offset: Math.round(alongIt - width / 2),
      thickness: Math.ceil(Math.abs(line.exterior - line.interior) / STEPS_PER_MM),
      axis: line.axis === 1 ? 'y' : 'x',
    };
  }
  const box = around(wall);
  const along = box.w >= box.d;
  const middle = along ? box.y + box.d / 2 : box.x + box.w / 2;
  return {
    exterior: along ? at.y < middle : at.x > middle,
    offset: (along ? snap(at.x) - box.x : snap(at.y) - box.y) - width / 2,
    thickness: along ? box.d : box.w,
    axis: along ? 'x' : 'y',
  };
}

/** The Architecture tab's Build panel starts with the wall tool. */
function wallRibbon(config) {
  const build = config.tabs?.find((tab) => tab.id === 'arch')?.panels.find((panel) => panel.label === 'Build');
  if (!build || build.items.some((item) => item.a === 'architecture:wall')) return;
  build.items.unshift(DT_('architecture', 'wall'));
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.disciplines({ id: 'architecture', label: 'Architecture', order: 10 });
register.tools({ id: 'wall', discipline: 'architecture', order: 10, place: (at, event) => placeWall(at, event.shiftKey) });
register.ribbons({ id: 'wall', order: 1, ribbon: (config) => wallRibbon(config) });
register.hints({
  id: 'wall',
  order: 70,
  hint: () => {
    if (S.tool !== 'wall') return undefined;
    const [shape, , clicks] = shapeOf();
    if (!S.pend) {
      return shape === 'line'
        ? '<b>Wall:</b> pick a start point. Choose its type in the properties palette.'
        : `<b>Curved wall:</b> pick the ${clicks[0]}. Choose its shape and type in the properties palette.`;
    }
    const next = clicks[Math.min(C.wallTool.points.length, clicks.length - 1)];
    return shape === 'line' ? '<b>Wall:</b> pick the end point. Esc ends the chain; a second Esc ends the tool.' : `<b>Curved wall:</b> pick the ${next}. Esc to stop.`;
  },
});
// A curved wall's own rows in its properties: its circle, as its record holds it.
register.properties({
  id: 'wall-arc',
  order: 60,
  properties: (piece) => {
    const args = piece.el.recipe.op === ARC ? piece.el.recipe.args : null;
    if (!args?.centre) return undefined;
    const [cx, cy] = args.centre.map(storedMm);
    const turn = args.turn === 'right' ? 'clockwise' : 'anticlockwise';
    const row = prow('Arc', `<span class="mono">centre ${cx}, ${cy} · radius ${storedMm(args.radius)} mm · ${turn}</span>`);
    return `<table class="props" data-arc="${esc(piece.el.id)}">${row}</table>`;
  },
});
register.palettes({ id: 'wall', order: 60, palette: () => (S.tool === 'wall' && canEdit() ? wallToolHtml() : undefined) });

/** A wall the server joins: a layered or an arc wall, whose `filled` holds its joins. */
const joinsWalls = (piece) => piece?.el.recipe.op === LAYERED || piece?.el.recipe.op === ARC;

// Tab over a wall offers, after the wall, the chain of walls joined to it end to end and to each
// other (core/selection.js): the server's joins (`filled`'s `joins.with`), never worked out here.
register.chains({
  id: 'walls',
  order: 10,
  chain: (id) => {
    if (!joinsWalls(C.elements.get(id))) return undefined;
    const chain = new Set([id]);
    const next = [id];
    while (next.length) {
      for (const other of C.elements.get(next.pop())?.fill?.recipe?.args?.joins?.with ?? []) {
        if (chain.has(other) || !joinsWalls(C.elements.get(other))) continue;
        chain.add(other);
        next.push(other);
      }
    }
    return [...chain];
  },
});

// What files loaded before this one use from it, bound once it has loaded.
provide({ get colourOf() { return colourOf; }, get wallJoinsHtml() { return wallJoinsHtml; } });

export { colourOf, materialName, onWall, wallTop };
