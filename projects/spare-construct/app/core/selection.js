// Selecting many elements in the plan (plan job 25.1; note CON-A3-F3-P2-select-many).
//
// The selection is a list of IDs, `C.selection`, in the order they were chosen; the last is `S.sel`,
// the one the page always had, which the palette, the ribbon and each tool's own drawing still read.
// A plain click chooses one thing, as it always did (each tool's own pick, through `select`); here:
//
// - Ctrl (or Cmd) and a click adds what is under the pointer, Shift and a click takes it away.
// - A press on empty paper and a drag draws a box: left to right, a window, which chooses what lies
//   wholly inside it; right to left, a crossing, which chooses what it touches as drawn (each line,
//   outline and area, not only its bounding box). With Ctrl the box adds, with Shift it takes away;
//   with either held it may start on an element.
// - What is under the pointer is lit, and once the pointer rests on it the status bar and a tooltip
//   name it (its category and type as the server reads them, else its kind and name). Tab offers, in
//   turn, each thing under it, the topmost first, and after each the chain it is joined in (walls end
//   to end: register.chains), each named as it is offered; Shift and Tab goes back. A click then
//   chooses what is offered (with Ctrl adds it, with Shift takes it away).
// - A click on nothing, or Esc while the Select tool is in use, lets go of everything chosen.
// - With more than one chosen, every one is marked in the plan, the palette counts them by kind, with
//   a tick per kind that holds that kind aside and brings it back (the filter), and Delete (the key,
//   or the button) sends `modify.delete` for all of them: one entry of the log, one undo, each
//   deleted by its own kind's command on the server (construct-model's FORMAT.md, "Modify"). The
//   Modify tools send every one of them too (tools/modify/common.js).
// - Select all instances: every element of a type chosen, drawn in the view or anywhere in the
//   model. Select previous (Ctrl and the left arrow): what was chosen before the last change.
//
// What can be chosen is what the plan draws as one: an element (`g.element`, drawn by the core or
// by its kind's tool), and each kind a tool draws with its own mark, which registers that mark
// (core/registry.js, `picks`): a selector, the data attribute holding the ID, and the records behind
// the marks if the tool holds them. Nothing here names a kind.
//
// The selection keeps what is chosen whatever the plan shows (an element on another level stays
// chosen), until it is deleted: an element deleted, by anyone, leaves it.
//
// The 3D view chooses into the same selection (core/view3d/pick.js): it hands what it finds to
// `changeBy`, offers what Tab offers with `offersOf`, and names what is under its pointer with
// `wordsOf` and `nameInStatus`, so a click there and a click in the plan are the same choice.

import { C, api, modelUrl, openKey, say } from './state.js';
import { entries, firstAnswer, register } from './registry.js';
import { canEdit, manage, problem } from './problems.js';
import { drawPlan, toModel } from './plan.js';
import { openManage, renderManage } from './dialogs.js';

/** The command that deletes a selection. */
const DELETE = 'modify.delete';
/** Where a refusal of it is shown: under the palette's count. */
const WHERE = 'selection';
/** How far, in screen pixels, a press moves before it is a box and not a click. */
const DRAG_PX = 4;
/** How near the pointer, in screen pixels, a mark is under it, for Tab. */
const NEAR_PX = 3;
/** How long, in ms, the pointer rests on a thing before the status bar and a tooltip name it. */
const REST_MS = 250;
/** What a crossing reads of a line or an outline: a point every so many screen pixels along it. */
const EVERY_PX = 2;
/** The most points read along one line or outline. */
const MOST_POINTS = 4000;
/** What a mark is drawn with, that a box reads: its lines, outlines and areas, never its words. */
const GEOMETRY = 'path,line,polyline,polygon,rect,circle,ellipse';
/** What is drawn round a mark but is not it: the halo of the one chosen, a claim, a grip, a band to press. */
const AROUND = '.halo,.claim,.datum-end,.datum-hit';
/**
 * The parts of a mark that the server's drawing of the open view shows in their place while it is under
 * the plan: they are made transparent then (connect.css, `.dw.drawn`), and a box reads them as drawn.
 */
const SHOWN_UNDER = '.dw.drawn .part, .dw.drawn .layered';

C.selection = [];
/** The kind of each chosen thing, in words, as it was when chosen. */
const KINDS = new Map();
/** What the filter holds aside: the IDs of each kind unticked in the palette, until the selection changes otherwise. */
const HELD = new Map();
/** What was chosen before the last change of the selection (Select previous): ID to kind. */
let previous = new Map();
/** A press in the plan that may become a box: where, and what it does. */
let press = null;
/** While this page sets the selection itself, `select` keeps it. */
let keeping = false;
/** While the selection changes by the filter, or loses what was deleted, what was chosen before is kept. */
let quiet = false;
/** Where the pointer is over the plan, in screen pixels, or null. */
let pointer = null;
/** What Tab offers under the pointer: where, the offers in turn (`{ kinds, primary }`), and the one shown. */
let tabbing = null;
/** What is lit under the pointer: its IDs. */
let lit = [];
/** What each thing is called, as the status bar names it: ID to `{ version, words }`. */
const NAMES = new Map();
/** While the status bar names something: the prompt it showed before, to put back, and the words. */
let naming = null;
/** The wait for the pointer to rest before what is lit is named. */
let resting = 0;

/** Every kind of mark that can be chosen: the core's elements, then each tool's (register.picks). */
const marks = () => [{ pick: 'g.element[data-id]', key: 'id' }, ...entries('picks')];

/** The record behind an ID: an element's, else the one a tool holds behind its mark (register.picks, `records`). */
function recordOf(id) {
  const piece = C.elements.get(id);
  if (piece) return piece.el;
  for (const mark of entries('picks')) {
    const held = mark.records?.()?.get(id);
    if (held) return held.el;
  }
  return null;
}

/** What is chosen now: the selection, or the one thing `S.sel` names, or nothing. */
function selected() {
  if (!S.sel) return [];
  return C.selection.includes(S.sel) ? C.selection.slice() : [S.sel];
}

/** More than one thing is chosen. */
const many = () => selected().length > 1;

/** Whether two lists hold the same IDs. */
const same = (a, b) => a.length === b.length && a.every((id) => b.includes(id));

/** Runs a change of the selection that is not a new choice: what was chosen before and the filter are kept. */
function quietly(change) {
  quiet = true;
  try {
    change();
  } finally {
    quiet = false;
  }
}

/** Keeps what was chosen before a change, with each one's kind, for Select previous. */
function remember(before, after) {
  if (!quiet && before.length && !same(before, after)) previous = new Map(before.map((id) => [id, kindNamed(id)]));
}

/** The mark a node of the plan is part of, the nearest: `{ id, node, kind }`, or null. */
function markOf(target) {
  const all = marks();
  for (let node = target; node && node.id !== 'pv-canvas'; node = node.parentElement) {
    for (const mark of all) {
      if (node.matches?.(mark.pick) && node.dataset[mark.key]) return { id: node.dataset[mark.key], node, kind: kindOf(node, mark) };
    }
  }
  return null;
}

/** A mark's kind in words: its record's, else what the mark says, else what its tool registered. */
function kindOf(node, mark) {
  return recordOf(node.dataset[mark.key])?.kind ?? node.dataset.kind ?? mark.kind ?? 'element';
}

/** Each mark the plan draws, by ID: its nodes and the kind of mark it is. */
function drawnMarks(canvas = $('#pv-canvas')) {
  const drawn = new Map();
  for (const mark of marks()) {
    for (const node of canvas?.querySelectorAll(mark.pick) ?? []) {
      const id = node.dataset[mark.key];
      if (!id) continue;
      if (!drawn.has(id)) drawn.set(id, { nodes: [], mark });
      drawn.get(id).nodes.push(node);
    }
  }
  return drawn;
}

/** Sets what is chosen, `primary` the one the palette and the tools read (by default the last). */
function choose(ids, primary) {
  const before = selected();
  C.selection = [...new Set(ids)];
  remember(before, C.selection);
  if (!quiet) HELD.clear();
  const held = [...HELD.values()].flat();
  for (const id of [...KINDS.keys()]) if (!C.selection.includes(id) && !held.includes(id)) KINDS.delete(id);
  const one = C.selection.includes(primary) ? primary : (C.selection.at(-1) ?? null);
  keeping = true;
  try {
    select(one);
  } finally {
    keeping = false;
  }
  statusBar(); // the count of what is chosen, at its right (register.statusParts, below)
}

/** What `select` does to the selection (core/frame.js): one thing chosen, or none, unless this file chose. */
function followSelect(id) {
  if (keeping) return;
  const next = id ? [id] : [];
  remember(selected(), next);
  C.selection = next;
  KINDS.clear();
  HELD.clear();
}

/** Lights what is under the pointer (`lit`), as the plan draws it now, while the Select tool is in use. */
function lightUp(canvas = $('#pv-canvas'), drawn = null) {
  for (const node of canvas?.querySelectorAll('.sel-hover') ?? []) node.classList.remove('sel-hover');
  if (!lit.length || S.tool !== 'select') return;
  const now = drawn ?? drawnMarks(canvas);
  for (const id of lit) for (const node of now.get(id)?.nodes ?? []) node.classList.add('sel-hover');
}

/** Lights `ids`, and nothing else; once the pointer rests on them they are named. */
function light(ids) {
  if (same(ids, lit)) return;
  lit = ids;
  lightUp();
  // What named the last thing lit goes at once; the next is named once the pointer rests on it.
  clearTimeout(resting);
  nameInStatus(null);
  if (ids.length) resting = setTimeout(() => nameLit(ids), REST_MS);
}

// --- Naming what is under the pointer ---

const capital = (words) => words.charAt(0).toUpperCase() + words.slice(1);

/**
 * What one thing is called: an element's category and type as the server reads them (its
 * parameters, as the palette reads them), else its kind and its name. Asked once for each version of
 * the element's record and of the types and parameters. `kind` is given for an element the page does
 * not hold (one the 3D view shows on another level), which the server is asked about too.
 */
async function wordsFor(id, kind = null) {
  const piece = C.elements.get(id);
  const version = `${openKey()}/${piece?.hash ?? ''}/${C.paramsEpoch}`;
  const known = NAMES.get(id);
  if (known?.version === version) return known.words;
  let words = '';
  if ((piece || kind) && C.model) {
    try {
      const view = await api(`${modelUrl(C.model.id)}/parameters/${encodeURIComponent(id)}`);
      words = [view.category?.name, view.type?.name].filter(Boolean).join(' : ');
    } catch {
      // Named by its kind and name, below.
    }
  }
  if (!words) words = [capital(kind ?? kindNamed(id)), recordOf(id)?.name].filter(Boolean).join(' : ');
  NAMES.set(id, { version, words });
  return words;
}

/** The words for what is lit, `ids`: one thing, or a chain led by the first (of `kind`, when the page does not hold it). */
async function wordsOf(ids, kind = null) {
  const first = await wordsFor(ids[0], kind);
  return ids.length > 1 ? `${first}, and the chain it is joined in: ${ids.length} in all` : first;
}

/** Names what is lit, `ids`, if it is still lit when the words come. */
async function nameLit(ids) {
  const words = await wordsOf(ids);
  if (same(ids, lit)) nameInStatus(words);
}

/**
 * The status bar's prompt and a tooltip over `surface` (the plan, or the 3D view) say `words`; null
 * puts the prompt back, unless something else has written there since.
 */
function nameInStatus(words, surface = $('#pv-canvas')) {
  const prompt = $('#hint');
  const canvas = surface;
  if (words === null) {
    if (naming && prompt?.textContent === naming.words) prompt.innerHTML = naming.prompt;
    naming = null;
    canvas?.removeAttribute('title');
    return;
  }
  if (!naming || prompt?.textContent !== naming.words) naming = { prompt: prompt?.innerHTML ?? '', words };
  naming.words = words;
  if (prompt) prompt.textContent = words;
  canvas?.setAttribute('title', words);
}

/** The plan as drawn: what is chosen is marked, and what is under the pointer lit. */
function markChosen(canvas, replaced) {
  const ids = selected();
  if (replaced || (ids.length < 2 && !lit.length)) return;
  const drawn = drawnMarks(canvas);
  lightUp(canvas, drawn);
  if (ids.length < 2) return;
  for (const id of ids) for (const node of drawn.get(id)?.nodes ?? []) node.classList.add('sel-many');
}

/** An entry of the open model's log (register.logs): what it deleted leaves the selection, the filter and what was chosen before. */
function forgetDeleted(entry) {
  const gone = new Set(entry.changes.filter((change) => !change.after).map((change) => change.piece));
  if (!gone.size) return;
  for (const id of gone) previous.delete(id);
  for (const [kind, held] of [...HELD]) {
    const kept = held.filter((id) => !gone.has(id));
    if (kept.length) HELD.set(kind, kept);
    else HELD.delete(kind);
  }
  // After the entry is taken: the selection is changed as the page draws again.
  setTimeout(() => {
    const now = selected();
    if (now.length > 1 && now.some((id) => gone.has(id))) quietly(() => choose(now.filter((id) => !gone.has(id)), S.sel));
  });
}

/** The open model closes: nothing of it stays chosen, lit, offered or held. */
function forgetModel() {
  C.selection = [];
  KINDS.clear();
  HELD.clear();
  previous = new Map();
  press = null;
  tabbing = null;
  lit = [];
  NAMES.clear();
  clearTimeout(resting);
  nameInStatus(null);
}

// --- Window and crossing ---

/** A rectangle of the screen from two points. */
const rectOf = (a, b) => ({ left: Math.min(a.x, b.x), right: Math.max(a.x, b.x), top: Math.min(a.y, b.y), bottom: Math.max(a.y, b.y) });
const holds = (box, x, y) => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
const meets = (box, r) => r.left <= box.right && r.right >= box.left && r.top <= box.bottom && r.bottom >= box.top;
const within = (box, r) => r.left >= box.left && r.right <= box.right && r.top >= box.top && r.bottom <= box.bottom;

/** Whether a paint draws anything. */
const paints = (paint) => paint && paint !== 'none' && paint !== 'transparent' && !/rgba\([^)]*,\s*0\)$/.test(paint);

/** What of a mark a box reads: each line, outline or area it shows. */
function partsOf(node) {
  return [...node.querySelectorAll(GEOMETRY)].filter((part) => {
    if (part.matches(AROUND) || part.closest('text')) return false;
    const style = getComputedStyle(part);
    if (style.display === 'none' || style.visibility === 'hidden') return false;
    return part.matches(SHOWN_UNDER) || paints(style.fill) || paints(style.stroke);
  });
}

/** Whether what `part` draws touches the screen rectangle `box`. */
function partTouches(part, box) {
  const bounds = part.getBoundingClientRect();
  if (!meets(box, bounds)) return false;
  if (within(box, bounds)) return true;
  const ctm = part.getScreenCTM();
  if (!ctm) return false;
  // The box inside what the part fills.
  const back = ctm.inverse();
  for (const [x, y] of [[box.left, box.top], [box.right, box.top], [box.left, box.bottom], [box.right, box.bottom]]) {
    if (part.isPointInFill?.(new DOMPoint(x, y).matrixTransform(back))) return true;
  }
  // Or a point of its outline in the box.
  const length = part.getTotalLength?.() ?? 0;
  const scale = Math.hypot(ctm.a, ctm.b) || 1;
  const n = Math.min(MOST_POINTS, Math.max(1, Math.ceil((length * scale) / EVERY_PX)));
  for (let i = 0; i <= n; i += 1) {
    const point = part.getPointAtLength((length * i) / n).matrixTransform(ctm);
    if (holds(box, point.x, point.y)) return true;
  }
  return false;
}

/** Whether a mark is chosen by `box`: wholly inside it (a window), or touching it (a crossing). */
function boxed(node, box, crossing) {
  const parts = partsOf(node);
  if (!parts.length) {
    const bounds = node.getBoundingClientRect();
    return crossing ? meets(box, bounds) : within(box, bounds);
  }
  if (crossing) return parts.some((part) => partTouches(part, box));
  return parts.every((part) => within(box, part.getBoundingClientRect()));
}

/** What a box chooses, each mark once: ID to kind. */
function inBox(box, crossing) {
  const found = new Map();
  for (const [id, { nodes, mark }] of drawnMarks()) {
    const node = nodes.find((one) => boxed(one, box, crossing));
    if (node) found.set(id, kindOf(node, mark));
  }
  return found;
}

/** The box being drawn, over the plan (register.layers): solid for a window, dashed for a crossing. */
function boxSvg() {
  if (!press?.box) return '';
  const { from, to, crossing } = press.box;
  const [x, y] = [Math.min(from.x, to.x), Math.min(from.y, to.y)];
  const [w, h] = [Math.abs(to.x - from.x), Math.abs(to.y - from.y)];
  return `<rect class="sel-box ${crossing ? 'crossing' : 'window'}" x="${x}" y="${y}" width="${w}" height="${h}" pointer-events="none"/>`;
}

/** Adds what was found (ID to kind), takes it away, or chooses it alone, as the press's keys say. */
function changeBy(mode, found, primary) {
  const now = selected();
  if (mode === 'remove') return choose(now.filter((id) => !found.has(id)), S.sel);
  for (const [id, kind] of found) KINDS.set(id, kind);
  if (mode === 'add') return choose([...now.filter((id) => !found.has(id)), ...found.keys()], primary);
  return choose([...found.keys()], primary);
}

// --- What is under the pointer: hover and Tab ---

/** What is under a point of the screen, the topmost first: `{ id, kind }` of each mark drawn within NEAR_PX of it. */
function under(x, y) {
  const box = { left: x - NEAR_PX, right: x + NEAR_PX, top: y - NEAR_PX, bottom: y + NEAR_PX };
  const found = [];
  for (const [id, { nodes, mark }] of drawnMarks()) {
    const node = nodes.find((one) => meets(box, one.getBoundingClientRect()) && boxed(one, box, true));
    if (node) found.push({ id, node, kind: kindOf(node, mark) });
  }
  // What is drawn later is drawn over: it comes first.
  return found.sort((a, b) => (a.node.compareDocumentPosition(b.node) & Node.DOCUMENT_POSITION_FOLLOWING ? 1 : -1));
}

/** The chain an element is joined in, itself among them (register.chains, the first answer), when it is more than itself. */
function chainOf(id) {
  const chain = firstAnswer('chains', (entry) => entry.chain(id));
  return Array.isArray(chain) && new Set(chain).size > 1 ? [...new Set(chain)] : null;
}

/** What Tab offers under a point of the plan, in turn: each thing under it, and after each the chain it is joined in. */
const offers = (x, y) => offersOf(under(x, y));

/**
 * What Tab offers for `found` (`{ id, kind }` of each thing under the pointer, the nearest first), in
 * turn: each thing, and after each the chain it is joined in: `{ kinds, primary }` each.
 */
function offersOf(found) {
  const list = [];
  const offer = (kinds, primary) => {
    if (!list.some((one) => same([...one.kinds.keys()], [...kinds.keys()]))) list.push({ kinds, primary });
  };
  for (const { id, kind } of found) {
    offer(new Map([[id, kind]]), id);
    const chain = chainOf(id);
    if (chain) offer(new Map(chain.map((other) => [other, other === id ? kind : kindNamed(other)])), id);
  }
  return list;
}

/** The pointer over the plan: what is under it is lit, unless Tab is offering something there. */
function hover(event) {
  const over = S.screen === 'plan' && S.tool === 'select' && event.target.closest?.('#pv-canvas svg');
  if (!over) {
    pointer = null;
    tabbing = null;
    light([]);
    return;
  }
  pointer = { x: event.clientX, y: event.clientY };
  if (tabbing && Math.hypot(pointer.x - tabbing.at.x, pointer.y - tabbing.at.y) <= DRAG_PX) return;
  tabbing = null;
  const hit = markOf(document.elementFromPoint(pointer.x, pointer.y) || event.target);
  light(hit ? [hit.id] : []);
}

// Tab over the plan, while no control has the keyboard (a control keeps Tab to move on from it).
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Tab' || event.ctrlKey || event.altKey || event.metaKey || !pointer) return;
  const free = event.target === document.body || event.target === document.documentElement || event.target.closest?.('#pv-canvas');
  if (S.screen !== 'plan' || S.tool !== 'select' || !free) return;
  event.preventDefault();
  if (!tabbing) {
    const list = offers(pointer.x, pointer.y);
    if (!list.length) return;
    tabbing = { at: pointer, list, index: 0 };
  }
  const n = tabbing.list.length;
  tabbing.index = (tabbing.index + (event.shiftKey ? n - 1 : 1)) % n;
  const offered = tabbing.list[tabbing.index];
  // The one the offer is led by first, so the status bar names it.
  const ids = [offered.primary, ...[...offered.kinds.keys()].filter((id) => id !== offered.primary)];
  light(ids);
  clearTimeout(resting);
  nameLit(ids);
});

// Esc lets go of everything chosen while the Select tool is in use, once nothing else has taken it: one
// Esc does one thing. It is read before every other listener (so the Esc that ends a tool, after which
// the Select tool is in use, does not also let go) and acted on after all of them, on the window, unless
// one took it: a mode that ends on Esc (a palette's pick of a chosen element's sides, a line being
// drawn) says so with `preventDefault`. Not while a dialog is open or a control has the keyboard: Esc
// is theirs.
let escToLetGo = null;
window.addEventListener(
  'keydown',
  (event) => {
    if (event.key !== 'Escape') return;
    const free = S.tool === 'select' && selected().length;
    const theirs = event.target.closest?.('input,textarea,select') || document.querySelector('[role="dialog"]:not([hidden]), dialog[open]');
    escToLetGo = free && !theirs ? event : null;
  },
  true,
);
window.addEventListener('keydown', (event) => {
  if (event !== escToLetGo) return;
  escToLetGo = null;
  if (!event.defaultPrevented) choose([], null);
});

// Before every tool's own press in the plan: a press with Ctrl or Shift, or on what Tab offers, is
// this file's alone; a plain press on empty paper is still the plan's (it lets go of the selection)
// and may become a box.
// A plain press on a selected element's handles (`[data-grips]`, tools/modify/wall-grips.js and
// boundary-grips.js, shown while one thing is chosen) is the handles' own: their drag is an edit,
// never a box.
window.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select' || !event.target.closest?.('#pv-canvas svg')) return;
    if (!event.shiftKey && !event.ctrlKey && !event.metaKey && event.target.closest('[data-grips]')) return;
    const mode = event.shiftKey ? 'remove' : event.ctrlKey || event.metaKey ? 'add' : 'replace';
    const near = tabbing && Math.hypot(event.clientX - tabbing.at.x, event.clientY - tabbing.at.y) <= DRAG_PX;
    const offered = near ? tabbing.list[tabbing.index] : null;
    tabbing = null;
    const mark = offered ? null : (markOf(event.target) ?? markOf(document.elementFromPoint(event.clientX, event.clientY)));
    const hit = offered ?? (mark && { kinds: new Map([[mark.id, mark.kind]]), primary: mark.id });
    const mine = mode !== 'replace' || Boolean(offered);
    if (mine) {
      event.stopPropagation();
      event.preventDefault();
    } else if (hit) {
      return;
    }
    press = { x: event.clientX, y: event.clientY, mode, hit, mine, box: null };
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  if (!press) {
    hover(event);
    return;
  }
  if (!$('#pv-canvas svg')) return;
  // The button is up: the press ended where this page did not hear it, so it draws no box.
  if (!(event.buttons & 1)) {
    const drawn = press.box;
    press = null;
    if (drawn) drawPlan();
    hover(event);
    return;
  }
  if (!press.box && Math.hypot(event.clientX - press.x, event.clientY - press.y) < DRAG_PX) return;
  press.box = { from: toModel({ clientX: press.x, clientY: press.y }), to: toModel(event), crossing: event.clientX < press.x };
  drawPlan();
});
const letGo = (event) => {
  const done = press;
  press = null;
  if (!done) return;
  if (done.box) {
    const box = rectOf({ x: done.x, y: done.y }, { x: event.clientX, y: event.clientY });
    const found = inBox(box, event.clientX < done.x);
    changeBy(done.mode, found, S.sel);
    drawPlan();
    return;
  }
  // A plain click: the plan's own. A click with a key on nothing keeps the selection.
  if (!done.mine || !done.hit) return;
  changeBy(done.mode, done.hit.kinds, done.hit.primary);
};
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', () => {
  press = null;
  drawPlan();
});

// --- Select all instances, select previous ---

/** The type an element is of (its `@type`), or null. */
const typeOf = (id) => recordOf(id)?.props?.['@type'] ?? null;

/**
 * Chooses every element of a type chosen: those drawn in this view (`view`), or every one in the
 * model, on every level, as the server lists the elements of a kind and a type (`model`).
 */
async function instances(where) {
  const chosen = selected().filter(typeOf);
  if (!chosen.length) {
    say('Choose an element of a type first: then every element of that type is chosen.');
    return;
  }
  const found = new Map();
  if (where === 'view') {
    const types = new Set(chosen.map(typeOf));
    const drawn = drawnMarks();
    for (const id of drawn.keys()) if (types.has(typeOf(id))) found.set(id, kindNamed(id, drawn));
  } else {
    const model = C.model?.id;
    const asked = new Map(chosen.map((id) => [`${encodeURIComponent(recordOf(id).kind)}/type/${encodeURIComponent(typeOf(id))}`, recordOf(id).kind]));
    try {
      for (const [path, kind] of asked) {
        const seen = await api(`${modelUrl(model)}/kind/${path}`);
        for (const id of Object.keys(seen.pieces)) found.set(id, kind);
      }
    } catch (error) {
      say(`The elements of that type couldn’t be read: ${error.message}`);
      return;
    }
    if (C.model?.id !== model) return; // another model opened meanwhile
  }
  changeBy('replace', found, S.sel);
}
ACT.stackselectinview = () => instances('view');
ACT.stackselectinmodel = () => instances('model');

/** Chooses again what was chosen before the last change (what was deleted since has left it). */
function choosePrevious() {
  if (!previous.size) {
    say('Nothing was chosen before.');
    return;
  }
  changeBy('replace', previous, [...previous.keys()].at(-1));
}
ACT.stackselectprevious = choosePrevious;

document.addEventListener('keydown', (event) => {
  if (event.key !== 'ArrowLeft' || !(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
  if (!['plan', '3d'].includes(S.screen) || event.target.closest?.('input,textarea,select')) return;
  event.preventDefault();
  choosePrevious();
});

// --- The palette, Delete and the ribbon ---

/** A chosen thing's kind in words: as it was when chosen, else its record's, else as the plan draws it now. */
function kindNamed(id, drawn = null) {
  const known = KINDS.get(id) ?? recordOf(id)?.kind;
  if (known) return known;
  const mark = (drawn ?? drawnMarks()).get(id);
  return mark ? kindOf(mark.nodes[0], mark.mark) : 'element';
}

/** The palette while more than one thing is chosen: how many, of each kind with its tick, and what to do with them. */
function palette() {
  const ids = selected();
  const drawn = drawnMarks();
  const counts = new Map();
  for (const id of ids) {
    const kind = kindNamed(id, drawn);
    counts.set(kind, (counts.get(kind) ?? 0) + 1);
  }
  for (const [kind, held] of HELD) counts.set(kind, held.length);
  const rows = [...counts]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([kind, n]) => {
      const on = HELD.has(kind) ? '' : ' checked';
      const tick = `<input type="checkbox" data-chg="stackselectionfilter" data-kind="${esc(kind)}"${on} aria-label="Keep each ${esc(kind)} chosen">`;
      return `<tr data-selection-kind="${esc(kind)}"><th><label>${tick} ${esc(kind)}</label></th><td>${n}</td></tr>`;
    })
    .join('');
  let html = typeSel('family', 'Multi-select', `<b data-selection-count="${ids.length}">${ids.length} elements</b>`);
  html += `<table class="props" data-selection>${rows}</table>`;
  const off = canEdit() ? '' : ' disabled';
  html += `<div class="pad"><button class="btn sm" data-act="stackdeletemany"${off}>Delete</button> <button class="btn sm" data-act="deselect">Deselect all</button></div>`;
  return html + problem(WHERE);
}

// The filter: a kind unticked is held aside, and ticked again it is chosen again.
CHG.stackselectionfilter = (input) => {
  const kind = input.dataset.kind;
  const now = selected();
  if (input.checked) {
    const back = HELD.get(kind) ?? [];
    HELD.delete(kind);
    quietly(() => choose([...now, ...back], S.sel));
    return;
  }
  const out = now.filter((id) => kindNamed(id) === kind);
  if (out.length === now.length) {
    input.checked = true;
    say('One kind at least stays chosen: Deselect all lets go of everything.');
    return;
  }
  HELD.set(kind, out);
  quietly(() => choose(now.filter((id) => !out.includes(id)), S.sel));
};

/**
 * Deletes everything chosen in one step. One thing the page holds or the plan draws is deleted as its
 * own tool deletes it; one it does not (an element of another level, chosen in the 3D view) is sent as
 * a selection of one, which the server deletes by its own kind's command.
 */
function deleteChosen() {
  const ids = selected();
  if (!ids.length) return;
  if (ids.length === 1 && (recordOf(ids[0]) || drawnMarks().has(ids[0]))) {
    ACT.stackdelete();
    return;
  }
  if (!canEdit()) {
    say('Open a model in your team’s WIP to change it.');
    return;
  }
  manage(DELETE, { elements: ids }, WHERE, () => {
    if (ids.includes(S.sel)) choose([], null);
  });
}
ACT.stackdeletemany = deleteChosen;

/**
 * The ribbon: Select previous on the Modify tab; while more than one thing is chosen, the selection's
 * tab in place of the tab the one the palette reads would have (each kind's tab of its selection has
 * the id `sel`), before the Modify tools add their panel to it; and on the selection's tab, Select all
 * instances when an element of a type is chosen.
 */
function ribbon(config) {
  const panel = config.tabs?.find((tab) => tab.id === 'mod')?.panels.find((one) => one.label === 'Select');
  panel?.items.push({ label: 'Previous', icon: 'select', act: 'stackselectprevious', kbd: 'Ctrl ←', tip: 'Choose again what was chosen before.', disabled: !C.model || !previous.size });
  if (C.readOnly || S.screen !== 'plan' || !config.contextual) return;
  if (many()) {
    for (let i = config.contextual.length - 1; i >= 0; i -= 1) if (config.contextual[i].id === 'sel') config.contextual.splice(i, 1);
    config.contextual.push({
      id: 'sel',
      key: `sel:many:${selected().length}`,
      group: 'Modify',
      label: 'Multi-Select',
      panels: [
        { label: 'Multi-select', items: [{ label: 'Delete', icon: 'del', act: 'stackdeletemany', kbd: 'Delete' }] },
        { label: 'Selection', items: [{ label: 'Filter', icon: 'filter', act: 'stackselectionfilterdialog', tip: 'Keep only the categories ticked of what is chosen.' }, { label: 'Deselect', icon: 'x', act: 'deselect' }] },
      ],
    });
  }
  const tab = config.contextual.find((one) => one.id === 'sel');
  if (!tab || !selected().some(typeOf)) return;
  tab.panels.push({
    label: 'Select all instances',
    items: [
      { label: 'In view', icon: 'select', act: 'stackselectinview', tip: 'Choose every element of the same type drawn in this view.' },
      { label: 'In model', icon: 'select', act: 'stackselectinmodel', tip: 'Choose every element of the same type in the model, on every level.' },
    ],
  });
}

// --- The right-click menu, the count on the status bar and the Filter dialog ---
// (01-the-page.md section 4: line 5, Select All Instances on the right-click menu and SA; line 6, the
// count at the right of the status bar and the Filter dialog; line 7, Select Previous on the menu.)

const inAView = () => Boolean(C.model) && ['plan', '3d'].includes(S.screen);

/** The right-click menu's selection entries: Select Previous; with something chosen, as on an element
 *  in the real menu, Select All Instances (greyed unless one has a type; Visible in View reads the
 *  plan's drawing, so not in 3D yet) and Delete. */
function menuItems() {
  if (!inAView()) return undefined;
  const items = [{ label: 'Select Previous', act: 'stackselectprevious', disabled: !previous.size }];
  if (!selected().length) return items;
  const typed = selected().some(typeOf);
  items.push(
    {
      label: 'Select All Instances',
      disabled: !typed,
      items: [
        { label: 'Visible in View', act: 'stackselectinview', disabled: !typed || S.screen !== 'plan' },
        { label: 'In Entire Project', act: 'stackselectinmodel', disabled: !typed },
      ],
    },
    { label: 'Delete', run: deleteChosen },
  );
  return items;
}

/** The count of what is chosen (":0" with nothing); a press opens the Filter dialog while something is. */
function countHtml() {
  if (!inAView()) return '';
  const n = selected().length;
  const off = n ? '' : ' disabled';
  return `<button type="button" class="st-filter" data-act="stackselectionfilterdialog" data-selection-total="${n}" title="Filter" aria-label="Filter: ${n} chosen"${off}><span aria-hidden="true">&#x29E9;</span>:${n}</button>`;
}

/** The category a chosen thing is named by: the first part of what the status bar calls it (category : type). */
const categoryOf = (words) => words.split(' : ')[0] || 'Element';

ACT.stackselectionfilterdialog = () => {
  if (selected().length) openManage('selection-filter');
};

/** The Filter dialog: each category of what is chosen with its count and a tick, all ticked at first. */
function filterHtml(m) {
  m.form.off ??= new Set();
  const off = m.form.off;
  const rows = m.data.counts
    .map(([category, n]) => {
      const tick = off.has(category) ? '' : ' checked';
      return `<tr data-filter-category="${esc(category)}"><td><label><input type="checkbox" data-chg="stackfiltertick" data-category="${esc(category)}"${tick}> ${esc(category)}</label></td><td class="num">${n}</td></tr>`;
    })
    .join('');
  const total = m.data.counts.reduce((sum, [category, n]) => sum + (off.has(category) ? 0 : n), 0);
  const all = off.size === 0 ? ' disabled' : '';
  const none = off.size === m.data.counts.length ? ' disabled' : '';
  return (
    `<table class="props" data-filter-dialog><thead><tr><th>Category</th><th>Count</th></tr></thead><tbody>${rows}</tbody></table>` +
    `<div class="pad"><button class="btn sm" data-act="stackfiltercheckall"${all}>Check All</button> <button class="btn sm" data-act="stackfilterchecknone"${none}>Check None</button></div>` +
    `<p class="small" data-filter-total="${total}">Total Selected Items: ${total}</p>`
  );
}

const filterOpen = () => (C.manage?.which === 'selection-filter' && C.manage.data ? C.manage : null);
/** The dialog drawn again, and its Apply (in its footer, as the real one's) greyed until a tick changes. */
function filterRedraw(m) {
  renderManage();
  const apply = document.querySelector('#dlg [data-act="stackfilterapply"]');
  if (apply) apply.disabled = !m.form.changed;
}
CHG.stackfiltertick = (input) => {
  const m = filterOpen();
  if (!m) return;
  if (input.checked) m.form.off.delete(input.dataset.category);
  else m.form.off.add(input.dataset.category);
  m.form.changed = true;
  filterRedraw(m);
};
ACT.stackfiltercheckall = () => {
  const m = filterOpen();
  if (!m) return;
  m.form.off.clear();
  m.form.changed = true;
  filterRedraw(m);
};
ACT.stackfilterchecknone = () => {
  const m = filterOpen();
  if (!m) return;
  m.form.off = new Set(m.data.counts.map(([category]) => category));
  m.form.changed = true;
  filterRedraw(m);
};
/** Keeps chosen only what is of a category ticked (none ticked: nothing stays chosen). */
function keepTicked(m) {
  const kept = m.data.named.filter(([, category]) => !m.form.off.has(category)).map(([id]) => id);
  changeBy('replace', new Map(kept.map((id) => [id, kindNamed(id)])), S.sel);
}
// OK keeps the ticked and closes; Apply keeps them and lists what is chosen then, with Apply greyed again.
ACT.stackfilterok = () => {
  const m = filterOpen();
  if (!m) return;
  ACT.dgclose();
  keepTicked(m);
};
ACT.stackfilterapply = async () => {
  const m = filterOpen();
  if (!m?.form.changed) return;
  keepTicked(m);
  m.data = await filterLoad();
  m.form = { off: new Set(), changed: false };
  if (filterOpen() === m) filterRedraw(m);
};

register.menus({ id: 'selection', order: 20, items: menuItems });
register.shortcuts({ id: 'select-all-instances', label: 'Select all instances in entire project', keys: ['SA'], run: () => instances('model'), when: inAView });
register.statusParts({ id: 'selection-count', order: 100, html: countHtml });
/** Each chosen thing's category, as the status bar names it, counted by category in name order. */
async function filterLoad() {
  const named = await Promise.all(selected().map(async (id) => [id, categoryOf(await wordsFor(id))]));
  const counts = new Map();
  for (const [, category] of named) counts.set(category, (counts.get(category) ?? 0) + 1);
  return { named, counts: [...counts].sort(([a], [b]) => a.localeCompare(b)) };
}
register.dialogs({
  id: 'selection-filter',
  title: 'Filter',
  load: filterLoad,
  html: filterHtml,
  foot: '<button class="btn pri" data-act="stackfilterok">OK</button> <button class="btn" data-act="dgclose">Cancel</button> <button class="btn" data-act="stackfilterapply" disabled>Apply</button>',
});

// What this file plugs into the core with (core/registry.js).
register.layers({ id: 'selection-box', order: 990, over: () => boxSvg() });
register.palettes({ id: 'selection', order: 1, palette: () => (S.tool === 'select' && many() ? palette() : undefined) });
register.ribbons({ id: 'selection', order: 1090, ribbon });
register.logs({ id: 'selection', entry: forgetDeleted });
register.models({ id: 'selection', forget: forgetModel });

export {
  DRAG_PX, REST_MS, changeBy, deleteChosen, followSelect, kindNamed, many, markChosen, nameInStatus, offersOf, selected,
  wordsOf,
};
