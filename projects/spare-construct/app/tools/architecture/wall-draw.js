// Tool: the wall tool while it runs (plan job 25.28; construct-standard 02, part B). As in the other
// program, taking the tool shows its tab, "Modify | Place Wall": the Modify tab's panels, then its
// Draw panel, the ways of drawing a wall the page has (line, rectangle, inscribed and circumscribed
// polygon, circle, start-end-radius arc, centre-ends arc, tangent end arc). The options bar under
// the ribbon holds what changes from one wall to the next, left to right: Height or Depth, the top
// (a level, or Unconnected with its height), the location line, Chain, Offset, Radius and the join
// status, and Sides for a polygon. The level, the top, the height and the location line grey out
// once the first point is picked, until the chain ends. The properties palette starts with the type
// selector and Edit Type, then the values the next wall gets.
//
// Each wall is one `wall.draw` (construct-model's FORMAT.md, "Walls"), its points in millimetres;
// the server rounds them and works out every face and join. A closed shape is walked so that every
// exterior is outside (wall-shapes.js). With Chain ticked the end of one wall starts the next. With
// an Offset, or with Radius ticked, a chain keeps its last straight wall back until the next point
// is picked, so that the two meet where their offset lines cross, or round the corner with an arc
// of that radius; the wall kept back is drawn dashed, and is sent when the chain ends. Height
// draws up from the plan's level; Depth draws down from it, its top on the plan's level. Joins
// disallowed draws the wall with joins disallowed at both its ends (`allow` no). The Placement
// panel's Place by room and Place by segment place walls along what is there (wall-place.js); with
// one of them up the location line, Chain, Offset and Radius do not apply and are greyed out.
//
// Left for later, each with its job in the pull request that brought it: the gallery's fillet
// arc, ellipse, partial ellipse, pick lines and pick faces; the Join panel; the Level box of a 3D view.

import { register } from '../../core/registry.js';
import { C, levelOf, say } from '../../core/state.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { hint, snap } from '../../core/plan.js';
import { openManage } from '../../core/dialogs.js';
import { drawOptionsBar } from '../../core/options-bar.js';
import { modelLevels } from '../project/levels.js';
import { WRAP_ENDS, WRAP_INSERTS, chosenWallType, makeDefaultWalls, materialName, wallTop, wallTypes, wallTypesNow, wrapSelect } from './wall.js';
import * as shapes from './wall-shapes.js';
import { PLACEMENTS, PLACING, placed } from './wall-place.js';
import { lengthOf } from '../modify/common.js';

// The Draw panel: each way of drawing, its name, and the ribbon's icon for it.
const WAYS = [
  ['line', 'Line', 'wall'],
  ['rect', 'Rectangle', 'box'],
  ['inscribed', 'Inscribed polygon', 'shape'],
  ['circumscribed', 'Circumscribed polygon', 'shape'],
  ['circle', 'Circle', 'zone'],
  ['three', 'Start-end-radius arc', 'turnl'],
  ['centre', 'Centre-ends arc', 'turnr'],
  ['tangent', 'Tangent end arc', 'route'],
];
const CHAINED = new Set(['line', 'three', 'centre', 'tangent']);

/** The clicks the way of drawing takes now: a chain's last end is the start of the next. */
function clicksOf(way, chained) {
  return {
    line: chained ? ['end point'] : ['start point', 'end point'],
    rect: ['first corner', 'opposite corner'],
    inscribed: ['centre', 'corner'],
    circumscribed: ['centre', 'middle of a side'],
    circle: ['centre', 'point on the circle'],
    three: chained ? ['end', 'point on the arc'] : ['start', 'end', 'point on the arc'],
    centre: chained ? ['centre', 'end'] : ['centre', 'start', 'end'],
    tangent: ['end'],
  }[way];
}

const tool = () => C.wallTool;
const chainedNow = () => CHAINED.has(tool().shape) && Boolean(tool().last);
const drawing = () => Boolean(S.pend) || Boolean(tool().held);
const mmOf = (text) => lengthOf(text);
const offsetMm = () => mmOf(tool().offset) ?? 0;
const radiusMm = () => (tool().radiusOn ? mmOf(tool().radius) : null);

// --- The tab and the options bar ---

function wallTab() {
  const button = ([way, label, icon], tip) => ({ label, icon, act: 'stackwallway', a: way, pressed: tool().shape === way, tip });
  const items = WAYS.map((way) => button(way, `Draw walls: ${way[1].toLowerCase()}.`));
  const placements = PLACEMENTS.map((way) => button(way, way[0] === 'room' ? 'Place walls along the inside of a room's boundary.' : 'Place a wall against the face of a wall.'));
  return {
    panels: [
      { label: 'Draw', items: [{ stack: items.slice(0, 4) }, { stack: items.slice(4) }] },
      { label: 'Placement', items: [{ stack: placements }] },
    ],
  };
}

/** The tops the wall may have: every other level, and Unconnected (''). */
function topChoices() {
  const here = levelOf();
  return (modelLevels() || []).filter((level) => level.id !== here);
}

/** The top chosen: a level's ID, or '' for Unconnected. Height defaults to the level above, Depth to Unconnected. */
function topNow() {
  if (tool().direction === 'depth') {
    const chosen = tool().top;
    return topChoices().some((level) => level.id === chosen) ? chosen : '';
  }
  return wallTop(modelLevels());
}

function wallOptions() {
  const view = wallTypes();
  const t = tool();
  const busy = drawing() ? ' disabled' : '';
  const off = canEdit() ? '' : ' disabled';
  // Placed along what is there, a wall has its exterior finish face on it and is not chained.
  const along = PLACING.has(t.shape) ? ' disabled' : '';
  const select = (key, chg, label, options, extra = '') => `<label>${label}<select class="inp" data-key="${key}" data-chg="${chg}" aria-label="${label}"${extra}>${options}</select></label>`;
  const option = (value, label, chosen) => `<option value="${esc(value)}"${chosen ? ' selected' : ''}>${esc(label)}</option>`;
  let html = select('wall-direction', 'stackwalldirection', 'Height or depth', option('height', 'Height', t.direction !== 'depth') + option('depth', 'Depth', t.direction === 'depth'), busy || off);
  const top = topNow();
  const tops = topChoices().map((level) => option(level.id, level.name, level.id === top)).join('') + option('', 'Unconnected', top === '');
  html += select('wall-top', 'stackwalltop', t.direction === 'depth' ? 'Bottom' : 'Top', tops, busy || off);
  const height = top === '' ? '' : ' disabled';
  html += `<input class="inp" data-key="wall-height" data-chg="stackwallheight" value="${esc(t.height)}" aria-label="${t.direction === 'depth' ? 'Unconnected depth' : 'Unconnected height'}"${busy || height || off}>`;
  const lines = (view?.location_lines ?? []).map((line) => option(line.key, line.label, line.key === t.line)).join('');
  html += select('wall-line', 'stackwallline', 'Location line', lines, busy || along || off);
  html += `<label><input type="checkbox" data-key="wall-chain" data-chg="stackwallchain"${t.chain ? ' checked' : ''}${along || off}>Chain</label>`;
  html += `<label>Offset<input class="inp" data-key="wall-offset" data-chg="stackwalloffset" value="${esc(t.offset)}" aria-label="Offset"${along || off}></label>`;
  html += `<label><input type="checkbox" data-key="wall-radius-on" data-chg="stackwallradiuson"${t.radiusOn ? ' checked' : ''}${along || off} aria-label="Radius">Radius</label>`;
  html += `<input class="inp" data-key="wall-radius" data-chg="stackwallradius" value="${esc(t.radius)}" aria-label="Radius of each corner"${t.radiusOn && !along ? '' : ' disabled'}${off}>`;
  html += select('wall-join', 'stackwalljoin', 'Join status', option('allow', 'Allow', t.allow) + option('disallow', 'Disallow', !t.allow), off);
  if (t.shape === 'inscribed' || t.shape === 'circumscribed') {
    html += `<label>Sides<input class="inp" type="number" min="3" step="1" data-key="wall-sides" data-chg="stackwallsides" value="${esc(t.sides)}" aria-label="Sides"${off}></label>`;
  }
  return html;
}

/** The options or the gallery changed: the tab, the bar, the palette and the hint all show it. */
function changed() {
  renderRibbon();
  drawOptionsBar();
  refreshSide();
  $('#hint').innerHTML = hint();
}

ACT.stackwallway = (button) => {
  tool().shape = button.dataset.a;
  tool().points = [];
  tool().hover = null;
  if (PLACING.has(tool().shape) && (tool().last || tool().held)) endChain();
  if (!chainedNow()) S.pend = null;
  else S.pend = tool().last.end;
  changed();
};
CHG.stackwalldirection = (select) => {
  tool().direction = select.value;
  tool().top = select.value === 'depth' ? '' : undefined;
  changed();
};
CHG.stackwalltop = (select) => {
  tool().top = select.value;
  changed();
};
CHG.stackwallheight = (input) => {
  tool().height = input.value;
};
CHG.stackwallline = (select) => {
  tool().line = select.value;
  refreshSide();
};
CHG.stackwallchain = (box) => {
  tool().chain = box.checked;
  if (box.checked) return;
  // Unticked mid-chain: the chain ends there, and the next wall starts from the next point picked.
  endChain();
  tool().points = [];
  S.pend = null;
  changed();
};
CHG.stackwalloffset = (input) => {
  if (mmOf(input.value) === null) say('Type the offset as a length: 200, 200 mm or 0.2 m.');
  else tool().offset = input.value;
};
CHG.stackwallradiuson = (box) => {
  tool().radiusOn = box.checked;
  drawOptionsBar();
};
CHG.stackwallradius = (input) => {
  if (!(mmOf(input.value) > 0)) say('Type the radius as a length above nothing: 1000, 1000 mm or 1 m.');
  else tool().radius = input.value;
};
CHG.stackwalljoin = (select) => {
  tool().allow = select.value === 'allow';
};
CHG.stackwallsides = (input) => {
  const sides = Number(input.value);
  if (Number.isInteger(sides) && sides >= 3) tool().sides = sides;
  else say('A polygon has three sides or more.');
};

// --- The properties palette: the type selector, Edit Type, and what the next wall gets ---

function wallToolHtml() {
  const view = wallTypes();
  const busy = drawing() ? ' disabled' : '';
  if (!view) return `${typeSel('wall', 'Wall', '<b>New wall</b>')}<p class="pad small faint">Loading the wall types.</p>`;
  if (!view.types.length) {
    queueMicrotask(() => makeDefaultWalls(view));
    return `${typeSel('wall', 'Wall', '<b>New wall</b>')}<p class="pad small faint" data-wall-tool="making">This model has no wall types yet, so the default ones are being made.</p>${problem('wall-draw')}`;
  }
  const chosen = chosenWallType(view);
  const t = tool();
  const types = view.types.map((type) => `<option value="${esc(type.id)}"${type.id === chosen.id ? ' selected' : ''}>${esc(type.name)}</option>`);
  const picker = `<select class="inp" data-chg="stackwalltype" data-key="wall-type" aria-label="Wall type"${busy}>${types.join('')}</select>`;
  let html = typeSel('wall', 'Wall', picker);
  html += `<div class="pad"><button class="btn sm" data-act="stackwalledittype" data-key="wall-edit-type"${busy}>Edit type</button></div>`;
  const levels = modelLevels() || [];
  const here = levels.find((level) => level.id === levelOf())?.name ?? levelOf();
  const top = topNow();
  const topName = top === '' ? 'Unconnected' : (levels.find((level) => level.id === top)?.name ?? top);
  const line = (view.location_lines ?? []).find((one) => one.key === t.line)?.label ?? t.line;
  const field = (key, chg, value, label) => `<input class="inp" data-key="${key}" data-chg="${chg}" value="${esc(value)}" aria-label="${label}"${busy}>`;
  html += '<table class="props">';
  html += prow('Thickness', esc(chosen.thickness));
  html += prow('Location line', esc(line));
  html += prow(t.direction === 'depth' ? 'Top constraint' : 'Base constraint', esc(here));
  html += prow('Base offset', field('wall-base-offset', 'stackwallbaseoffset', t.baseOffset, 'Base offset'));
  html += prow(t.direction === 'depth' ? 'Base constraint' : 'Top constraint', esc(topName));
  if (top === '') html += prow(t.direction === 'depth' ? 'Unconnected depth' : 'Unconnected height', esc(t.height));
  else html += prow('Top offset', field('wall-top-offset', 'stackwalltopoffset', t.topOffset, 'Top offset'));
  html += '</table>';
  html += `<span class="lbl">Layers, exterior first</span><table class="props" data-layers="${esc(chosen.id)}">`;
  for (const layer of chosen.assembly.layers) {
    const wraps = layer.wraps ? ' · wraps' : '';
    html += prow(esc(layer.function[0].toUpperCase() + layer.function.slice(1)), `${esc(layer.thickness)} · ${esc(materialName(view, layer.material))}${wraps}`);
  }
  html += '</table>';
  const wrap = chosen.assembly.wrap ?? { ends: 'none', inserts: 'none' };
  html += `<span class="lbl">Wrapping of the type</span><table class="props" data-type-wrap="${esc(chosen.id)}">`;
  html += prow('At ends', wrapSelect('stacktypewrap', 'ends', WRAP_ENDS, wrap.ends, ''));
  html += prow('At inserts', wrapSelect('stacktypewrap', 'inserts', WRAP_INSERTS, wrap.inserts, ''));
  html += '</table>';
  return html + problem('wall-draw');
}

CHG.stackwalltype = (select) => {
  tool().type = select.value;
  refreshSide();
};
CHG.stackwallbaseoffset = (input) => {
  tool().baseOffset = input.value;
};
CHG.stackwalltopoffset = (input) => {
  tool().topOffset = input.value;
};
// Edit Type: the Types dialog on the wall type chosen, as the other program opens its type dialog.
ACT.stackwalledittype = () => {
  const view = wallTypes();
  if (view?.category !== undefined) openManage('types', { category: view.category });
};

// --- Drawing ---

/** `wall.draw`'s arguments for one wall: its line, its type, its ties, its location line and joins. */
function drawArgs(view, wall) {
  const mm = ([x, y]) => [`${x} mm`, `${y} mm`];
  const t = tool();
  const args = { element: newId('W'), start: mm(wall.start), end: mm(wall.end) };
  if (wall.centre) Object.assign(args, { centre: mm(wall.centre), turn: wall.turn });
  if (wall.through) args.through = mm(wall.through);
  const type = chosenWallType(view);
  if (type) args.type = type.id;
  const here = levelOf();
  const top = topNow();
  if (t.direction === 'depth') {
    // Down from the plan's level: its base on the level picked, or the depth below this one.
    if (top === '') {
      const depth = mmOf(t.height);
      Object.assign(args, { level: here, offset: depth === null ? t.height : `${-depth} mm`, top: here });
    } else Object.assign(args, { level: top, top: here });
  } else {
    args.level = here;
    if (top === '') args.height = t.height;
    else args.top = top;
  }
  // Only what differs from a wall's defaults is sent, so a wall drawn as before is stored as before.
  if (mmOf(t.baseOffset) !== 0 && !(t.direction === 'depth' && top === '')) args.offset = t.baseOffset;
  if (mmOf(t.topOffset) !== 0 && top !== '') args.top_offset = t.topOffset;
  const line = wall.line ?? t.line;
  if (line && line !== 'wall-centre') args.line = line;
  if (!t.allow) args.allow = false;
  return args;
}

async function send(walls) {
  let view;
  try {
    view = await wallTypesNow();
  } catch (error) {
    say(error.message);
    return;
  }
  if (!view) return; // the model was left while its types came: nothing is drawn in the one open now
  for (const wall of walls) manage('wall.draw', drawArgs(view, wall), 'wall-draw');
}

/** Sends the wall a chain kept back, as it runs to its own picked end, and ends the chain. */
function endChain() {
  const t = tool();
  const held = t.held;
  t.held = null;
  t.last = null;
  if (held) send([{ start: held.start, end: shapes.offsetLine(held.from, held.to, offsetMm()).end }]);
}

/** A straight wall of a chain that keeps its last wall back: the kept one is sent to where the two meet. */
function chainStraight(from, to) {
  const t = tool();
  const off = offsetMm();
  const next = shapes.offsetLine(from, to, off);
  const held = t.held;
  t.held = null;
  if (!held) {
    t.held = { start: next.start, from, to };
    return;
  }
  const before = shapes.offsetLine(held.from, held.to, off);
  const corner = off ? (shapes.meet(before.start, before.end, next.start, next.end) ?? before.end) : held.to;
  let end = corner;
  let start = corner;
  const walls = [];
  const rounded = radiusMm() ? shapes.fillet(held.start, corner, next.end, radiusMm()) : null;
  if (radiusMm() && !rounded) say('The radius does not fit this corner: the corner is drawn square.');
  if (rounded) {
    end = rounded.end;
    start = rounded.start;
  }
  walls.push({ start: held.start, end });
  if (rounded) walls.push(rounded.arc);
  send(walls);
  t.held = { start, from, to };
}

/** The walls a finished set of clicks makes, before any offset. */
function made(way, points, last) {
  const sides = tool().sides;
  switch (way) {
    case 'rect':
      return shapes.rectangle(...points);
    case 'inscribed':
      return shapes.polygon(points[0], points[1], sides, false);
    case 'circumscribed':
      return shapes.polygon(points[0], points[1], sides, true);
    case 'circle':
      return shapes.circle(points[0], points[1]);
    case 'three': {
      const [start, end, through] = points;
      return [{ start, end, through }];
    }
    case 'centre': {
      const [centre, start, end] = points;
      return [shapes.centreArc(centre, start, end)];
    }
    case 'tangent': {
      // From the chain's last end (the first point), to the point picked.
      const arc = shapes.tangentArc(last.end, last.along, points.at(-1));
      return arc ? [arc] : null;
    }
    default:
      return [{ start: points[0], end: points[1] }];
  }
}

/** The same walls moved by the offset: a closed shape outward, a single wall or arc to its exterior. */
function offsetWalls(way, walls) {
  const off = offsetMm();
  if (!off) return walls;
  if (way === 'rect' || way === 'inscribed' || way === 'circumscribed') return shapes.offsetLoop(walls, off);
  return walls.map((wall) => {
    if (wall.through) {
      const arc = shapes.throughArc(wall.start, wall.end, wall.through);
      return arc && shapes.offsetArc(arc, off);
    }
    if (wall.centre) return shapes.offsetArc(wall, off);
    return shapes.offsetLine(wall.start, wall.end, off);
  });
}

/**
 * A click of the wall tool in the plan. A straight wall runs along x or y, whichever is nearer the
 * pointer; with Shift held, to the point itself, at any angle.
 */
async function placeWall(at, anyAngle = false) {
  const t = tool();
  let point = [snap(at.x), snap(at.y)];
  // A tool whose first point was let go of (Esc) starts again, its chain ended.
  if (!S.pend) {
    t.points = [];
    if (t.last || t.held) endChain();
  }
  const way = t.shape;
  if (PLACING.has(way)) {
    // Placed along a room or a wall's face where the click is, not snapped to the grid.
    const { walls, words } = placed(way, [at.x, at.y]);
    if (walls) send(walls);
    else say(words);
    S.pend = null;
    changed();
    return;
  }
  if (way === 'tangent' && !t.last) {
    say('A tangent end arc starts where the last wall of a chain ended: draw a wall first, with Chain ticked.');
    return;
  }
  const chained = chainedNow();
  const clicks = clicksOf(way, chained);
  const start = chained && way !== 'centre' ? t.last.end : null;
  if (t.points.length + 1 < clicks.length) {
    t.points.push(point);
    if (!S.pend) S.pend = start ?? point;
    changed();
    return;
  }
  let points = [...t.points, point];
  if (chained && way === 'centre') points = [points[0], t.last.end, points[1]];
  else if (start) points = [start, ...points];
  if (way === 'line') {
    const [ax, ay] = points[0];
    const along = Math.abs(point[0] - ax) >= Math.abs(point[1] - ay);
    point = anyAngle ? point : along ? [point[0], ay] : [ax, point[1]];
    points = [points[0], point];
  }
  t.points = [];
  const walls = made(way, points, t.last);
  if (!walls) {
    say('Those points make no wall: pick them apart, and not in one line.');
    S.pend = chained ? t.last.end : null;
    changed();
    return;
  }
  const keepsBack = t.chain && way === 'line' && (offsetMm() !== 0 || radiusMm());
  if (keepsBack) {
    chainStraight(points[0], points[1]);
  } else {
    if (t.held) endChain();
    const moved = offsetWalls(way, walls);
    if (moved.some((wall) => !wall)) say('The offset takes this curve through its centre: the wall is drawn without it.');
    send(moved.map((wall, k) => wall ?? walls[k]));
  }
  if (t.chain && CHAINED.has(way)) {
    const last = walls.at(-1);
    const shape = last.through ? shapes.throughArc(last.start, last.end, last.through) : last;
    t.last = { end: last.end, along: shapes.endDirection(shape ?? last) };
    S.pend = last.end;
  } else {
    if (t.held) endChain();
    t.last = null;
    S.pend = null;
  }
  changed();
}

// A chain's wall kept back is drawn dashed until it is sent; once the tool is put down or its point let
// go of (Esc), the chain ends and the wall kept back is sent.
function heldSketch() {
  const t = tool();
  if ((t.held || t.last) && (S.tool !== 'wall' || !S.pend)) {
    queueMicrotask(endChain);
    return '';
  }
  const held = t.held;
  if (!held) return '';
  const end = shapes.offsetLine(held.from, held.to, offsetMm()).end;
  return `<line class="ln ap dd floor-sketch" data-wall-held x1="${held.start[0]}" y1="${held.start[1]}" x2="${end[0]}" y2="${end[1]}"/>`;
}

function wallHint() {
  if (S.tool !== 'wall') return undefined;
  const t = tool();
  const placement = PLACEMENTS.find(([way]) => way === t.shape);
  if (placement) return `<b>Wall, ${esc(placement[1].toLowerCase())}:</b> click ${t.shape === 'room' ? 'inside a room' : 'near the face of a wall'}.`;
  const label = WAYS.find(([way]) => way === t.shape)?.[1] ?? 'Line';
  const clicks = clicksOf(t.shape, chainedNow());
  if (t.shape === 'tangent' && !t.last) return '<b>Wall, tangent end arc:</b> draw a wall first, with Chain ticked: the arc starts where it ends.';
  const next = clicks[Math.min(t.points.length, clicks.length - 1)];
  const flip = t.shape === 'line' ? ' Hold Shift for any angle.' : '';
  return `<b>Wall, ${esc(label.toLowerCase())}:</b> pick the ${esc(next)}.${flip}${drawing() ? ' Esc to stop.' : ''}`;
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({
  id: 'wall',
  discipline: 'architecture',
  order: 10,
  place: (at, event) => placeWall(at, event.shiftKey),
  tab: () => wallTab(),
  options: () => (canEdit() ? wallOptions() : undefined),
});
register.hints({ id: 'wall', order: 70, hint: () => wallHint() });
register.palettes({ id: 'wall', order: 60, palette: () => (S.tool === 'wall' && canEdit() ? wallToolHtml() : undefined) });
register.layers({ id: 'wall-held', order: 56, over: () => heldSketch() });
