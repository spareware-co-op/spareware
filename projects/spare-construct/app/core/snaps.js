// Object snaps: where a pick lands while drawing, placing, dragging or measuring in the plan (plan
// job 25.2; construct-standard 01-the-page.md section 7 line 1, 00-the-bar.md part C).
//
// construct-snap, built into the browser's geometry package (`snap_kinds`, `SnapScene`,
// `snap_increment`), does the finding: every snap within reach of the pointer, exactly, in grid
// steps (1/6,400 mm), one a place, best first. This file hands it the open view's items, asks it as
// the pointer moves, draws the best snap's mark with its name beside it, and keeps the person's
// settings. Each kind of element gives its own items (register.snapItems, in its tool's own file);
// an element no entry answers for gives the outline the plan draws it with, its wall line or arc
// when it is a wall, and the point it stands at otherwise.
//
// A tool asks `snapped(at, { from, before, first, skip })` with the pointer in model millimetres
// (`toModel`): the best snap's point; with none in reach, where the length and angle increments
// from the last point (`from`; `before` the point before it, for angles from the last segment)
// take the pointer; with no last point, the pointer itself on the nearest grid step (the first
// point is free). `first` is the first point of a chain being sketched, which the close snap
// returns to; `skip` an element being dragged, which is not snapped to. The answer is millimetres,
// exact to a grid step: `typedMm` sends them to the server unrounded. As the pointer moves over
// the plan while a tool runs, this file asks the same, from where the tool says it picks from
// (register.snapItems `from()`), so the mark shows before the click; a tool that asks on its own
// as the pointer moves asks after this file, and its answer is the one drawn.
//
// Two letters typed while a tool runs make one kind the only snap for the next pick (each kind's
// keys: se end, sm middle, ...); so turns snaps off for the next pick, ss turns the override off.
// Tab steps through the snaps offered where the pointer stands; Shift holds the next point across
// or up the plan from the last. The Snaps dialog (Manage > Settings > Snaps, act `stacksnaps`)
// turns snaps off, each kind on and off, and sets the length and angle increments; the settings
// are kept in this browser.

import { entries, firstAnswer, register } from './registry.js';
import { C, say } from './state.js';
import { ARC, LAYERED, loadGeometry, placementOf, steps } from './shapes.js';
import { STEPS_PER_MM } from './placement.js';
import { queueDraw, toModel } from './plan.js';

/** How near the pointer, in screen pixels, a snap is offered. */
const REACH_PX = 10;
/** The size a mark is drawn at: its box, -8 to 8 each way, in screen pixels. */
const MARK_PX = 1;
/** How long two letters may be apart and still be read as one override, in milliseconds. */
const KEYS_MS = 1500;
/** Angle units in a degree (construct-params' `Angle`). */
const UNITS_PER_DEGREE = 9_000_000;
/** Where the settings are kept in this browser. */
const SETTINGS = 'spare.snaps.v1';

const S_ = {
  package: null, // the geometry package once loaded: its snap functions
  loading: null,
  kinds: [], // every kind, best rank first: { id, name, keys, rank, glyph }
  defaults: null, // the crate's default ladders: { lengths: [steps], angles: [units] }
  minPixels: 10,
  scene: null, // the open view's SnapScene
  items: [], // what it was made of: the items, in the order the crate numbers them
  made: new WeakMap(), // piece -> { el, shape, fill, items } the items were last read from
  count: 0, // how many elements the scene was made of, to see one go
  moreKey: '', // the items that are not elements it was made of, as text
  skipped: null, // the element the scene leaves out (one being dragged)
  override: null, // the next pick's only kind, 'off', or null
  typed: { keys: '', at: 0 },
  shown: null, // the mark drawn: { point: [x, y] mm, kind, name, track }
  pointer: null, // the last pointer event over the page, for what is under it
  settings: null,
  refused: null, // the last refusal said, so it is said once
  cycle: 0, // how many times Tab was pressed since the pointer last moved: which snap offered is taken
  asked: null, // the last ask: { from: [x, y] mm or null, point: [x, y] mm where it landed }
  exact: null, // a point, in steps, the next ask answers as it is (a typed length's)
};

// --- Settings ---

function settings() {
  if (S_.settings) return S_.settings;
  let kept = {};
  try {
    kept = JSON.parse(localStorage.getItem(SETTINGS) || '{}') || {};
  } catch {
    kept = {};
  }
  S_.settings = {
    on: kept.on !== false,
    off: Array.isArray(kept.off) ? kept.off.filter((id) => typeof id === 'string') : [],
    lengths: Array.isArray(kept.lengths) ? kept.lengths : null,
    angles: Array.isArray(kept.angles) ? kept.angles : null,
  };
  return S_.settings;
}

function keep(next) {
  S_.settings = next;
  localStorage.setItem(SETTINGS, JSON.stringify(next));
}

/** The ladders asked with: the person's, else the crate's defaults. */
function ladders() {
  const { lengths, angles } = settings();
  return {
    lengths: lengths ?? S_.defaults?.lengths ?? [],
    angles: angles ?? S_.defaults?.angles ?? [],
  };
}

// --- The package ---

/** Starts loading the snap functions once; null until they are there. */
function pkg() {
  if (S_.package) return S_.package;
  if (!S_.loading) {
    S_.loading = loadGeometry(null).then((builder) => {
      const shapes = builder?.shapes;
      if (!shapes || typeof shapes.snap_kinds !== 'function' || typeof shapes.SnapScene !== 'function') {
        say('Snaps are not available in this browser: picks land where the pointer is.');
        return;
      }
      const all = JSON.parse(shapes.snap_kinds());
      S_.kinds = all.kinds;
      S_.defaults = all.increments;
      S_.minPixels = all.min_pixels;
      S_.package = shapes;
    });
  }
  return null;
}

// --- Items ---

const toSteps = (mm) => Math.round(mm * STEPS_PER_MM);
const toMm = (q) => q / STEPS_PER_MM;

/** A wall's line or arc in the model, in steps, from its filled recipe: none until filled. */
function wallItems(piece, at) {
  const args = piece.fill?.recipe?.args;
  const { el } = piece;
  if (!args?.start || !args?.end) return [];
  const [x, y] = [toSteps(at.x), toSteps(at.y)];
  const point = ([px, py]) => [x + steps(px), y + steps(py)];
  if (el.recipe.op === LAYERED) return [{ of: 'element', element: el.id, shape: { segment: [point(args.start), point(args.end)] } }];
  if (el.recipe.op !== ARC || !args.centre || args.radius === undefined) return [];
  const sweep = args.turn === 'right' ? 'clockwise' : 'anticlockwise';
  return [{ of: 'element', element: el.id, shape: { arc: { centre: point(args.centre), radius: steps(args.radius), start: point(args.start), end: point(args.end), sweep } } }];
}

/** An element's items when its tool gives none: its outline's edges, its wall line, or the point it stands at. */
function itemsOf(piece) {
  const own = firstAnswer('snapItems', (entry) => (entry.items ? entry.items(piece) : undefined));
  if (own !== undefined) return own;
  const { el, shape } = piece;
  const at = placementOf(el);
  if (!at) return [];
  const wall = el.recipe?.op === LAYERED || el.recipe?.op === ARC;
  const items = wall ? wallItems(piece, at) : [{ of: 'element', element: el.id, shape: { point: [toSteps(at.x), toSteps(at.y)] } }];
  const outline = shape?.displays?.[0]?.outline;
  if (Array.isArray(outline) && outline.length > 1) {
    const corners = outline.map(([px, py]) => [toSteps(at.x + px), toSteps(at.y + py)]);
    corners.forEach((corner, i) => {
      const next = corners[(i + 1) % corners.length];
      if (corner[0] !== next[0] || corner[1] !== next[1]) items.push({ of: 'element', element: el.id, shape: { segment: [corner, next] } });
    });
  }
  return items;
}

/** The scene of the open view without `skip`, made again only when an element's record or shape changed, or one came or went. */
function scene(skip = null) {
  const shapes = S_.package;
  if (!shapes) return null;
  // A piece the scene was not made from is new; fewer than it was made from, one is gone.
  let changed = skip !== S_.skipped;
  let count = 0;
  for (const piece of C.elements.values()) {
    if (piece.el.id === skip) continue;
    count += 1;
    const was = S_.made.get(piece);
    if (!was || was.el !== piece.el || was.shape !== piece.shape || was.fill !== piece.fill) changed = true;
  }
  if (count !== S_.count) changed = true;
  // What is not an element (grid lines, reference planes) is asked each time: there are few.
  const more = [];
  for (const entry of entries('snapItems')) if (entry.more) more.push(...entry.more());
  const moreKey = JSON.stringify(more);
  if (moreKey !== S_.moreKey) changed = true;
  if (!changed && S_.scene) return S_.scene;
  const items = [];
  for (const piece of C.elements.values()) {
    if (piece.el.id === skip) continue;
    let was = S_.made.get(piece);
    if (!was || was.el !== piece.el || was.shape !== piece.shape || was.fill !== piece.fill) {
      was = { el: piece.el, shape: piece.shape, fill: piece.fill, items: itemsOf(piece) };
      S_.made.set(piece, was);
    }
    items.push(...was.items);
  }
  items.push(...more);
  S_.scene?.free?.();
  S_.scene = new shapes.SnapScene(JSON.stringify({ items }));
  S_.items = items;
  S_.count = count;
  S_.moreKey = moreKey;
  S_.skipped = skip;
  return S_.scene;
}

// --- Asking ---

/** Millimetres in the model per screen pixel, from the plan's drawing as it is now; null with none. */
function pixelMm() {
  const svg = document.querySelector('#pv-canvas svg');
  const ctm = svg?.getScreenCTM?.();
  return ctm && ctm.a ? 1 / Math.abs(ctm.a) : null;
}

/** The element under the last pointer event, if any. */
function hovered() {
  const event = S_.pointer;
  if (!event) return undefined;
  const under = document.elementFromPoint(event.clientX, event.clientY)?.closest?.('[data-id]');
  return under?.dataset.id || undefined;
}

/** The kinds asked for: the override's one, else every kind the settings leave on. */
function kindsAsked() {
  if (S_.override) return [S_.override];
  const off = new Set(settings().off);
  return S_.kinds.map((kind) => kind.id).filter((id) => !off.has(id));
}

/** Where the length and angle increments (the settings', unless given) take the pointer from `from` (steps), or null. */
function incremented(pointer, from, before, pixel, increments = ladders()) {
  const shapes = S_.package;
  if (!shapes) return null;
  const answer = JSON.parse(shapes.snap_increment(JSON.stringify({ from, before, pointer, pixel, increments })));
  if (answer.failed) return null;
  return answer;
}

/**
 * Whether `point` (steps) lies across or up the plan from `from`: on the line the increments chose,
 * when they chose one (`along`, the point they gave), else on either.
 */
function onAxis(point, from, along) {
  const across = point[1] === from[1];
  const up = point[0] === from[0];
  if (!along) return across || up;
  return along[1] === from[1] ? across : up;
}

/**
 * Where a pick at `at` (model millimetres) lands: the best snap within reach, else the increments
 * from `from`, else the pointer on the nearest grid step; `[x, y]` in millimetres. `from` and
 * `before` are the last point and the one before it, `first` the chain's first, in millimetres,
 * when the tool has them; `skip` an element left out (one being dragged).
 */
function snapped(at, context = {}) {
  const point = answer(at, context);
  // What was asked last and where it landed: the listening dimension reads it (core/listening.js).
  S_.asked = { from: context.from ?? null, point };
  return point;
}

function answer(at, { from = null, before = null, first = null, skip = null } = {}) {
  const pointer = [toSteps(at.x), toSteps(at.y)];
  const free = () => {
    S_.shown = null;
    return pointer.map(toMm);
  };
  // A point given for this pick (a typed length's), taken as it is.
  if (S_.exact) {
    const given = S_.exact;
    S_.exact = null;
    S_.shown = null;
    return given.map(toMm);
  }
  const shapes = S_.package || pkg();
  const mm = pixelMm();
  // Snaps off, in the settings or for this pick (so), snap to nothing: no point, no increment.
  if (!shapes || !mm || !settings().on || S_.override === 'off') return free();
  const pixel = Math.max(1, toSteps(mm));
  const fromSteps = from ? from.map(toSteps) : null;
  const beforeSteps = before ? before.map(toSteps) : null;
  // Shift held with a last point: across or up the plan from it only, in the length increments;
  // a snap counts only on that line.
  const square = Boolean(S_.pointer?.shiftKey && fromSteps);
  const stepped = square
    ? incremented(pointer, fromSteps, null, pixel, { lengths: ladders().lengths, angles: [90 * UNITS_PER_DEGREE] })
    : incremented(pointer, fromSteps, beforeSteps, pixel);
  const kinds = kindsAsked();
  const view = kinds.length ? scene(skip) : null;
  if (view) {
    // The pixel too: snaps closer together than the pointer can tell rank by their kinds.
    const question = { pointer, reach: pixel * REACH_PX, pixel, hovered: hovered(), kinds };
    if (fromSteps) Object.assign(question, { from: fromSteps, tracks: axesThrough(fromSteps) });
    if (first) question.first = first.map(toSteps);
    if (stepped?.length) question.increment = stepped.length;
    const answer = JSON.parse(view.ask(JSON.stringify(question)));
    const offered = answer.failed ? [] : answer.snaps.filter((snap) => !square || onAxis(snap.point, fromSteps, stepped?.point));
    if (answer.failed) {
      // Said once, not at every move of the pointer; the pick lands as if nothing were in reach.
      if (S_.refused !== answer.failed.message) say(`Snaps: ${answer.failed.message}`);
      S_.refused = answer.failed.message;
    } else if (offered.length) {
      // Tab steps through what is offered here, best first, round again after the last.
      const chosen = offered[S_.cycle % offered.length];
      const point = chosen.point.map(toMm);
      S_.shown = { point, kind: chosen.kind, name: chosen.name, track: chosen.tracks.length ? question.tracks[chosen.tracks[0]] : null };
      return point;
    }
  }
  if (stepped?.point && fromSteps) {
    S_.shown = null;
    return stepped.point.map(toMm);
  }
  return free();
}

/**
 * A click that picks a place inside something, not a point of it (a room, an area, a ceiling in a
 * room, a spot slope on a face): the pointer itself on the nearest grid step, never snapped to an
 * edge, where it would sit on the boundary it is meant to be inside.
 */
function pointerAt(at) {
  S_.shown = null;
  return [toSteps(at.x), toSteps(at.y)].map(toMm);
}

/** Tracking lines through a point: across and up the plan. */
const axesThrough = (through) => [
  { through, direction: [1, 0] },
  { through, direction: [0, 1] },
];

// --- The mark ---

/** A kind's glyph as SVG at `point` (mm), `unit` millimetres to the glyph's unit, y up. */
function glyphSvg(kind, [x, y], unit) {
  const at = ([gx, gy]) => `${x + gx * unit},${y - gy * unit}`;
  return kind.glyph
    .map((stroke) => {
      if (stroke.line) return `<polyline points="${stroke.line.map(at).join(' ')}"/>`;
      if (stroke.loop) return `<polygon points="${stroke.loop.map(at).join(' ')}"/>`;
      if (stroke.ring) return `<circle cx="${x + stroke.ring.centre[0] * unit}" cy="${y - stroke.ring.centre[1] * unit}" r="${stroke.ring.radius * unit}"/>`;
      return '';
    })
    .join('');
}

/** The best snap's mark, its name beside it, and its tracking line when it lies on one. */
function markSvg() {
  const shown = S_.shown;
  const mm = pixelMm();
  // Shown while a tool picks or an element is dragged, never left behind when either ends.
  const picking = S.tool !== 'select' || (S_.pointer?.buttons ?? 0) % 2 === 1;
  if (!shown || !mm || !picking) return '';
  const kind = S_.kinds.find((k) => k.id === shown.kind);
  if (!kind) return '';
  const unit = mm * MARK_PX;
  const [x, y] = shown.point;
  let guide = '';
  if (shown.track) {
    const [tx, ty] = shown.track.through.map(toMm);
    guide = `<line class="snap-guide" x1="${tx}" y1="${ty}" x2="${x}" y2="${y}"/>`;
  }
  const name = `<text class="snap-name" x="${x + 12 * unit}" y="${y - 12 * unit}" font-size="${11 * unit}">${esc(shown.name)}</text>`;
  return `<g class="snap-mark" data-snap="${esc(kind.id)}" data-at="${x} ${y}">${guide}<g class="snap-glyph">${glyphSvg(kind, shown.point, unit)}</g>${name}</g>`;
}

// --- Overrides typed ---

document.addEventListener('keydown', (event) => {
  if (S.tool === 'select' || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.target.closest?.('input,textarea,select,[contenteditable]')) return;
  const key = event.key.length === 1 ? event.key.toLowerCase() : '';
  if (!/^[a-z]$/.test(key)) return;
  const now = performance.now();
  const typed = now - S_.typed.at < KEYS_MS ? S_.typed.keys + key : key;
  S_.typed = { keys: typed.slice(-2), at: now };
  if (typed.length < 2) return;
  const keys = typed.slice(-2);
  if (keys === 'so') S_.override = 'off';
  else if (keys === 'ss') S_.override = null;
  else {
    const kind = S_.kinds.find((k) => k.keys === keys);
    if (!kind) return;
    S_.override = kind.id;
  }
  S_.typed = { keys: '', at: 0 };
  say(S_.override === 'off' ? 'Snaps off for the next pick.' : S_.override ? `${S_.kinds.find((k) => k.id === S_.override).name} only for the next pick.` : 'Snaps as set.');
});

/**
 * The tool asks again where the pointer is, as if it had moved there: after Tab or Shift, which
 * change the answer while the pointer stands still.
 */
function askAgain(shiftKey) {
  const last = S_.pointer;
  const under = last && document.elementFromPoint(last.clientX, last.clientY);
  if (!under) return;
  const { clientX, clientY, buttons, pointerId, pointerType } = last;
  under.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, cancelable: true, clientX, clientY, buttons, pointerId, pointerType, shiftKey }));
}

// Tab steps to the next snap offered where the pointer stands; Shift holds the next point across
// or up the plan from the last one. Both only while a tool picks, never in a field.
document.addEventListener('keydown', (event) => {
  if (S.tool === 'select' || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.target.closest?.('input,textarea,select,[contenteditable]')) return;
  if (event.key === 'Tab' && S_.shown) {
    event.preventDefault();
    S_.cycle += 1;
    askAgain(event.shiftKey);
  } else if (event.key === 'Shift' && !event.repeat) askAgain(true);
});
document.addEventListener('keyup', (event) => {
  if (event.key === 'Shift' && S.tool !== 'select') askAgain(false);
});

// The pointer as it moves, for what is under it; a move of the pointer itself starts Tab's round
// again, and a pick in the plan spends the override.
window.addEventListener('pointermove', (event) => {
  S_.pointer = event;
  if (event.isTrusted) S_.cycle = 0;
}, { capture: true, passive: true });
// While a tool runs and nothing is pressed, the pointer over the plan is asked as a pick would be,
// so the mark shows where a click would land; drawn again only when the mark changes.
const markKey = () => (S_.shown ? `${S_.shown.kind} ${S_.shown.point.join(' ')}` : '');
window.addEventListener('pointermove', (event) => {
  if (S.tool === 'select' || S.screen !== 'plan' || event.buttons || !event.target.closest?.('#pv-canvas svg')) return;
  const was = markKey();
  snapped(toModel(event), firstAnswer('snapItems', (entry) => (entry.from ? entry.from() : undefined)) ?? {});
  if (markKey() !== was) queueDraw();
});
window.addEventListener('pointerdown', (event) => {
  S_.pointer = event;
  S_.cycle = 0;
  if (event.button === 0 && event.target.closest?.('#pv-canvas')) {
    // The pick has been taken (the tools' own listeners run before this one): its override is
    // spent, and what it asked is no longer what the pointer shows.
    S_.override = null;
    S_.asked = null;
  }
});

// --- The Snaps dialog ---

function dialogHtml() {
  const { on, off } = settings();
  const { lengths, angles } = ladders();
  const rows = S_.kinds
    .map((kind) => `<label class="row"><input type="checkbox" data-snap-kind="${esc(kind.id)}"${off.includes(kind.id) ? '' : ' checked'}> ${esc(kind.name)} <span class="mono faint">${esc(kind.keys.toUpperCase())}</span></label>`)
    .join('');
  const mmList = lengths.map((q) => String(toMm(q))).join('; ');
  const degreeList = angles.map((u) => String(u / UNITS_PER_DEGREE)).join('; ');
  return `<div class="stack-snaps">` +
    `<label class="row"><input type="checkbox" data-snap-off${on ? '' : ' checked'}> Snaps off <span class="mono faint">SO</span></label>` +
    `<fieldset><legend>Dimension snaps</legend>` +
    `<label>Length increments (mm, finest first) <input class="inp" data-snap-lengths value="${esc(mmList)}"></label>` +
    `<label>Angle increments (degrees, finest first) <input class="inp" data-snap-angles value="${esc(degreeList)}"></label>` +
    `<p class="small faint" data-snap-refused></p></fieldset>` +
    `<fieldset><legend>Object snaps</legend>${rows}` +
    `<p class="row"><button class="btn sm" data-act="stacksnapscheck" data-a="all">Check all</button> <button class="btn sm" data-act="stacksnapscheck" data-a="none">Check none</button></p></fieldset>` +
    `<p class="small faint">Two letters typed while drawing pick the only snap for the next pick: SO snaps off, SS back to these settings.</p></div>`;
}

function openSnaps() {
  if (!pkg() && !S_.package) {
    say('Snaps are still loading.');
    return;
  }
  // Restore defaults is greyed while every setting is the default.
  const { on, off, lengths, angles } = settings();
  const asDefault = on && !off.length && lengths === null && angles === null;
  openDlg('Snaps', dialogHtml(), `<button class="btn" data-act="stacksnapsdefault"${asDefault ? ' disabled aria-disabled="true"' : ''}>Restore defaults</button> <button class="btn pri" data-act="stacksnapsapply">OK</button> <button class="btn" data-act="dgclose">Cancel</button>`);
}

/** A typed list of numbers, `;` or `,` apart, each times `scale` to a whole number; null when one is not a number. */
function listOf(text, scale) {
  const parts = String(text).split(/[;,]/).map((part) => part.trim()).filter(Boolean);
  const read = parts.map((part) => Math.round(Number(part) * scale));
  return read.every(Number.isFinite) ? read : null;
}

function applySnaps() {
  const lengths = listOf($('[data-snap-lengths]').value, STEPS_PER_MM);
  const angles = listOf($('[data-snap-angles]').value, UNITS_PER_DEGREE);
  const refused = $('[data-snap-refused]');
  if (!lengths || !angles) {
    refused.textContent = 'Each increment is a number.';
    return;
  }
  const check = JSON.parse(S_.package.snap_increment(JSON.stringify({ pointer: [0, 0], pixel: 1, increments: { lengths, angles } })));
  if (check.failed) {
    refused.textContent = check.failed.message;
    return;
  }
  const off = $$('[data-snap-kind]').filter((box) => !box.checked).map((box) => box.dataset.snapKind);
  // A ladder as the crate gives it is kept as none of the person's own, so Restore defaults stays greyed.
  const own = (typed, given) => (given && typed.length === given.length && typed.every((v, i) => v === given[i]) ? null : typed);
  keep({ on: !$('[data-snap-off]').checked, off, lengths: own(lengths, S_.defaults?.lengths), angles: own(angles, S_.defaults?.angles) });
  closeDlg();
}

// The dialog's acts start `stack`, as every act of the page's own does. The button that opens it
// (Manage > Settings > Snaps) is the ribbon's, which another piece builds: it calls `stacksnaps`.
ACT.stacksnaps = openSnaps;
ACT.stacksnapsapply = applySnaps;
ACT.stacksnapsdefault = () => {
  keep({ on: true, off: [], lengths: null, angles: null });
  openSnaps();
};
ACT.stacksnapscheck = (button) => {
  for (const box of $$('[data-snap-kind]')) box.checked = button.dataset.a === 'all';
};

register.layers({ id: 'snaps', order: 900, over: () => markSvg() });

/** The last ask, while a tool picks: where it was from and where it landed (millimetres), or null. */
const lastAsked = () => (S.tool === 'select' ? null : S_.asked);

/** The next pick takes `point` (millimetres) as it is, with no snap: a typed length's point. */
function pickExactly(point) {
  S_.exact = point.map(toSteps);
}

/** Lets go of a point given for a pick that no tool took. */
function dropExact() {
  S_.exact = null;
}

export { dropExact, lastAsked, pickExactly, pointerAt, snapped };
