// Tool: sketch mode, shared by every sketched element (construct-standard 04-floors-ceilings-roofs, B, C
// and F, read from the other program's 2027 on 12 Dec 2026); the floor and the ceiling are its owners.
//
// An owner registers itself with `sketching({ tool, noun, tab, finish, when, first, tools })`: while
// its tool is in use (and `when()` holds, where it has one: the ceiling's Sketch Ceiling) the plan is
// in sketch mode. The tool's tab is the owner's ("Modify | Create Floor Boundary"): Mode (Cancel Edit
// Mode, Finish Edit Mode), Draw (Boundary Line, then the drawing gallery: Line, Rectangle, Pick Walls),
// the chosen drawing's options, and the owner's own panels after them (`tools()`: the ceiling's Tools,
// Auto Ceiling). The sketch is loose lines, each with an
// ID that names the element's side along it, in the model's grid steps; nothing is sent until
// Finish.
// - The drawing chosen first is the owner's `first`, Pick Walls where it names none (the floor's; the
//   ceiling's is Line).
// - Pick Walls: a click on a wall gives one line on its interior side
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
//   you sure you want to discard Floor?", the owner's noun, Yes / No); Quit sketching asks the same.
// - Esc ends the chain (or the rectangle) being drawn; a second Esc leaves the drawing, and the
//   sketch's lines can be picked: "Click to select, TAB for alternates, CTRL adds, SHIFT unselects.",
//   a line under the pointer named "<Sketch> : Model Lines"; a click picks one (Ctrl adds, Shift
//   takes away), Delete deletes what is picked. Esc never leaves sketch mode.
// - Edit Boundary: a selected element of a kind registered by `editing({ kind, label, noun, cmd })`
//   has it in a Mode panel on its tab ("Modify | Floors"), and a double-click on it does the same:
//   sketch mode on its own lines (its outline's edges, each line its edge's ID), no drawing chosen,
//   the tab "Modify | Floors > Edit Boundary"; Finish sends `cmd` with the lines; Cancel with nothing
//   changed leaves with no question, the element still selected, and with a change asks "Sketch
//   Edits Discarded": "Quitting cannot be undone. Are you sure you want to discard edits to Floor?".
// - An owner sends its command by `sendSketch`: the server's refusal comes back to the box
//   (register.failures), the sketch kept.
// Not built yet (each on the sheet): Slope Arrow and Span Direction in the sketch, the polygons, the
// circle, arcs, spline and ellipses (the kernel's outline takes straight lines only for now), Pick
// Lines, Line's Offset and Radius, the error box's More Info and Expand >>, the rest of the model
// greyed while sketching, a picked line's ends dragged, and the flip control on a line of Edit
// Boundary. A picked line keeps its tie to its wall (piece A173): it is sent with the line, the
// server keeps it while the line lies on that face and moves the line with the wall, and Edit
// Boundary gives each line its edge's tie back.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { STEPS_PER_MM, loadGeometry } from '../../core/shapes.js';
import { canEdit, manage, newId } from '../../core/problems.js';
import { hint, queueDraw, snap, toModel } from '../../core/plan.js';
import { nameInStatus, wordsOf } from '../../core/selection.js';
import { showBox } from '../../core/nav2d.js';
import { wallTypes, wallTypesNow } from './wall.js';

const OWNERS = new Map(); // tool ID -> its owner
const EDITS = new Map(); // element kind -> how its boundary is edited ({ kind, label, noun, cmd })
const EDIT_TOOL = 'sketch-edit'; // the tool in use while a placed element's boundary is edited
const MODEL_LINES = '<Sketch> : Model Lines'; // a sketch line under the pointer, as the status bar names it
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
  select: 'Click to select, TAB for alternates, CTRL adds, SHIFT unselects.',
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
  lineOffset: '0', // Line's Offset, in mm
  flip: false, // Space has put Line's offset on the other side
  run: null, // { first, last } the lines of the chain now being drawn, which meet at their corners
  from: null,
  first: null,
  at: null,
  hover: null,
  box: null, // { words, lines } the error box; { ask: true } the discard question
  chained: 0, // lines drawn in the chain now being drawn
  sending: false, // Finish has sent the owner's command and its answer has not come
  sent: null, // { cmd, element } of that command, so its refusal is known
  chosen: new Set(), // the lines picked while no drawing is chosen
  edited: false, // a line was drawn, deleted or flipped since sketch mode began
};

/**
 * An owner of sketch mode: `tool` its tool's ID, `noun` ("Floor"), `tab` its tab's name, `finish(lines, made)`
 * sends its command; optionally `when()` (sketch mode only while it holds), `first` (the drawing chosen first)
 * and `tools()` (its own panels on the tab, after the drawing's options).
 */
function sketching(owner) {
  OWNERS.set(owner.tool, owner);
}

/** The owner of the tool in use, while its sketch mode applies; null otherwise. */
function ownerNow() {
  const owner = OWNERS.get(S.tool);
  return owner && (!owner.when || owner.when()) ? owner : null;
}

const active = () => (SK.owner && ownerNow() === SK.owner ? SK.owner : null);

/** Starts sketch mode for `owner`: its lines (none for a new element), its first drawing chosen (none when it says null). */
function begin(owner) {
  const lines = (owner.lines ?? []).map((line) => ({ ...line, from: [...line.from], to: [...line.to] }));
  const draw = owner.first === undefined ? 'pick-walls' : owner.first;
  Object.assign(SK, { owner, lines, draw, from: null, first: null, at: null, hover: null, box: null, sending: false, sent: null, chosen: new Set(), edited: false, flip: false, run: null });
  // Begun while the ribbon is drawn, after the plan has written the status bar: its prompt once the drawing is done.
  queueMicrotask(changed);
  closeBox();
}

/** Leaves sketch mode with nothing made, and the tool with it. */
function leave() {
  SK.owner = null;
  SK.lines = [];
  OWNERS.delete(EDIT_TOOL);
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

/** The package's plain functions, which no engine changes (sketch_loops, picked_wall_line, sketch_crossing, sketch_offset_line); kept once loaded, for the preview. */
let SHAPES = null;
async function maths() {
  SHAPES ??= (await loadGeometry(null))?.shapes ?? null;
  return SHAPES;
}

// Lines drawn with an offset wait on the package's maths, one after another in the order clicked.
let drawing = Promise.resolve();
let waiting = 0;

// --- Drawing ---

function addLine(from, to) {
  if (same(from, to)) return null;
  const line = { id: newId('sk'), from, to };
  SK.lines.push(line);
  SK.edited = true;
  return line;
}

/** Line's Offset in grid steps, to the left of the way a line is drawn on screen (the right once Space flips it). */
function lineOffset() {
  const steps = toSteps(Number.parseFloat(SK.lineOffset) || 0);
  return SK.flip ? -steps : steps;
}

/** `line` joins the chain `run`. */
function joinRun(run, line) {
  if (!line) return;
  run.first ??= line;
  run.last = line;
}

/**
 * Line's Offset, as the other program's 2027 (read 12 Dec 2026): the line clicked from `from` to `to` lies `offset`
 * to its left on screen (a loop drawn clockwise comes out larger, anticlockwise smaller), meets the chain's last line
 * where they cross, and, closing the loop, the chain's first line too.
 */
async function offsetLine(from, to, offset, closed, run) {
  const shapes = await maths();
  const moved = shapes && JSON.parse(shapes.sketch_offset_line(JSON.stringify([from, to]), BigInt(offset))).line;
  if (!moved) return;
  let [a, b] = moved;
  const meet = (one, other) => JSON.parse(shapes.sketch_crossing(JSON.stringify(one), JSON.stringify(other))).at;
  if (run.last) {
    const at = meet([run.last.from, run.last.to], [a, b]);
    if (at) [run.last.to, a] = [at, at];
  }
  if (closed && run.first && run.first !== run.last) {
    const at = meet([a, b], [run.first.from, run.first.to]);
    if (at) [run.first.from, b] = [at, at];
  }
  joinRun(run, addLine(a, b));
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
    Object.assign(SK, { from: at, first: at, chained: 0, run: { first: null, last: null } });
  } else {
    const [from, closed, offset, run] = [SK.from, same(at, SK.first), lineOffset(), SK.run];
    if (offset || waiting) {
      waiting += 1;
      drawing = drawing
        .then(() => offsetLine(from, at, offset, closed, run))
        .finally(() => {
          waiting -= 1;
          changed();
        });
    } else {
      joinRun(run, addLine(from, at));
    }
    SK.chained += 1;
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

/**
 * The line `piece` gives on its interior side (its exterior when `exterior`), on its core's face
 * (`extend`) or its finish face, `offset` millimetres into the element, in the model's grid steps;
 * null when it cannot be worked out. By default the tool's Extend Into Wall and Offset.
 */
async function pickedLine(piece, exterior, extend = SK.extend, offset = Number.parseFloat(SK.offset) || 0) {
  const shapes = await maths();
  const core = await coreOf(piece);
  if (!shapes || !core) return null;
  const answer = JSON.parse(shapes.picked_wall_line(JSON.stringify(piece.fill.recipe), JSON.stringify(core), exterior, extend, BigInt(toSteps(offset))));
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
  // The line keeps its tie (piece A173): the wall, the side, the face and the offset it was picked with.
  const line = { id: newId('sk'), from: ends[0], to: ends[1], wall: piece.el.id, exterior: false, core: SK.extend, offset: Number.parseFloat(SK.offset) || 0 };
  SK.lines.push(line);
  SK.edited = true;
  await meetJoined(line);
  changed();
}

/** The flip control of a picked line: its line goes to the wall's other side. */
async function flip(id) {
  const line = SK.lines.find((one) => one.id === id);
  const piece = line?.wall && C.elements.get(line.wall);
  if (!piece) return;
  const ends = await pickedLine(piece, !line.exterior, line.core, line.offset);
  if (!ends) return;
  Object.assign(line, { from: ends[0], to: ends[1], exterior: !line.exterior });
  SK.edited = true;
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
  else if (SK.draw === 'pick-walls') pickWallPress(event);
  else choosePress(event);
}

/** No drawing chosen: a click on a line picks it (Ctrl adds it, Shift takes it away); a click on nothing lets go. */
function choosePress(event) {
  const id = event.target?.closest?.('[data-sketch-hit]')?.dataset.sketchHit;
  if (!id) {
    if (!event.ctrlKey && !event.shiftKey) SK.chosen.clear();
  } else if (event.shiftKey) {
    SK.chosen.delete(id);
  } else {
    if (!event.ctrlKey) SK.chosen.clear();
    SK.chosen.add(id);
  }
  changed();
}

/** Delete: the picked lines go. */
function deleteChosen() {
  if (!SK.chosen.size) return;
  SK.lines = SK.lines.filter((line) => !SK.chosen.has(line.id));
  SK.chosen.clear();
  SK.edited = true;
  changed();
}

function changed() {
  $('#hint').innerHTML = hint();
  queueDraw();
}

// --- Finish, Cancel and the box ---

async function finish() {
  const owner = active();
  if (!owner || SK.box || SK.sending) return;
  await drawing;
  const shapes = await maths();
  const loose = SK.lines.map(({ id, from, to }) => ({ id, from, to }));
  const answer = shapes ? JSON.parse(shapes.sketch_loops(JSON.stringify(loose))) : {};
  if (answer.fault) {
    openBox({ words: answer.fault, lines: answer.lines });
    return;
  }
  // A line picked from a wall is sent with its tie (piece A173): the server keeps it while the line lies on that face.
  const lines = SK.lines.map(({ id, from, to, wall, exterior, core, offset }) => ({
    id,
    from: from.map(typed),
    to: to.map(typed),
    ...(wall ? { wall: { element: wall, exterior: Boolean(exterior), core: Boolean(core), offset: `${offset ?? 0} mm` } } : {}),
  }));
  SK.sending = true;
  owner.finish(lines, () => {
    if (active() === owner) leave();
  });
}

/** An owner's Finish: `cmd` sent with `args` (its refusal shown under `where` and in the box), `made` once the server has made it. */
function sendSketch(cmd, args, where, made) {
  SK.sent = { cmd, element: args.element };
  manage(cmd, args, where, () => {
    SK.sent = null;
    made();
    queueDraw();
  });
}

/** A refusal the core tells of (register.failures): the owner's command was turned back, so its words go in the box, the sketch kept. */
function refused({ words, edit }) {
  if (!SK.sent || edit?.cmd !== SK.sent.cmd || edit?.args?.element !== SK.sent.element) return;
  Object.assign(SK, { sent: null, sending: false });
  if (active()) openBox({ words, lines: [] });
}

function cancel() {
  if (!active() || SK.box) return;
  const asks = SK.owner.element ? SK.edited : SK.lines.length > 0;
  if (asks) openBox({ ask: true });
  else leave();
}

function boxHtml() {
  if (SK.box.ask) {
    const noun = SK.owner?.noun ?? 'Floor';
    const [title, what] = SK.owner?.element ? ['Sketch Edits Discarded', `edits to ${noun}`] : ['Sketch Discarded', noun];
    return `<div class="sketch-box" role="alertdialog" aria-label="${title}" data-sketch-box="ask">` +
      `<div class="sketch-box-h">${title}</div>` +
      `<p>Quitting cannot be undone. Are you sure you want to discard ${esc(what)}?</p>` +
      `<div class="sketch-box-f"><button class="btn pri sm" data-act="stacksketchdiscard" data-a="yes">Yes</button>` +
      `<button class="btn sm" data-act="stacksketchdiscard" data-a="no">No</button></div></div>`;
  }
  return `<div class="sketch-box" role="alertdialog" aria-label="Error - cannot be ignored" data-sketch-box="error">` +
    `<div class="sketch-box-h">Error - cannot be ignored</div>` +
    `<p class="sketch-box-words" data-sketch-words>${esc(SK.box.words)}</p>` +
    `<div class="sketch-box-f"><button class="btn sm" data-act="stacksketchshow"${SK.box.lines.length ? '' : ' disabled'}>Show</button></div>` +
    `<div class="sketch-box-f"><button class="btn sm" data-act="stacksketchquit">Quit sketching</button>` +
    `<button class="btn pri sm" data-act="stacksketchcontinue">Continue</button></div></div>`;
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

ACT.stacksketchfinish = () => finish();
ACT.stacksketchcancel = () => cancel();
ACT.stacksketchcontinue = () => {
  closeBox();
  queueDraw();
};
ACT.stacksketchquit = () => {
  closeBox();
  openBox({ ask: true });
};
ACT.stacksketchdiscard = (button) => {
  closeBox();
  if (button.dataset.a === 'yes') leave();
  else queueDraw();
};
ACT.stacksketchshow = () => {
  const shown = SK.lines.filter((line) => SK.box?.lines?.includes(line.id));
  if (!shown.length) return;
  const xs = shown.flatMap((line) => [line.from[0], line.to[0]]).map((v) => v / STEPS_PER_MM);
  const ys = shown.flatMap((line) => [line.from[1], line.to[1]]).map((v) => v / STEPS_PER_MM);
  const pad = Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys), 1000) * 0.25;
  showBox([Math.min(...xs) - pad, Math.min(...ys) - pad], [Math.max(...xs) + pad, Math.max(...ys) + pad]);
};
ACT.stacksketchdraw = (button) => {
  if (!active() || SK.box) return;
  Object.assign(SK, { draw: button.dataset.a, from: null, first: null });
  renderRibbon();
  changed();
};
// Boundary Line: the kind of line drawn; with no drawing chosen (Edit Boundary's start) it chooses Line.
ACT.stacksketchboundary = () => {
  if (!active() || SK.box || SK.draw) return;
  Object.assign(SK, { draw: 'line', from: null, first: null });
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
CHG.sketchlineoffset = (input) => {
  SK.lineOffset = input.value;
  changed();
};

// Esc ends the chain or the rectangle being drawn, then leaves the drawing (the lines can be
// picked), then lets go of what is picked; it never leaves sketch mode. Delete deletes the picked
// lines and nothing else (not the element whose boundary is edited). Space puts Line's offset on the
// other side while a line is drawn with one. The box takes Enter and Esc while it is up.
window.addEventListener(
  'keydown',
  (event) => {
    if (!active() || event.target.closest?.('input,textarea,select')) return;
    const flips = event.key === ' ' && !SK.box && SK.draw === 'line' && SK.from && lineOffset() !== 0;
    const ours = flips || event.key === 'Escape' || event.key === 'Delete' || (event.key === 'Enter' && SK.box);
    if (!ours) return;
    event.stopPropagation();
    event.preventDefault();
    if (SK.box) {
      if (event.key === 'Delete') return;
      if (SK.box.ask) ACT.stacksketchdiscard({ dataset: { a: event.key === 'Enter' ? 'yes' : 'no' } });
      else ACT.stacksketchcontinue();
      return;
    }
    if (event.key === 'Delete') {
      deleteChosen();
      return;
    }
    if (flips) {
      SK.flip = !SK.flip;
      queueDraw();
      return;
    }
    if (SK.from) {
      Object.assign(SK, { from: null, first: null });
    } else if (SK.draw) {
      Object.assign(SK, { draw: null, hover: null });
      nameInStatus(null);
      renderRibbon();
    } else {
      SK.chosen.clear();
    }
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
  if (!SK.draw) {
    const over = event.target.closest?.('[data-sketch-hit]')?.dataset.sketchHit ?? null;
    if (over !== SK.hover) {
      SK.hover = over;
      nameInStatus(over ? MODEL_LINES : null);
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
  // Sized as the plan's other marks: 100 at 1:100 (scale 1), larger as the view's scale is.
  const s = 100 * (scale || 1);
  const tip = (dir) => {
    const [tx, ty] = [mx + nx * dir * 3 * s, my + ny * dir * 3 * s];
    return `M${tx},${ty}L${tx - nx * dir * s + ux * s},${ty - ny * dir * s + uy * s}L${tx - nx * dir * s - ux * s},${ty - ny * dir * s - uy * s}Z`;
  };
  // A double arrow, as the other program's: the two heads joined by a shaft across the line.
  const corner = (along, out) => `${mx + nx * out + ux * along},${my + ny * out + uy * along}`;
  const shaft = `M${corner(s / 4, 2 * s)}L${corner(-s / 4, 2 * s)}L${corner(-s / 4, -2 * s)}L${corner(s / 4, -2 * s)}Z`;
  return `<path class="sketch-flip" data-sketch-flip="${esc(line.id)}" d="${tip(1)}${tip(-1)}${shaft}"/>`;
}

function sketchSvg(scale) {
  // The rest of the model is greyed while sketching, as the other program's (walls can still be picked).
  $('#pv-canvas')?.classList.toggle('sketching', Boolean(active()));
  if (!active()) return '';
  const fault = new Set(SK.box?.lines ?? []);
  let svg = '';
  // The wall under the pointer, lit: a copy of its outline as the plan draws it.
  const body = SK.draw === 'pick-walls' && SK.hover && $(`#pv-canvas g.element[data-id="${CSS.escape(SK.hover)}"] .body`);
  if (body) svg += body.outerHTML.replace(/\s(class|style)="[^"]*"/g, '').replace(/^<(\w+)/, `<$1 class="sketch-hover" data-sketch-hover="${esc(SK.hover)}"`);
  for (const line of SK.lines) {
    let cls = fault.has(line.id) ? 'sketch-line sketch-fault' : 'sketch-line';
    if (SK.chosen.has(line.id)) cls += ' sketch-chosen';
    else if (!SK.draw && SK.hover === line.id) cls += ' sketch-lit';
    svg += `<path class="${cls}" data-sketch-line="${esc(line.id)}" d="${path(line)}"/>`;
    // No drawing chosen, a line is picked by a wider band along it.
    if (!SK.draw) svg += `<path class="sketch-hit" data-sketch-hit="${esc(line.id)}" d="${path(line)}"/>`;
    if (line.wall && !SK.box) svg += flipper(line, scale);
  }
  if (SK.from && SK.at && !same(SK.from, SK.at)) {
    if (SK.draw === 'rectangle') {
      const [[x0, y0], [x1, y1]] = [inMm(SK.from), inMm(SK.at)];
      svg += `<path class="sketch-line sketch-rubber" d="M${x0},${y0}L${x1},${y0}L${x1},${y1}L${x0},${y1}Z"/>`;
    } else {
      // With Line's Offset, the line where it will lie.
      const moved = lineOffset() && SHAPES ? JSON.parse(SHAPES.sketch_offset_line(JSON.stringify([SK.from, SK.at]), BigInt(lineOffset()))).line : null;
      const [from, to] = moved ?? [SK.from, SK.at];
      svg += `<path class="sketch-line sketch-rubber" d="${path({ from, to })}"/>`;
    }
  }
  return svg;
}

function sketchHint() {
  if (!active()) return undefined;
  if (!SK.draw) return PROMPT.select;
  if (SK.draw === 'pick-walls') return PROMPT['pick-walls'];
  if (SK.draw === 'rectangle') return SK.from ? PROMPT['rectangle-end'] : PROMPT.rectangle;
  if (!SK.from) return PROMPT.line;
  // As the other program's status bar, two spaces between its sentences.
  const closes = SK.chained >= 2 && SK.first && !same(SK.from, SK.first);
  const flips = SK.chained >= 1 && lineOffset() !== 0;
  return [PROMPT['line-end'], closes && '(SZ) to close loop.', flips && 'Space Bar toggles offset direction.'].filter(Boolean).join('  ');
}

/** The owner's tab in place of the tool's own: Mode, Draw and the chosen drawing's options. */
function sketchRibbon(config) {
  const owner = ownerNow();
  if (!owner || S.screen !== 'plan') {
    if (SK.owner && SK.owner !== owner) {
      SK.owner = null;
      SK.lines = [];
      closeBox();
    }
    return;
  }
  if (SK.owner !== owner) begin(owner);
  config.contextual = (config.contextual ?? []).filter((one) => one.id !== 'tool' && one.id !== 'sel');
  const options = [];
  if (SK.draw === 'pick-walls') {
    options.push(
      { label: 'Extend Into Wall', check: SK.extend, data: { chg: 'sketchextend', key: 'sketch-extend' }, tip: 'The line runs to the wall’s core face, not its finish face.' },
      { label: 'Offset', input: SK.offset, data: { chg: 'sketchoffset', key: 'sketch-offset' }, tip: 'How far into the element the line lies from the face.' },
    );
  } else if (SK.draw === 'line') {
    options.push(
      { label: 'Offset', input: SK.lineOffset, data: { chg: 'sketchlineoffset', key: 'sketch-line-offset' }, tip: 'How far to the left of the way it is drawn each line lies (Space flips it).' },
      { label: 'Chain', check: SK.chain, data: { chg: 'sketchchain', key: 'sketch-chain' }, tip: 'Each click ends a line and starts the next.' },
    );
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
          { label: 'Cancel Edit Mode', icon: 'x', act: 'stacksketchcancel', tip: 'Leave sketch mode with nothing made.' },
          { label: 'Finish Edit Mode', icon: 'check', act: 'stacksketchfinish', tip: `Make the ${owner.noun.toLowerCase()} from the sketch.` },
        ],
      },
      {
        label: 'Draw',
        items: [
          // On while a drawing is chosen, off with none (Edit Boundary's start), as the other program's.
          { label: 'Boundary Line', icon: 'boundary', act: 'stacksketchboundary', pressed: Boolean(SK.draw), tip: 'The lines drawn are the boundary.' },
          ...DRAWINGS.map(([id, label, icon]) => ({ label, icon, act: 'stacksketchdraw', a: id, pressed: SK.draw === id })),
        ],
      },
      ...(options.length ? [{ label: SK.draw === 'pick-walls' ? 'Set Offset' : 'Options', items: options }] : []),
      ...(owner.tools?.() ?? []),
    ],
  });
}

// --- Edit Boundary ---

/** A kind of element whose boundary is edited in sketch mode: `kind` (el.kind), `label` its tab's ("Floors"), `noun` ("Floor"), `cmd` its boundary command. */
function editing(how) {
  EDITS.set(how.kind, how);
}

/**
 * The lines of the placed element `piece`'s outline: each edge of each loop, named by its edge's
 * ID, in grid steps, with the tie its edge holds to a wall (piece A173), so Edit Boundary sends it back.
 */
function outlineLines(piece) {
  const loops = piece.fill?.recipe?.args?.loops ?? [];
  const ties = piece.el.recipe?.args?.ties ?? {};
  const mm = (stored) => Number(String(stored).split(':').pop()) / STEPS_PER_MM;
  return loops.flatMap((ring) =>
    ring.map((corner, at) => {
      const line = { id: corner.id ?? newId('sk'), from: [...corner.at], to: [...ring[(at + 1) % ring.length].at] };
      const tie = corner.id && ties[corner.id];
      return tie ? { ...line, wall: tie.wall, exterior: tie.exterior, core: tie.core, offset: mm(tie.offset) } : line;
    }),
  );
}

/** Edit Boundary on the element `id`: sketch mode on its own lines, no drawing chosen. */
function editBoundary(id) {
  const piece = C.elements.get(id);
  const how = EDITS.get(piece?.el.kind);
  if (!how || !piece.fill?.recipe?.args?.loops) return;
  if (!canEdit()) {
    say('Open a model in your team’s WIP to change it.');
    return;
  }
  OWNERS.set(EDIT_TOOL, {
    tool: EDIT_TOOL,
    noun: how.noun,
    tab: `${how.label} > Edit Boundary`,
    first: null,
    element: id,
    lines: outlineLines(piece),
    finish: (lines, made) => sendSketch(how.cmd, { element: id, lines }, `${how.kind}:${id}`, made),
  });
  S.tool = EDIT_TOOL;
  S.pend = null;
  refresh();
}
ACT.stacksketchedit = () => editBoundary(S.sel);

/** A selected element whose boundary is edited here: its tab named for its kind ("Modify | Floors"), with Mode: Edit Boundary. */
function editRibbon(config) {
  const how = EDITS.get(C.elements.get(S.sel)?.el.kind);
  const tab = how && S.tool === 'select' && config.contextual?.find((one) => one.id === 'sel' && one.key === `sel:${S.sel}`);
  if (!tab) return;
  tab.label = how.label;
  tab.panels.push({ label: 'Mode', items: [{ label: 'Edit Boundary', icon: 'boundary', act: 'stacksketchedit', tip: `Edit the ${how.noun.toLowerCase()}’s boundary in sketch mode.` }] });
}

// A double-click on such an element in a plan is Edit Boundary, as the other program's default; on
// the chosen one's handles too, which lie over its edges (boundary-grips.js).
document.addEventListener('dblclick', (event) => {
  if (S.screen !== 'plan' || S.tool !== 'select' || !event.target.closest?.('#pv-canvas svg')) return;
  const id = event.target.closest('g.element[data-id]')?.dataset.id ?? event.target.closest('g.bound-grips[data-grips]')?.dataset.grips;
  if (id && EDITS.has(C.elements.get(id)?.el.kind)) editBoundary(id);
});

register.ribbons({ id: 'sketch-mode', order: 1010, ribbon: (config) => sketchRibbon(config) });
register.ribbons({ id: 'sketch-edit', order: 1008, ribbon: (config) => editRibbon(config) });
register.hints({ id: 'sketch-mode', order: 5, hint: () => sketchHint() });
register.layers({ id: 'sketch-mode', order: 55, over: (scale) => sketchSvg(scale) });
register.models({ id: 'sketch-mode', order: 30, forget: () => Object.assign(SK, { owner: null, lines: [], box: null, sent: null }) });
register.failures({ id: 'sketch-mode', order: 10, failure: (failure) => refused(failure) });
register.tools({ id: EDIT_TOOL, discipline: 'sketch', order: 999, press: (event) => sketchPress(event) });

export { SK, editing, sendSketch, sketchPress, sketching, typed };
