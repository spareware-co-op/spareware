// The listening dimension: while a tool picks its next point from a last one, the length from
// that point to where the pointer would land is drawn as a dimension, with its angle from the
// plan's right, and a length typed then and Enter places the next point at exactly that length,
// the way the pointer points; Tab in the box goes to the angle, and a typed angle turns the point
// to it (plan job 25.3; construct-standard 01-the-page.md section 7 line 2, 00-the-bar.md part C).
//
// It reads the last ask of the snap service (core/snaps.js `lastAsked`): the tool's last point and
// where the pointer lands, so every tool that asks the snaps with a last point has the listening
// dimension, with nothing of its own (the wall tool, Move and Copy). A typed length goes to the
// tool as a pick: the point is given to the snap service for the next pick (`pickExactly`), exact
// to a grid step, and a press is sent where the pointer is, as a person's click would be, so the
// tool places it as it places any point. The typed text is read as the properties palette reads a
// length: a number in millimetres, or with its unit (`mm`, `m`), and exactly: a length that is not
// a whole number of the model's grid steps is refused, naming the nearest two that are.

import { register } from './registry.js';
import { say } from './state.js';
import { dropExact, lastAsked, pickExactly } from './snaps.js';
import { STEPS_PER_MM, typedMm } from './placement.js';
import { queueDraw } from './plan.js';

/** How far from the line, in screen pixels, the dimension is drawn. */
const OFFSET_PX = 14;
/** How long a witness line runs past the dimension line, in screen pixels. */
const OVER_PX = 4;
/** The radius of the angle's arc at the last point, in screen pixels. */
const ARC_PX = 28;

const L_ = {
  box: null, // the box a length and an angle are typed in, while one is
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

/**
 * The angle of the line from `from` to `to`, in degrees counter-clockwise from the plan's right, as
 * a person reads it on the plan (its y runs down the screen), from 0 up to 360.
 */
function angleOf([from, to]) {
  const turn = (Math.atan2(from[1] - to[1], to[0] - from[0]) * 180) / Math.PI;
  return turn < 0 ? turn + 360 : turn;
}

/** The dimension's drawing, over the plan: its line off to one side, its witness lines, its length and its angle. */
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
  // The angle: an arc at the last point from the plan's right round to the line, and its degrees.
  const angle = angleOf(line);
  const r = ARC_PX * mm;
  const end = [ax + ((bx - ax) / length) * r, ay + ((by - ay) / length) * r];
  const half = ((angle / 2) * Math.PI) / 180;
  const label = [ax + Math.cos(half) * (r + 10 * mm), ay - Math.sin(half) * (r + 10 * mm)];
  const arc = angle > 0 ? `<path class="dim-line listening-arc" d="M ${ax + r} ${ay} A ${r} ${r} 0 ${angle > 180 ? 1 : 0} 0 ${end[0]} ${end[1]}"/>` : '';
  return (
    `<g class="listening" data-length="${length}" data-angle="${angle}">` +
    `<line class="dim-w" x1="${ax}" y1="${ay}" x2="${wa[0]}" y2="${wa[1]}"/>` +
    `<line class="dim-w" x1="${bx}" y1="${by}" x2="${wb[0]}" y2="${wb[1]}"/>` +
    `<line class="dim-line" x1="${a[0]}" y1="${a[1]}" x2="${b[0]}" y2="${b[1]}"/>` +
    `<text class="dimt listening-text" x="${middle[0]}" y="${middle[1]}" font-size="${11 * mm}" text-anchor="middle" transform="rotate(${turn} ${middle[0]} ${middle[1]})">${shown(length)}</text>` +
    arc +
    `<text class="dimt listening-angle" x="${label[0]}" y="${label[1]}" font-size="${11 * mm}" text-anchor="middle">${angle.toFixed(2)}°</text>` +
    `</g>`
  );
}

/**
 * A typed length, exactly: `{ steps }`, a whole number of the model's grid steps, or `{ refused }`,
 * the words saying why not. `1200`, `1200 mm`, `1.2 m`, `0.5`; never below zero. A length between
 * two grid steps is refused, naming the nearest two, as the properties palette refuses one.
 */
function typedSteps(text) {
  const found = /^\s*(\d*)(?:\.(\d*))?\s*(mm|m)?\s*$/.exec(String(text));
  const [whole, fraction] = found ? [found[1], found[2] ?? ''] : ['', ''];
  if (!found || (whole === '' && fraction === '')) {
    return { refused: `"${String(text).trim()}" is not a length: type a number of millimetres, or one with mm or m.` };
  }
  // In whole numbers: the digits as one number over ten to the places after the point.
  const scale = BigInt(found[3] === 'm' ? 1000 : 1) * BigInt(STEPS_PER_MM);
  const over = 10n ** BigInt(fraction.length);
  const top = BigInt(`${whole}${fraction}` || '0') * scale;
  if (top % over === 0n) return { steps: Number(top / over) };
  const below = top / over;
  return {
    refused: `${String(text).trim()} is between two of the model's grid steps: the nearest lengths are ${typedMm(Number(below) / STEPS_PER_MM)} and ${typedMm(Number(below + 1n) / STEPS_PER_MM)}.`,
  };
}

/** A typed length in millimetres, or null: `typedSteps`, for a caller that says its own refusal. */
function lengthOf(text) {
  const read = typedSteps(text);
  return read.steps === undefined ? null : read.steps / STEPS_PER_MM;
}

/** A typed angle in degrees, counter-clockwise from the plan's right, or null: `30`, `30°`, `-12.5 deg`. */
function degreesOf(text) {
  const found = /^\s*(-?\d+(?:\.\d+)?|-?\.\d+)\s*(°|deg)?\s*$/.exec(String(text));
  return found ? Number(found[1]) : null;
}

/**
 * The point `length` grid steps from `from` (millimetres), in millimetres on whole grid steps:
 * toward `to` when no angle is given, else at `degrees` counter-clockwise from the plan's right.
 * Along the plan's axes it is exact; otherwise the nearest step to the true point.
 */
function pointAt([from, to], length, degrees = null) {
  const steps = (mm) => Math.round(mm * STEPS_PER_MM);
  const [fx, fy] = from.map(steps);
  let dx;
  let dy;
  if (degrees === null) {
    [dx, dy] = [steps(to[0]) - fx, steps(to[1]) - fy];
  } else {
    const quarter = ((((degrees % 360) + 360) % 360) / 90);
    if (Number.isInteger(quarter)) [dx, dy] = [[1, 0], [0, -1], [-1, 0], [0, 1]][quarter];
    else [dx, dy] = [Math.cos((degrees * Math.PI) / 180), -Math.sin((degrees * Math.PI) / 180)];
  }
  const span = Math.hypot(dx, dy);
  const along = (d) => (d === 0 ? 0 : d === span || d === -span ? Math.sign(d) * length : Math.round((d * length) / span));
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

/**
 * Places the next point at the length and angle typed: an empty length keeps the pointer's, an
 * empty angle keeps the pointer's way. Nothing is placed, and the reason is said, when either
 * does not read.
 */
function useTyped(lengthText, angleText, pointer) {
  const line = measured();
  if (!line) {
    say('Move the pointer the way the next point goes, then type its length.');
    return;
  }
  let length;
  if (lengthText.trim() === '') {
    length = Math.round(Math.hypot(line[1][0] - line[0][0], line[1][1] - line[0][1]) * STEPS_PER_MM);
  } else {
    const read = typedSteps(lengthText);
    if (read.refused) {
      say(read.refused);
      return;
    }
    length = read.steps;
  }
  if (length <= 0) {
    say('A length of nothing places no point: type a length greater than 0.');
    return;
  }
  const degrees = angleText.trim() === '' ? null : degreesOf(angleText);
  if (angleText.trim() !== '' && degrees === null) {
    say(`"${angleText.trim()}" is not an angle: type degrees, counter-clockwise from the right, such as 30.`);
    return;
  }
  closeBox();
  pickExactly(pointAt(line, length, degrees));
  if (!pressAtPointer(pointer)) say('The pointer is not over the plan: move it over the plan and type the length again.');
  // A point no tool took is not kept for a later pick.
  dropExact();
  queueDraw();
}

/**
 * The box a length and an angle are typed in, opened over the dimension's text with the first key
 * typed: the length first; Tab goes to the angle and back.
 */
function openBox(first, pointer) {
  closeBox();
  const text = document.querySelector('#pv-canvas .listening-text');
  const where = text?.getBoundingClientRect?.();
  const box = document.createElement('div');
  box.className = 'listening-boxes';
  const length = document.createElement('input');
  length.className = 'inp listening-box';
  length.setAttribute('aria-label', 'Length');
  length.value = first;
  const angle = document.createElement('input');
  angle.className = 'inp listening-angle-box';
  angle.setAttribute('aria-label', 'Angle, degrees counter-clockwise from the right');
  angle.placeholder = 'angle';
  box.append(length, angle);
  Object.assign(box.style, {
    position: 'fixed',
    left: `${Math.round(where ? where.left : pointer.clientX + 12)}px`,
    top: `${Math.round(where ? where.top - 4 : pointer.clientY - 30)}px`,
    display: 'flex',
    gap: '4px',
    zIndex: 50,
  });
  for (const input of [length, angle]) {
    input.style.width = '88px';
    input.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.key === 'Enter') {
        event.preventDefault();
        useTyped(length.value, angle.value, pointer);
      } else if (event.key === 'Escape') {
        event.preventDefault();
        closeBox();
      } else if (event.key === 'Tab') {
        event.preventDefault();
        const next = input === length ? angle : length;
        next.focus();
        next.select();
      }
    });
  }
  // The box closes when the focus leaves both of its fields.
  box.addEventListener('focusout', () => setTimeout(() => (L_.box === box && !box.contains(document.activeElement) ? closeBox() : null), 0));
  document.body.appendChild(box);
  L_.box = box;
  length.focus();
  length.setSelectionRange(length.value.length, length.value.length);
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

export { angleOf, degreesOf, lengthOf, pointAt, typedSteps };
