// Temporary dimensions on a selected wall: its length, and its distance to the nearest parallel
// wall or grid line on each side, drawn while it is the one element selected (plan job 25.3;
// construct-standard 01-the-page.md section 8 line 1, 02-walls.md part E). A click on a distance
// opens a box: the distance typed and Enter moves the wall square to its line by the difference,
// one undoable move, sent to the server exactly.
//
// What a distance is measured from is the person's setting (the Temporary dimensions dialog, act
// `stacktempdims`): wall centre lines (the default), wall faces, the centre of the core, or the
// faces of the core; with faces, from the face of each wall nearer the other. A wall's faces are
// read from its filling (each layer's exterior and interior offsets from its line), its core from
// its type's layers. Which walls are parallel is decided exactly, in grid steps; a distance is
// shown to a tenth of a millimetre, and a move along the plan's axes is exact.

import { entries, register } from './registry.js';
import { C, say } from './state.js';
import { edit } from './channel.js';
import { LAYERED, lineOf, steps } from './shapes.js';
import { STEPS_PER_MM, storedPlacement } from './placement.js';
import { queueDraw } from './plan.js';
import { lengthOf } from './listening.js';

/** How far from the wall, in screen pixels, its length is drawn. */
const LENGTH_OFFSET_PX = 22;
/** Where the settings are kept in this browser. */
const SETTINGS = 'spare.tempdims.v1';
/** What a wall's distances may be measured from, and their words in the dialog. */
const FROM = [
  ['centre', 'Wall centre lines'],
  ['faces', 'Wall faces'],
  ['core-centre', 'Centre of core'],
  ['core-faces', 'Faces of core'],
];

const T_ = {
  shown: [], // the distances drawn: { side, value (mm), shift: [x, y] steps a millimetre more moves the wall by }
  box: null,
  dragging: false, // the selected wall is being dragged: its distances are not drawn
};

function settings() {
  let kept = {};
  try {
    kept = JSON.parse(localStorage.getItem(SETTINGS) || '{}') || {};
  } catch {
    kept = {};
  }
  return { walls: FROM.some(([id]) => id === kept.walls) ? kept.walls : 'centre' };
}

/** Millimetres in the model per screen pixel, from the plan as it is now; null with none. */
function pixelMm() {
  const ctm = document.querySelector('#pv-canvas svg')?.getScreenCTM?.();
  return ctm && ctm.a ? 1 / Math.abs(ctm.a) : null;
}

/** The core's two faces of a wall, offsets from its line in steps, from its type's layers; null when its type does not say. */
function coreFaces(piece) {
  const layers = piece.fill?.recipe?.args?.layers;
  const type = C.wallTypes?.view?.types?.find?.((t) => t.id === piece.el.props?.['@type']);
  const core = type?.assembly?.core;
  if (!Array.isArray(layers) || !core) return null;
  const outer = layers[core.exterior];
  const inner = layers[core.interior - 1];
  if (!outer || !inner) return null;
  return [steps(outer.exterior), steps(inner.interior)];
}

/**
 * A straight layered wall in the model, in steps: its line's start `a` and direction `d` (whole
 * numbers), its unit normal `n` (to the left of `d`), and the offsets along `n` it is measured
 * from as the setting says; null for any other element.
 */
function wallLine(piece, from) {
  if (piece?.el?.recipe?.op !== LAYERED) return null;
  const line = lineOf(piece);
  const at = piece.el.placement;
  if (!line || !at) return null;
  const [px, py] = [Math.round(at.x * STEPS_PER_MM), Math.round(at.y * STEPS_PER_MM)];
  const a = [px + line.start[0], py + line.start[1]];
  const d = line.d;
  const span = Math.hypot(d[0], d[1]);
  if (!span) return null;
  // The layers' offsets are to the right of the line as drawn, exterior first.
  const right = (offset) => -offset;
  const faces = [right(line.exterior), right(line.interior)];
  const core = coreFaces(piece)?.map(right) ?? null;
  const middle = (pair) => [(pair[0] + pair[1]) / 2];
  const refs = { centre: middle(faces), faces, 'core-centre': core ? middle(core) : null, 'core-faces': core };
  return { a, d, span, n: [-d[1] / span, d[0] / span], refs: refs[from] ?? middle(faces), centre: middle(faces)[0] };
}

/** Whether two directions, in steps, are parallel: exactly, in whole numbers. */
const parallel = (d, e) => BigInt(d[0]) * BigInt(e[1]) === BigInt(d[1]) * BigInt(e[0]);

/** Where a point lies along `n` from `a`, in steps. */
const across = (a, n, p) => (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1];

/** Every parallel wall and grid line, by its offsets along the selected wall's normal, in steps. */
function neighbours(wall, id, from) {
  const found = [];
  for (const piece of C.elements.values()) {
    if (piece.el.id === id) continue;
    const other = wallLine(piece, from);
    if (!other || !parallel(wall.d, other.d)) continue;
    const base = across(wall.a, wall.n, other.a);
    const turn = other.n[0] * wall.n[0] + other.n[1] * wall.n[1];
    found.push({ id: piece.el.id, centre: base + other.centre * turn, refs: other.refs.map((r) => base + r * turn) });
  }
  for (const entry of entries('snapItems')) {
    for (const item of entry.more?.() ?? []) {
      const segment = item.of === 'grid' ? item.shape?.segment : null;
      if (!segment) continue;
      const e = [segment[1][0] - segment[0][0], segment[1][1] - segment[0][1]];
      if (!parallel(wall.d, e)) continue;
      const at = across(wall.a, wall.n, segment[0]);
      found.push({ id: item.element, centre: at, refs: [at] });
    }
  }
  return found;
}

/** The distances to show for the one wall selected: its nearest neighbour on each side. */
function distances(piece) {
  const { walls: from } = settings();
  const wall = wallLine(piece, from);
  if (!wall) return { wall: null, shown: [] };
  const shown = [];
  for (const side of [1, -1]) {
    let best = null;
    for (const other of neighbours(wall, piece.el.id, from)) {
      const gap = (other.centre - wall.centre) * side;
      if (gap <= 0 || (best && gap >= best.gap)) continue;
      // From the reference of each nearer the other.
      const mine = side > 0 ? Math.max(...wall.refs) : Math.min(...wall.refs);
      const theirs = side > 0 ? Math.min(...other.refs) : Math.max(...other.refs);
      best = { gap, mine, theirs, other: other.id };
    }
    if (best) {
      const value = ((best.theirs - best.mine) * side) / STEPS_PER_MM;
      // A greater distance moves the wall away from the neighbour: against the side's normal.
      shown.push({ side, value, mine: best.mine, theirs: best.theirs, other: best.other, away: [-wall.n[0] * side, -wall.n[1] * side] });
    }
  }
  return { wall, shown };
}

/** The selected wall, when one element is selected, nothing is being placed, and it is a straight layered wall. */
function selectedWall() {
  if (S.tool !== 'select' || !S.sel || T_.dragging) return null;
  const piece = C.elements.get(S.sel);
  return piece?.el?.recipe?.op === LAYERED ? piece : null;
}

const text = (mm) => (Math.round(mm * 10) / 10).toFixed(1);

/** The drawing: the wall's length beside it, and each distance from its middle across to the neighbour. */
function dimensionsSvg() {
  const piece = selectedWall();
  const mm = pixelMm();
  T_.shown = [];
  if (!piece || !mm) return '';
  const { wall, shown } = distances(piece);
  if (!wall) return '';
  T_.shown = shown.map((s) => ({ ...s, id: piece.el.id }));
  const toMm = (q) => q / STEPS_PER_MM;
  const [ux, uy] = [wall.d[0] / wall.span, wall.d[1] / wall.span];
  const [nx, ny] = wall.n;
  const point = (along, off) => [toMm(wall.a[0] + ux * along + nx * off), toMm(wall.a[1] + uy * along + ny * off)];
  const font = 11 * mm;
  let svg = '';
  // The length, on the side away from the first neighbour, off the wall's face.
  const lengthSide = shown[0]?.side === 1 ? -1 : 1;
  const face = lengthSide > 0 ? Math.max(...wall.refs, wall.centre) : Math.min(...wall.refs, wall.centre);
  const off = face + lengthSide * LENGTH_OFFSET_PX * mm * STEPS_PER_MM;
  const [l0, l1] = [point(0, off), point(wall.span, off)];
  const [w0, w1] = [point(0, wall.centre), point(wall.span, wall.centre)];
  const lm = point(wall.span / 2, off + lengthSide * 4 * mm * STEPS_PER_MM);
  const turn = (Math.atan2(uy, ux) * 180) / Math.PI;
  const upright = turn > 90 ? turn - 180 : turn <= -90 ? turn + 180 : turn;
  svg += `<g class="tempdim" data-tempdim="length"><line class="dim-w" x1="${w0[0]}" y1="${w0[1]}" x2="${l0[0]}" y2="${l0[1]}"/><line class="dim-w" x1="${w1[0]}" y1="${w1[1]}" x2="${l1[0]}" y2="${l1[1]}"/><line class="dim-line" x1="${l0[0]}" y1="${l0[1]}" x2="${l1[0]}" y2="${l1[1]}"/><text class="dimt" x="${lm[0]}" y="${lm[1]}" font-size="${font}" text-anchor="middle" transform="rotate(${upright} ${lm[0]} ${lm[1]})">${text(wall.span / STEPS_PER_MM)}</text></g>`;
  // Each distance, across from the wall's middle, its value beside the line.
  shown.forEach((s, k) => {
    const [p, q] = [point(wall.span / 2, s.mine), point(wall.span / 2, s.theirs)];
    const t = point(wall.span / 2 + 6 * mm * STEPS_PER_MM, (s.mine + s.theirs) / 2);
    const across = upright + 90 > 90 ? upright - 90 : upright + 90;
    svg += `<g class="tempdim" data-tempdim="${k}" data-side="${s.side}" data-to="${s.other}"><line class="dim-line" x1="${p[0]}" y1="${p[1]}" x2="${q[0]}" y2="${q[1]}"/><text class="dimt tempdim-value" data-tempdim="${k}" x="${t[0]}" y="${t[1]}" font-size="${font}" text-anchor="middle" transform="rotate(${across} ${t[0]} ${t[1]})">${text(s.value)}</text></g>`;
  });
  return svg;
}

function closeBox() {
  T_.box?.remove();
  T_.box = null;
}

/** Moves the wall so the distance `k` reads `typed`. */
function useTyped(k, typed) {
  const s = T_.shown[k];
  const piece = s && C.elements.get(s.id);
  const length = lengthOf(typed);
  if (!piece) return;
  if (length === null) {
    say(`"${typed}" is not a length: type a number of millimetres, or one with mm or m.`);
    return;
  }
  closeBox();
  const by = Math.round((length - s.value) * STEPS_PER_MM);
  if (by === 0) return;
  const at = piece.el.placement;
  const [x, y] = [Math.round(at.x * STEPS_PER_MM) + Math.round(s.away[0] * by), Math.round(at.y * STEPS_PER_MM) + Math.round(s.away[1] * by)];
  edit('element.move', { element: piece.el.id, placement: storedPlacement({ x: x / STEPS_PER_MM, y: y / STEPS_PER_MM, z: at.z ?? 0 }) });
  queueDraw();
}

/** The box a distance is typed in, over its value. */
function openBox(k, where) {
  closeBox();
  const s = T_.shown[k];
  if (!s) return;
  const box = document.createElement('input');
  box.className = 'inp tempdim-box';
  box.setAttribute('aria-label', 'Distance');
  box.dataset.tempdim = String(k);
  box.value = text(s.value);
  Object.assign(box.style, { position: 'fixed', left: `${Math.round(where.left)}px`, top: `${Math.round(where.top - 4)}px`, width: '96px', zIndex: 50 });
  box.addEventListener('keydown', (event) => {
    event.stopPropagation();
    if (event.key === 'Enter') {
      event.preventDefault();
      useTyped(k, box.value);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeBox();
    }
  });
  box.addEventListener('blur', () => setTimeout(() => (T_.box === box ? closeBox() : null), 0));
  document.body.appendChild(box);
  T_.box = box;
  box.focus();
  box.select();
}

// A press on a distance's value opens its box; nothing under it is picked.
document.addEventListener(
  'pointerdown',
  (event) => {
    const value = event.target.closest?.('#pv-canvas .tempdim-value');
    if (!value || event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    openBox(Number(value.dataset.tempdim), value.getBoundingClientRect());
  },
  true,
);
// While the wall is dragged its distances are not drawn; they come back when it is let go.
document.addEventListener('pointerdown', (event) => {
  if (event.button === 0 && event.target.closest?.('#pv-canvas g.element.sel, #pv-canvas g.element .sel')) T_.dragging = true;
}, true);
window.addEventListener('pointerup', () => {
  if (!T_.dragging) return;
  T_.dragging = false;
  queueDraw();
});

// --- The Temporary dimensions dialog ---

function openSettings() {
  const { walls } = settings();
  const rows = FROM.map(([id, words]) => `<label class="row"><input type="radio" name="tempdim-walls" value="${id}"${id === walls ? ' checked' : ''}> ${words}</label>`).join('');
  openDlg(
    'Temporary dimensions',
    `<div class="stack-tempdims"><p class="small">Temporary dimensions measure from:</p><fieldset><legend>Walls</legend>${rows}</fieldset></div>`,
    '<button class="btn pri" data-act="stacktempdimsapply">OK</button> <button class="btn" data-act="dgclose">Cancel</button>',
  );
}

function applySettings() {
  const chosen = $('[name="tempdim-walls"]:checked')?.value ?? 'centre';
  try {
    localStorage.setItem(SETTINGS, JSON.stringify({ walls: chosen }));
  } catch {
    say('The setting could not be kept in this browser.');
  }
  closeDlg();
  queueDraw();
}

// The dialog's acts start `stack`, as every act of the page's own does. Its ribbon entry (Manage >
// Additional Settings > Annotations > Temporary Dimensions) is the ribbon's, which another piece
// builds: it calls `stacktempdims`.
ACT.stacktempdims = openSettings;
ACT.stacktempdimsapply = applySettings;

register.layers({ id: 'tempdims', order: 880, over: () => dimensionsSvg() });

export { distances };
