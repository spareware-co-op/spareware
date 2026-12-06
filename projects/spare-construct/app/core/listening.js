// The listening dimension: while a tool picks its next point from a last one, the length from
// that point to where the pointer would land is drawn as a dimension, and a length typed then and
// Enter places the next point at exactly that length, the way the pointer points (plan job 25.3;
// construct-standard 01-the-page.md section 7 line 2, 00-the-bar.md part C).
//
// It reads the last ask of the snap service (core/snaps.js `lastAsked`): the tool's last point and
// where the pointer lands, so every tool that asks the snaps with a last point has the listening
// dimension, with nothing of its own. A typed length goes to the tool as a pick: the point is
// given to the snap service for the next pick (`pickExactly`), exact to a grid step, and a press
// is sent where the pointer is, as a person's click would be, so the tool places it as it places
// any point. The typed text is read as the properties palette reads a length: a number in
// millimetres, or with its unit (`mm`, `m`).

import { register } from './registry.js';
import { say } from './state.js';
import { dropExact, lastAsked, pickExactly } from './snaps.js';
import { STEPS_PER_MM } from './placement.js';
import { queueDraw } from './plan.js';

/** How far from the line, in screen pixels, the dimension is drawn. */
const OFFSET_PX = 14;
/** How long a witness line runs past the dimension line, in screen pixels. */
const OVER_PX = 4;

const L_ = {
  box: null, // the box a length is typed in, while one is
};

/** Millimetres in the model per screen pixel, from the plan as it is now; null with none. */
function pixelMm() {
  const ctm = document.querySelector('#pv-canvas svg')?.getScreenCTM?.();
  return ctm && ctm.a ? 1 / Math.abs(ctm.a) : null;
}

/** The line the dimension measures, `[from, to]` in millimetres, while a tool picks from a last point. */
function measured() {
  const asked = lastAsked();
  if (!asked?.from || !asked.point) return null;
  const [from, to] = [asked.from, asked.point];
  if (from[0] === to[0] && from[1] === to[1]) return null;
  return [from, to];
}

/** A length as the dimension shows it: millimetres to one place, as the other program shows them. */
const shown = (mm) => (Math.round(mm * 10) / 10).toFixed(1);

/** The dimension's drawing, over the plan: its line off to one side, its witness lines and its length. */
function dimensionSvg() {
  const line = measured();
  const mm = pixelMm();
  if (!line || !mm) return '';
  const [[ax, ay], [bx, by]] = line;
  const length = Math.hypot(bx - ax, by - ay);
  // To the left of the way it is drawn, on the plan (y runs down the screen).
  const [nx, ny] = [(ay - by) / length, (bx - ax) / length];
  const off = OFFSET_PX * mm;
  const over = (OFFSET_PX + OVER_PX) * mm;
  const at = ([x, y], d) => [x + nx * d, y + ny * d];
  const [a, b] = [at([ax, ay], off), at([bx, by], off)];
  const [wa, wb] = [at([ax, ay], over), at([bx, by], over)];
  const middle = [(a[0] + b[0]) / 2 + nx * 4 * mm, (a[1] + b[1]) / 2 + ny * 4 * mm];
  // The text reads left to right whichever way the line is drawn.
  let turn = (Math.atan2(by - ay, bx - ax) * 180) / Math.PI;
  if (turn > 90) turn -= 180;
  if (turn <= -90) turn += 180;
  return (
    `<g class="listening" data-length="${length}">` +
    `<line class="dim-w" x1="${ax}" y1="${ay}" x2="${wa[0]}" y2="${wa[1]}"/>` +
    `<line class="dim-w" x1="${bx}" y1="${by}" x2="${wb[0]}" y2="${wb[1]}"/>` +
    `<line class="dim-line" x1="${a[0]}" y1="${a[1]}" x2="${b[0]}" y2="${b[1]}"/>` +
    `<text class="dimt listening-text" x="${middle[0]}" y="${middle[1]}" font-size="${11 * mm}" text-anchor="middle" transform="rotate(${turn} ${middle[0]} ${middle[1]})">${shown(length)}</text>` +
    `</g>`
  );
}

/** A typed length in millimetres, or null: `1200`, `1200 mm`, `1.2 m`. */
function lengthOf(text) {
  const found = /^\s*(\d+(?:\.\d+)?|\.\d+)\s*(mm|m)?\s*$/.exec(String(text));
  if (!found) return null;
  return Number(found[1]) * (found[2] === 'm' ? 1000 : 1);
}

/**
 * The point `length` millimetres from `from` toward `to`, in millimetres, exact to a grid step:
 * along the plan's axes exactly, otherwise the nearest step to the true point.
 */
function pointAt([from, to], length) {
  const steps = (mm) => Math.round(mm * STEPS_PER_MM);
  const [fx, fy] = from.map(steps);
  const [dx, dy] = [steps(to[0]) - fx, steps(to[1]) - fy];
  const span = Math.hypot(dx, dy);
  const want = steps(length);
  const along = (d) => (d === 0 ? 0 : d === span || d === -span ? Math.sign(d) * want : Math.round((d * want) / span));
  return [fx + along(dx), fy + along(dy)].map((q) => q / STEPS_PER_MM);
}

/** Sends a press where the pointer last was, as a person's click there would be. */
function pressAtPointer(pointer) {
  const under = document.elementFromPoint(pointer.clientX, pointer.clientY);
  if (!under) return false;
  const { clientX, clientY, pointerId = 1, pointerType = 'mouse' } = pointer;
  const press = { bubbles: true, cancelable: true, composed: true, clientX, clientY, pointerId, pointerType, button: 0 };
  under.dispatchEvent(new PointerEvent('pointerdown', { ...press, buttons: 1 }));
  under.dispatchEvent(new PointerEvent('pointerup', { ...press, buttons: 0 }));
  return true;
}

function closeBox() {
  L_.box?.remove();
  L_.box = null;
}

/** Places the next point at the length typed, the way the pointer points. */
function useTyped(text, pointer) {
  const line = measured();
  const length = lengthOf(text);
  if (!line) {
    say('Move the pointer the way the next point goes, then type its length.');
    return;
  }
  if (length === null || length <= 0) {
    say(`"${text}" is not a length: type a number of millimetres, or one with mm or m.`);
    return;
  }
  closeBox();
  pickExactly(pointAt(line, length));
  if (!pressAtPointer(pointer)) say('The pointer is not over the plan: move it over the plan and type the length again.');
  // A point no tool took is not kept for a later pick.
  dropExact();
  queueDraw();
}

/** The box a length is typed in, opened over the dimension's text with the first key typed. */
function openBox(first, pointer) {
  closeBox();
  const text = document.querySelector('#pv-canvas .listening-text');
  const where = text?.getBoundingClientRect?.();
  const box = document.createElement('input');
  box.className = 'inp listening-box';
  box.setAttribute('aria-label', 'Length');
  box.value = first;
  Object.assign(box.style, {
    position: 'fixed',
    left: `${Math.round(where ? where.left : pointer.clientX + 12)}px`,
    top: `${Math.round(where ? where.top - 4 : pointer.clientY - 30)}px`,
    width: '96px',
    zIndex: 50,
  });
  box.addEventListener('keydown', (event) => {
    event.stopPropagation();
    if (event.key === 'Enter') {
      event.preventDefault();
      useTyped(box.value, pointer);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeBox();
    }
  });
  box.addEventListener('blur', () => setTimeout(() => (L_.box === box ? closeBox() : null), 0));
  document.body.appendChild(box);
  L_.box = box;
  box.focus();
  box.setSelectionRange(box.value.length, box.value.length);
}

// A digit or a point typed while a tool picks from a last point opens the box with it.
let pointer = null;
window.addEventListener('pointermove', (event) => {
  pointer = event;
}, { capture: true, passive: true });
document.addEventListener('keydown', (event) => {
  if (L_.box || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.target.closest?.('input,textarea,select,[contenteditable]')) return;
  if (!/^[0-9.]$/.test(event.key) || !measured() || !pointer) return;
  event.preventDefault();
  openBox(event.key, pointer);
});

register.layers({ id: 'listening', order: 890, over: () => dimensionSvg() });

export { lengthOf, pointAt };
