// Tool: the wall tool.

import { provide } from '../../core/late.js';
import { register } from '../../core/registry.js';
import { C, api, levelOf, modelUrl, ofOpen, openKey, readInBackground } from '../../core/state.js';
import { ARC, LAYERED, STEPS_PER_MM, arcOf, around, lineOf, onArc, storedMm } from '../../core/shapes.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { queueDraw, snap } from '../../core/plan.js';

// --- The wall tool ---
// A wall's types, its layers' colours and its joins. The wall types, their layers and the colours
// their materials are drawn in come from the server; where a model has no wall types, the page
// sends the server's default ones through the log (`wall.type.create`). The tool while it runs (its
// tab, its options bar, its ways of drawing, each wall one `wall.draw` edit) is wall-draw.js; a
// curved wall (piece A102) is one of those ways, with `centre` and `turn` or `through`.

C.wallTypes = null; // { key, view } of the open model
// What the wall tool draws next (wall-draw.js, which draws it): its type; its top (a level's ID, or ''
// for Unconnected, the default, as the other program's template has it, at 8000 mm) and height; the way of drawing (`shape`) and the
// points picked so far; and the options bar's Height or Depth, location line, Chain, Offset, Radius,
// join status and Sides, with the base and top offsets of the properties palette. A chain's last end
// and the wall it keeps back are `last` and `held`; where the pointer is while the Placement panel's
// ways are up (wall-place.js) is `hover`.
C.wallTool = {
  type: null,
  top: '',
  height: '8000 mm',
  shape: 'line',
  points: [],
  direction: 'height',
  line: 'wall-centre',
  chain: true,
  offset: '0 mm',
  radiusOn: false,
  radius: '1000 mm',
  allow: true,
  sides: 6,
  baseOffset: '0 mm',
  topOffset: '0 mm',
  last: null,
  held: null,
  hover: null,
};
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

/**
 * The top a tool draws to, from the one `chosen` (a level's ID, '' for a height, undefined for none
 * yet): a level's ID, or '' for a height. With none chosen, the level above the plan's.
 */
function wallTop(levels, chosen = C.wallTool.top) {
  const here = levelOf();
  const others = (levels || []).filter((level) => level.id !== here);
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
register.ribbons({ id: 'wall', order: 1, ribbon: (config) => wallRibbon(config) });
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

export {
  WRAP_ENDS, WRAP_INSERTS, chosenWallType, colourOf, makeDefaultWalls, materialName, onWall, wallTop, wallTypes, wallTypesNow, wrapSelect,
};
