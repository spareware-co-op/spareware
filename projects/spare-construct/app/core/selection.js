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
// - With more than one chosen, every one is marked in the plan, the palette counts them by kind, and
//   Delete (the key, or the button) sends `modify.delete` for all of them: one entry of the log, one
//   undo, each deleted by its own kind's command on the server (construct-model's FORMAT.md,
//   "Modify"). The Modify tools send every one of them too (tools/modify/common.js).
//
// What can be chosen is what the plan draws as one: an element (`g.element`, drawn by the core or
// by its kind's tool), and each kind a tool draws with its own mark, which registers that mark
// (core/registry.js, `picks`): a selector and the data attribute holding the ID. Nothing here
// names a kind.
//
// The selection keeps only what the plan still draws: an element deleted, by anyone, leaves it.

import { C, say } from './state.js';
import { entries, register } from './registry.js';
import { canEdit, manage, problem } from './problems.js';
import { drawPlan, toModel } from './plan.js';

/** The command that deletes a selection. */
const DELETE = 'modify.delete';
/** Where a refusal of it is shown: under the palette's count. */
const WHERE = 'selection';
/** How far, in screen pixels, a press moves before it is a box and not a click. */
const DRAG_PX = 4;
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
/** A press in the plan that may become a box: where, and what it does. */
let press = null;
/** While this page sets the selection itself, `select` keeps it. */
let keeping = false;

/** Every kind of mark that can be chosen: the core's elements, then each tool's (register.picks). */
const marks = () => [{ pick: 'g.element[data-id]', key: 'id' }, ...entries('picks')];

/** What is chosen now: the selection, or the one thing `S.sel` names, or nothing. */
function selected() {
  if (!S.sel) return [];
  return C.selection.includes(S.sel) ? C.selection.slice() : [S.sel];
}

/** More than one thing is chosen. */
const many = () => selected().length > 1;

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

/** A mark's kind in words: its element's, else what the mark says, else what its tool registered. */
function kindOf(node, mark) {
  const id = node.dataset[mark.key];
  const el = C.elements.get(id)?.el ?? C.datums?.get(C.model?.id)?.get(id)?.el;
  return el?.kind ?? node.dataset.kind ?? mark.kind ?? 'element';
}

/** Sets what is chosen, `primary` the one the palette and the tools read (by default the last). */
function choose(ids, primary) {
  C.selection = [...new Set(ids)];
  for (const id of [...KINDS.keys()]) if (!C.selection.includes(id)) KINDS.delete(id);
  const one = C.selection.includes(primary) ? primary : (C.selection.at(-1) ?? null);
  keeping = true;
  try {
    select(one);
  } finally {
    keeping = false;
  }
}

/** What `select` does to the selection (core/frame.js): one thing chosen, or none, unless this file chose. */
function followSelect(id) {
  if (keeping) return;
  C.selection = id ? [id] : [];
  KINDS.clear();
}

/** The plan as drawn: what is chosen is marked, and what is no longer drawn leaves the selection. */
function markChosen(canvas, replaced) {
  const ids = selected();
  if (ids.length < 2 || replaced) return;
  const drawn = new Map();
  for (const mark of marks()) {
    for (const node of canvas.querySelectorAll(mark.pick)) {
      if (node.dataset[mark.key]) drawn.set(node.dataset[mark.key], node);
    }
  }
  for (const id of ids) drawn.get(id)?.classList.add('sel-many');
  const kept = ids.filter((id) => drawn.has(id));
  if (kept.length < ids.length) setTimeout(() => choose(kept.filter((id) => selected().includes(id)), S.sel));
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

/** What a box chooses, each mark once: `{ id, kind }`. */
function inBox(box, crossing) {
  const found = new Map();
  const canvas = $('#pv-canvas');
  for (const mark of marks()) {
    for (const node of canvas.querySelectorAll(mark.pick)) {
      const id = node.dataset[mark.key];
      if (id && !found.has(id) && boxed(node, box, crossing)) found.set(id, kindOf(node, mark));
    }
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

/** The ID and kind of a press's mark added, or taken away, as its keys say. */
function changeBy(mode, found, primary) {
  const now = selected();
  if (mode === 'remove') return choose(now.filter((id) => !found.has(id)), S.sel);
  for (const [id, kind] of found) KINDS.set(id, kind);
  if (mode === 'add') return choose([...now.filter((id) => !found.has(id)), ...found.keys()], primary);
  return choose([...found.keys()], primary);
}

// Before every tool's own press in the plan: a press with Ctrl or Shift is this file's alone; a
// plain press on empty paper is still the plan's (it lets go of the selection) and may become a box.
// A press on a selected element's handles (`[data-grips]`, tools/modify/wall-grips.js and
// boundary-grips.js) is the handles' own: their drag is an edit, never a box.
window.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || S.tool !== 'select' || !event.target.closest?.('#pv-canvas svg')) return;
    if (event.target.closest('[data-grips]')) return;
    const mode = event.shiftKey ? 'remove' : event.ctrlKey || event.metaKey ? 'add' : 'replace';
    const hit = markOf(event.target) ?? markOf(document.elementFromPoint(event.clientX, event.clientY));
    if (mode !== 'replace') {
      event.stopPropagation();
      event.preventDefault();
    } else if (hit) {
      return;
    }
    press = { x: event.clientX, y: event.clientY, mode, hit, box: null };
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  if (!press || !$('#pv-canvas svg')) return;
  // The button is up: the press ended where this page did not hear it, so it draws no box.
  if (!(event.buttons & 1)) {
    const drawn = press.box;
    press = null;
    if (drawn) drawPlan();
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
  if (done.mode === 'replace' || !done.hit) return;
  changeBy(done.mode, new Map([[done.hit.id, done.hit.kind]]), done.hit.id);
};
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', () => {
  press = null;
  drawPlan();
});

// --- The palette, Delete and the ribbon ---

/** A chosen thing's kind in words: as it was when chosen, else as the plan draws it now. */
function kindNamed(id) {
  if (KINDS.has(id)) return KINDS.get(id);
  const canvas = $('#pv-canvas');
  for (const mark of marks()) {
    for (const node of canvas?.querySelectorAll(mark.pick) ?? []) if (node.dataset[mark.key] === id) return kindOf(node, mark);
  }
  return 'element';
}

/** The palette while more than one thing is chosen: how many, of each kind, and what to do with them. */
function palette() {
  const ids = selected();
  const counts = new Map();
  for (const id of ids) counts.set(kindNamed(id), (counts.get(kindNamed(id)) ?? 0) + 1);
  const rows = [...counts]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([kind, n]) => `<tr data-selection-kind="${esc(kind)}"><th>${esc(kind)}</th><td>${n}</td></tr>`)
    .join('');
  let html = typeSel('family', 'Multi-select', `<b data-selection-count="${ids.length}">${ids.length} elements</b>`);
  html += `<table class="props" data-selection>${rows}</table>`;
  const off = canEdit() ? '' : ' disabled';
  html += `<div class="pad"><button class="btn sm" data-act="stackdeletemany"${off}>Delete</button> <button class="btn sm" data-act="deselect">Deselect all</button></div>`;
  return html + problem(WHERE);
}

/** Deletes everything chosen in one step; one thing is deleted as its own tool deletes it. */
function deleteChosen() {
  const ids = selected();
  if (ids.length < 2) {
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
 * The selection's tab while more than one thing is chosen: in place of the tab the one the palette
 * reads would have (each kind's tab of its selection has the id `sel`), before the Modify tools add
 * their panel to it.
 */
function ribbon(config) {
  if (!many() || C.readOnly || S.screen !== 'plan' || !config.contextual) return;
  for (let i = config.contextual.length - 1; i >= 0; i -= 1) if (config.contextual[i].id === 'sel') config.contextual.splice(i, 1);
  config.contextual.push({
    id: 'sel',
    key: `sel:many:${selected().length}`,
    group: 'Modify',
    label: 'Multi-select',
    panels: [
      { label: 'Multi-select', items: [{ label: 'Delete', icon: 'del', act: 'stackdeletemany', kbd: 'Delete' }] },
      { label: 'Selection', items: [{ label: 'Deselect', icon: 'x', act: 'deselect' }] },
    ],
  });
}

// What this file plugs into the core with (core/registry.js).
register.layers({ id: 'selection-box', order: 990, over: () => boxSvg() });
register.palettes({ id: 'selection', order: 1, palette: () => (S.tool === 'select' && many() ? palette() : undefined) });
register.ribbons({ id: 'selection', order: 1090, ribbon });

export { deleteChosen, followSelect, many, markChosen, selected };
