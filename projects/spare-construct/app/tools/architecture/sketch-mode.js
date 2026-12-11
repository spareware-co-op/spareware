// Tool: sketch mode, shared by every sketched element (construct-standard 04-floors-ceilings-roofs, B, C
// and F, read from the other program's 2027 on 12 Dec 2026); the floor is its first owner.
//
// An owner registers itself with `sketching({ id, tool, noun, tab, finish })`: while its tool is in
// use the plan is in sketch mode. The tool's tab is the owner's ("Modify | Create Floor Boundary"):
// Mode (Cancel Edit Mode, Finish Edit Mode), Draw (Boundary Line, then the drawing gallery: Line,
// Rectangle, Pick Walls) and the chosen drawing's options. The sketch is loose lines, each with an
// ID that names the element's side along it, in the model's grid steps; nothing is sent until
// Finish.
// - Pick Walls is chosen when the tool starts: a click on a wall gives one line on its interior side
//   (whichever side was clicked; the flip control at its middle puts it on the other), on the core's
//   face with Extend Into Wall on and the finish face with it off, Offset into the element, away from
//   the wall; each picked line is trimmed and extended to meet the picked lines of the walls it
//   joins. construct-shapes works out the line and the crossing (picked_wall_line, sketch_crossing):
//   the page rounds nothing. Hovering a wall names it in the status bar; hovering nothing, "Pick
//   walls to create lines."; hovering the flip control, "Flip".
// - Line: each click ends a line and, with Chain on, starts the next; a click back on the chain's
//   first point closes the loop and ends the chain; Esc ends the chain. Prompts "Click to enter line
//   start point.", "Enter line end point.", and "(SZ) to close loop." once two lines are drawn.
// - Rectangle: two clicks, its corners ("Enter the starting point of the rectangle.", "Enter the
//   diagonal point of the rectangle.", the other program's string table): four lines.
// - Finish checks the lines as the server will (construct-shapes' sketch_loops, construct-slabs'
//   lines::loops) and sends the owner's command; lines that make no outline put up the other
//   program's box at the view's bottom right, "Error - cannot be ignored", its words, the lines
//   highlighted, with Show (zooms to them), Quit sketching and Continue (back to the sketch as it
//   was). A refusal from the server is shown the same way.
// - Cancel Edit Mode with lines drawn asks first ("Sketch Discarded": "Quitting cannot be undone. Are
//   you sure you want to discard Floor?", Yes / No); Quit sketching asks the same.
// Not built yet (each on the sheet): Slope Arrow and Span Direction in the sketch, the polygons, the
// circle, arcs, spline and ellipses (the kernel's outline takes straight lines only for now), Pick
// Lines, Line's Offset and Radius, the error box's More Info and Expand >>, the rest of the model
// greyed while sketching, and Edit Boundary on a placed element.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { STEPS_PER_MM, loadGeometry } from '../../core/shapes.js';
import { canEdit, newId } from '../../core/problems.js';
import { hint, queueDraw, snap, toModel } from '../../core/plan.js';
import { nameInStatus, wordsOf } from '../../core/selection.js';
import { showBox } from '../../core/nav2d.js';
import { wallTypes, wallTypesNow } from './wall.js';

const OWNERS = new Map(); // tool ID -> its owner
const CLOSE_PX = 10; // a click this near the chain's first point on screen closes the loop
const DRAWINGS = [
  ['line', 'Line', 'detail'],
  ['rectangle', 'Rectangle', 'crop'],
  ['pick-walls', 'Pick Walls', 'wall'],
];
const PROMPT = {
  'pick-walls': 'Pick walls to create lines.',
  line: 'Click to enter line start point.',
  'line-end': 'Enter line end point.',
  rectangle: 'Enter the starting point of the rectangle.',
  'rectangle-end': 'Enter the diagonal point of the rectangle.',
};

// The sketch: its owner while sketching, its lines ({ id, from, to } in grid steps; a picked one
// also { wall, exterior }), the drawing chosen and its options, the click a line or rectangle is
// drawn from, the chain's first point, the pointer, the wall under it, and the box that is up.
const SK = {
  owner: null,
  lines: [],
  draw: 'pick-walls',
  chain: true,
  extend: true,
  offset: '0',
  from: null,
  first: null,
  at: null,
  hover: null,
  box: null, // { words, lines } the error box; { ask: true } the discard question
  sending: false, // Finish has sent the owner's command and its answer has not come
};

/** An owner of sketch mode: `tool` its tool's ID, `noun` ("Floor"), `tab` its tab's name, `finish(lines, refused)` sends its command. */
function sketching(owner) {
  OWNERS.set(owner.tool, owner);
}

const active = () => (SK.owner && S.tool === SK.owner.tool ? SK.owner : null);

/** Starts sketch mode for `owner`, empty, Pick Walls chosen. */
function begin(owner) {
  Object.assign(SK, { owner, lines: [], draw: 'pick-walls', from: null, first: null, at: null, hover: null, box: null, sending: false });
  closeBox();
}

/** Leaves sketch mode with nothing made, and the tool with it. */
function leave() {
  SK.owner = null;
  SK.lines = [];
  closeBox();
  nameInStatus(null);
  ACT.seltool?.();
  queueDraw();
}

// --- Numbers: grid steps, and typed text the server reads exactly ---

/** A grid-step coordinate as typed millimetres, exactly: 1/6400 mm is 0.00015625 mm. */
function typed(stepsValue) {
  const sign = stepsValue < 0 ? '-' : '';
  const whole = Math.abs(stepsValue);
  const mm = Math.trunc(whole / STEPS_PER_MM);
  const part = (whole % STEPS_PER_MM) * 15625; // eight decimal places
  return part ? `${sign}${mm}.${String(part).padStart(8, '0').replace(/0+$/, '')} mm` : `${sign}${mm} mm`;
}
const toSteps = (mm) => Math.round(mm * STEPS_PER_MM);
const snapped = (event) => {
  const at = toModel(event);
  return [toSteps(snap(at.x)), toSteps(snap(at.y))];
};
const inMm = ([x, y]) => [x / STEPS_PER_MM, y / STEPS_PER_MM];
const same = (a, b) => Boolean(a && b) && a[0] === b[0] && a[1] === b[1];

/** The package's plain functions, which no engine changes (sketch_loops, picked_wall_line, sketch_crossing). */
async function maths() {
  return (await loadGeometry(null))?.shapes ?? null;
}

// --- Drawing ---

function addLine(from, to) {
  if (same(from, to)) return;
  SK.lines.push({ id: newId('sk'), from, to });
}

function nearOnScreen(point, event) {
  const scale = $('#pv-canvas svg')?.getScreenCTM()?.a || 1;
  const at = toModel(event);
  const [x, y] = inMm(point);
  return Math.hypot(x - at.x, y - at.y) * scale <= CLOSE_PX;
}

function linePress(event) {
  const at = SK.first && SK.from && nearOnScreen(SK.first, event) ? SK.first : snapped(event);
  if (!SK.from) {
    Object.assign(SK, { from: at, first: at });
  } else {
    addLine(SK.from, at);
    const closed = same(at, SK.first);
    SK.from = SK.chain && !closed ? at : null;
    if (!SK.from) SK.first = null;
  }
  changed();
}

function rectanglePress(event) {
  const at = snapped(event);
  if (!SK.from) {
    SK.from = at;
  } else if (at[0] !== SK.from[0] && at[1] !== SK.from[1]) {
    const [[x0, y0], [x1, y1]] = [SK.from, at];
    addLine([x0, y0], [x1, y0]);
    addLine([x1, y0], [x1, y1]);
    addLine([x1, y1], [x0, y1]);
    addLine([x0, y1], [x0, y0]);
    SK.from = null;
  }
  changed();
}

/** The wall under the pointer, if any. */
function wallAt(event) {
  const id = event.target?.closest?.('g.element[data-id]')?.dataset.id;
  const piece = id && C.elements.get(id);
  return piece?.el.kind === 'wall' && piece.fill?.recipe ? piece : null;
}

/** The core boundaries of `piece`'s type, from the wall types view (read now if it has not come); null for a type it lacks. */
async function coreOf(piece) {
  const view = wallTypes() ?? (await wallTypesNow());
  const type = (view?.types ?? []).find((one) => one.id === piece.el.props?.['@type']);
  return type?.assembly?.core ? [type.assembly.core.exterior, type.assembly.core.interior] : null;
}

/** The line `piece` gives on its interior side (its exterior when `exterior`), in the model's grid steps; null when it cannot be worked out. */
async function pickedLine(piece, exterior) {
  const shapes = await maths();
  const core = await coreOf(piece);
  if (!shapes || !core) return null;
  const offset = toSteps(Number.parseFloat(SK.offset) || 0);
  const answer = JSON.parse(shapes.picked_wall_line(JSON.stringify(piece.fill.recipe), JSON.stringify(core), exterior, SK.extend, offset));
  if (!answer.line) {
    say(answer.failed ?? 'That wall’s line could not be worked out.');
    return null;
  }
  const { x, y } = piece.el.placement ?? { x: 0, y: 0 };
  const [dx, dy] = [toSteps(x), toSteps(y)];
  return answer.line.map(([px, py]) => [px + dx, py + dy]);
}

/** Trims and extends the picked line `line` and those of the walls its wall joins to meet where they cross. */
async function meetJoined(line) {
  const shapes = await maths();
  if (!shapes) return;
  const joined = new Set(C.elements.get(line.wall)?.fill?.recipe?.args?.joins?.with ?? []);
  for (const other of SK.lines) {
    if (other === line || !other.wall || !joined.has(other.wall)) continue;
    const { at } = JSON.parse(shapes.sketch_crossing(JSON.stringify([line.from, line.to]), JSON.stringify([other.from, other.to])));
    if (!at) continue;
    for (const one of [line, other]) {
      const toFrom = Math.hypot(one.from[0] - at[0], one.from[1] - at[1]);
      const toTo = Math.hypot(one.to[0] - at[0], one.to[1] - at[1]);
      if (toFrom <= toTo) one.from = at;
      else one.to = at;
    }
  }
}

async function pickWallPress(event) {
  const piece = wallAt(event);
  if (!piece) return;
  if (SK.lines.some((line) => line.wall === piece.el.id)) return; // a wall gives one line
  const ends = await pickedLine(piece, false);
  if (!ends || !active()) return;
  const line = { id: newId('sk'), from: ends[0], to: ends[1], wall: piece.el.id, exterior: false };
  SK.lines.push(line);
  await meetJoined(line);
  changed();
}

/** The flip control of a picked line: its line goes to the wall's other side. */
async function flip(id) {
  const line = SK.lines.find((one) => one.id === id);
  const piece = line?.wall && C.elements.get(line.wall);
  if (!piece) return;
  const ends = await pickedLine(piece, !line.exterior);
  if (!ends) return;
  Object.assign(line, { from: ends[0], to: ends[1], exterior: !line.exterior });
  await meetJoined(line);
  changed();
}

/** A press in the plan while an owner's tool is in use (its `press`, register.tools). */
function sketchPress(event) {
  if (!active()) return;
  if (SK.box) return; // the box is up: nothing is drawn until it is answered
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  const flipper = event.target?.closest?.('[data-sketch-flip]');
  if (flipper) {
    flip(flipper.dataset.sketchFlip);
    return;
  }
  if (SK.draw === 'line') linePress(event);
  else if (SK.draw === 'rectangle') rectanglePress(event);
  else pickWallPress(event);
}

function changed() {
  $('#hint').innerHTML = hint();
  queueDraw();
}

// --- Finish, Cancel and the box ---

async function finish() {
  const owner = active();
  if (!owner || SK.box || SK.sending) return;
  const shapes = await maths();
  const loose = SK.lines.map(({ id, from, to }) => ({ id, from, to }));
  const answer = shapes ? JSON.parse(shapes.sketch_loops(JSON.stringify(loose))) : {};
  if (answer.fault) {
    openBox({ words: answer.fault, lines: answer.lines });
    return;
  }
  const lines = SK.lines.map(({ id, from, to }) => ({ id, from: from.map(typed), to: to.map(typed) }));
  SK.sending = true;
  owner.finish(lines, () => {
    if (active() === owner) leave();
  });
}

/** The owner's command was turned back: its words in the box, the sketch kept. */
function refusedByServer(words) {
  SK.sending = false;
  if (active()) openBox({ words, lines: [] });
}

function cancel() {
  if (!active() || SK.box) return;
  if (SK.lines.length) openBox({ ask: true });
  else leave();
}

function boxHtml() {
  if (SK.box.ask) {
    const noun = SK.owner?.noun ?? 'Floor';
    return `<div class="sketch-box" role="alertdialog" aria-label="Sketch Discarded" data-sketch-box="ask">` +
      `<div class="sketch-box-h">Sketch Discarded</div>` +
      `<p>Quitting cannot be undone. Are you sure you want to discard ${esc(noun)}?</p>` +
      `<div class="sketch-box-f"><button class="btn pri sm" data-act="sketchdiscard" data-a="yes">Yes</button>` +
      `<button class="btn sm" data-act="sketchdiscard" data-a="no">No</button></div></div>`;
  }
  return `<div class="sketch-box" role="alertdialog" aria-label="Error - cannot be ignored" data-sketch-box="error">` +
    `<div class="sketch-box-h">Error - cannot be ignored</div>` +
    `<p class="sketch-box-words" data-sketch-words>${esc(SK.box.words)}</p>` +
    `<div class="sketch-box-f"><button class="btn sm" data-act="sketchshow"${SK.box.lines.length ? '' : ' disabled'}>Show</button></div>` +
    `<div class="sketch-box-f"><button class="btn sm" data-act="sketchquit">Quit sketching</button>` +
    `<button class="btn pri sm" data-act="sketchcontinue">Continue</button></div></div>`;
}

function openBox(box) {
  SK.box = box;
  closeBox(false);
  const host = document.createElement('div');
  host.id = 'sketch-box';
  host.innerHTML = boxHtml();
  document.body.append(host);
  placeBox();
  host.querySelector('.btn.pri')?.focus();
  queueDraw();
}

function placeBox() {
  const host = $('#sketch-box');
  const view = $('#pv-canvas')?.getBoundingClientRect();
  if (!host || !view) return;
  Object.assign(host.style, { position: 'fixed', right: `${window.innerWidth - view.right + 8}px`, bottom: `${window.innerHeight - view.bottom + 8}px` });
}

function closeBox(forget = true) {
  $('#sketch-box')?.remove();
  if (forget) SK.box = null;
}

ACT.sketchfinish = () => finish();
ACT.sketchcancel = () => cancel();
ACT.sketchcontinue = () => {
  closeBox();
  queueDraw();
};
ACT.sketchquit = () => {
  closeBox();
  openBox({ ask: true });
};
ACT.sketchdiscard = (button) => {
  closeBox();
  if (button.dataset.a === 'yes') leave();
  else queueDraw();
};
ACT.sketchshow = () => {
  const shown = SK.lines.filter((line) => SK.box?.lines?.includes(line.id));
  if (!shown.length) return;
  const xs = shown.flatMap((line) => [line.from[0], line.to[0]]).map((v) => v / STEPS_PER_MM);
  const ys = shown.flatMap((line) => [line.from[1], line.to[1]]).map((v) => v / STEPS_PER_MM);
  const pad = Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys), 1000) * 0.25;
  showBox([Math.min(...xs) - pad, Math.min(...ys) - pad], [Math.max(...xs) + pad, Math.max(...ys) + pad]);
};
ACT.sketchdraw = (button) => {
  if (!active() || SK.box) return;
  Object.assign(SK, { draw: button.dataset.a, from: null, first: null });
  renderRibbon();
  changed();
};
CHG.sketchchain = (input) => {
  SK.chain = input.checked;
};
CHG.sketchextend = (input) => {
  SK.extend = input.checked;
};
CHG.sketchoffset = (input) => {
  SK.offset = input.value;
};

// Esc ends the chain or the rectangle being drawn and stays in sketch mode; the box takes Enter
// (Continue) and Esc (Continue) while it is up.
window.addEventListener(
  'keydown',
  (event) => {
    if (!active() || event.target.closest?.('input,textarea,select')) return;
    if (event.key !== 'Escape' && !(event.key === 'Enter' && SK.box)) return;
    event.stopPropagation();
    event.preventDefault();
    if (SK.box) {
      if (SK.box.ask) ACT.sketchdiscard({ dataset: { a: event.key === 'Enter' ? 'yes' : 'no' } });
      else ACT.sketchcontinue();
      return;
    }
    Object.assign(SK, { from: null, first: null });
    changed();
  },
  true,
);

window.addEventListener('pointermove', (event) => {
  if (!active() || !$('#pv-canvas svg') || !event.target.closest?.('#pv-canvas svg')) return;
  if (SK.draw === 'pick-walls') {
    const flipper = event.target.closest?.('[data-sketch-flip]');
    const piece = flipper ? null : wallAt(event);
    const id = piece?.el.id ?? null;
    if (flipper) nameInStatus('Flip');
    else if (id !== SK.hover) {
      if (id) wordsOf([id]).then((words) => SK.hover === id && nameInStatus(words));
      else nameInStatus(null);
    }
    if (id !== SK.hover) {
      SK.hover = id;
      queueDraw();
    }
    return;
  }
  if (!SK.from) return;
  SK.at = snapped(event);
  queueDraw();
});
window.addEventListener('resize', placeBox);

// --- What the plan, the ribbon and the status bar show ---

const path = (line) => {
  const [a, b] = [inMm(line.from), inMm(line.to)];
  return `M${a[0]},${a[1]}L${b[0]},${b[1]}`;
};

/** The flip control of a picked line: two arrows across it at its middle, on the wall's side. */
function flipper(line, scale) {
  const [a, b] = [inMm(line.from), inMm(line.to)];
  const [mx, my] = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const [ux, uy] = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
  const [nx, ny] = [-uy, ux];
  const s = 6 / (scale || 1);
  const tip = (dir) => {
    const [tx, ty] = [mx + nx * dir * 3 * s, my + ny * dir * 3 * s];
    return `M${tx},${ty}L${tx - nx * dir * s + ux * s},${ty - ny * dir * s + uy * s}L${tx - nx * dir * s - ux * s},${ty - ny * dir * s - uy * s}Z`;
  };
  return `<path class="sketch-flip" data-sketch-flip="${esc(line.id)}" d="${tip(1)}${tip(-1)}"/>`;
}

function sketchSvg(scale) {
  if (!active()) return '';
  const fault = new Set(SK.box?.lines ?? []);
  let svg = '';
  // The wall under the pointer, lit: a copy of its outline as the plan draws it.
  const body = SK.hover && $(`#pv-canvas g.element[data-id="${CSS.escape(SK.hover)}"] .body`);
  if (body) svg += body.outerHTML.replace(/\s(class|style)="[^"]*"/g, '').replace(/^<(\w+)/, `<$1 class="sketch-hover" data-sketch-hover="${esc(SK.hover)}"`);
  for (const line of SK.lines) {
    const cls = fault.has(line.id) ? 'sketch-line sketch-fault' : 'sketch-line';
    svg += `<path class="${cls}" data-sketch-line="${esc(line.id)}" d="${path(line)}"/>`;
    if (line.wall && !SK.box) svg += flipper(line, scale);
  }
  if (SK.from && SK.at && !same(SK.from, SK.at)) {
    if (SK.draw === 'rectangle') {
      const [[x0, y0], [x1, y1]] = [inMm(SK.from), inMm(SK.at)];
      svg += `<path class="sketch-line sketch-rubber" d="M${x0},${y0}L${x1},${y0}L${x1},${y1}L${x0},${y1}Z"/>`;
    } else {
      svg += `<path class="sketch-line sketch-rubber" d="${path({ from: SK.from, to: SK.at })}"/>`;
    }
  }
  return svg;
}

function sketchHint() {
  if (!active()) return undefined;
  if (SK.draw === 'pick-walls') return PROMPT['pick-walls'];
  if (SK.draw === 'rectangle') return SK.from ? PROMPT['rectangle-end'] : PROMPT.rectangle;
  if (!SK.from) return PROMPT.line;
  const chained = SK.lines.length >= 2 && SK.first && !same(SK.from, SK.first);
  return chained ? `${PROMPT['line-end']} (SZ) to close loop.` : PROMPT['line-end'];
}

/** The owner's tab in place of the tool's own: Mode, Draw and the chosen drawing's options. */
function sketchRibbon(config) {
  const owner = OWNERS.get(S.tool);
  if (!owner || S.screen !== 'plan') {
    if (SK.owner && S.tool !== SK.owner.tool) {
      SK.owner = null;
      SK.lines = [];
      closeBox();
    }
    return;
  }
  if (SK.owner !== owner) begin(owner);
  config.contextual = (config.contextual ?? []).filter((one) => one.id !== 'tool');
  const options = [];
  if (SK.draw === 'pick-walls') {
    options.push(
      { label: 'Extend Into Wall', check: SK.extend, data: { chg: 'sketchextend', key: 'sketch-extend' }, tip: 'The line runs to the wall’s core face, not its finish face.' },
      { label: 'Offset', input: SK.offset, data: { chg: 'sketchoffset', key: 'sketch-offset' }, tip: 'How far into the element the line lies from the face.' },
    );
  } else if (SK.draw === 'line') {
    options.push({ label: 'Chain', check: SK.chain, data: { chg: 'sketchchain', key: 'sketch-chain' }, tip: 'Each click ends a line and starts the next.' });
  }
  config.contextual.push({
    id: 'sketch',
    key: `sketch:${owner.tool}`,
    group: 'Modify',
    label: owner.tab,
    panels: [
      {
        label: 'Mode',
        items: [
          { label: 'Cancel Edit Mode', icon: 'x', act: 'sketchcancel', tip: 'Leave sketch mode with nothing made.' },
          { label: 'Finish Edit Mode', icon: 'check', act: 'sketchfinish', tip: `Make the ${owner.noun.toLowerCase()} from the sketch.` },
        ],
      },
      {
        label: 'Draw',
        items: [
          { label: 'Boundary Line', icon: 'boundary', act: 'sketchdraw', a: SK.draw, pressed: true, tip: 'The lines drawn are the boundary.' },
          ...DRAWINGS.map(([id, label, icon]) => ({ label, icon, act: 'sketchdraw', a: id, pressed: SK.draw === id })),
        ],
      },
      ...(options.length ? [{ label: SK.draw === 'pick-walls' ? 'Set Offset' : 'Options', items: options }] : []),
    ],
  });
}

register.ribbons({ id: 'sketch-mode', order: 1010, ribbon: (config) => sketchRibbon(config) });
register.hints({ id: 'sketch-mode', order: 5, hint: () => sketchHint() });
register.layers({ id: 'sketch-mode', order: 55, over: (scale) => sketchSvg(scale) });
register.models({ id: 'sketch-mode', order: 30, forget: () => Object.assign(SK, { owner: null, lines: [], box: null }) });

export { SK, refusedByServer, sketchPress, sketching, typed };
