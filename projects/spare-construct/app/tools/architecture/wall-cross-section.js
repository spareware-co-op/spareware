// Tool: a chosen straight wall's Cross-Section Definition in its properties (job 28.32, piece
// A253), as the other program's palette has it (read in its 2027, 12 Dec 2026;
// construct-standard/02-walls.md): Cross-Section, Vertical or Slanted (Tapered needs a type set
// up for it, built in a later piece), and, only while it is Slanted, Angle From Vertical: degrees
// strictly between -90 and 90, shown to one decimal with the degree sign; a positive angle leans
// the wall's top toward its interior. Made Slanted, a wall starts at 0; made Vertical and Slanted
// again, at 0 again. Each change is one `wall.slant` edit, one undo step; the server refuses in
// words (an angle out of range in the other program's own), shown under the rows.

import { register } from '../../core/registry.js';
import { C } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { LAYERED } from '../../core/shapes.js';

Object.assign(WORDS, { 'wall.slant': 'changed the cross-section of' });
Object.assign(STEP_WORDS, { 'wall.slant': 'changing the cross-section of a wall' });

/** construct-params' angle units in a degree. */
const UNITS_PER_DEGREE = 9_000_000;

/** A wall's Angle From Vertical in degrees, or null while it is Vertical. */
function slantOf(el) {
  const stored = el?.recipe?.args?.slant;
  if (typeof stored !== 'string') return null;
  const units = Number(stored.replace(/^angle:/, ''));
  return Number.isFinite(units) ? units / UNITS_PER_DEGREE : null;
}

/** Degrees as the palette shows them: one decimal and the degree sign. */
const shownDeg = (deg) => `${(Math.round(deg * 10) / 10).toFixed(1)}°`;

/** Sends `wall.slant` for a wall, its refusal shown under its Cross-Section rows. */
function setSlant(id, args) {
  manage('wall.slant', { element: id, ...args }, `wallcross:${id}`);
}

/** The chosen straight wall's Cross-Section Definition rows. */
function crossSectionRows(piece) {
  const e = piece.el;
  if (e?.recipe?.op !== LAYERED || e.id !== S.sel) return undefined;
  const angle = slantOf(e);
  const off = canEdit() ? '' : ' disabled';
  const key = esc(e.id);
  const choice = (value, label) =>
    `<option value="${value}"${(angle === null) === (value === 'vertical') ? ' selected' : ''}>${label}</option>`;
  let html = `<span class="lbl">Cross-Section Definition</span><table class="props" data-wall-cross-section="${key}">`;
  html += prow('Cross-Section', `<select class="inp" data-chg="wallcross" data-key="wallcross:${key}" aria-label="Cross-Section"${off}>${choice('vertical', 'Vertical')}${choice('slanted', 'Slanted')}</select>`);
  if (angle !== null) {
    html += prow('Angle From Vertical', `<input class="inp" data-chg="wallslant" data-key="wallslant:${key}" value="${esc(shownDeg(angle))}" aria-label="Angle From Vertical"${off}>`);
  }
  return `${html}</table>${problem(`wallcross:${e.id}`)}`;
}

const chosenWall = () => (C.elements.get(S.sel)?.el?.recipe?.op === LAYERED ? C.elements.get(S.sel) : null);
CHG.wallcross = (select) => {
  const piece = chosenWall();
  if (piece) setSlant(piece.el.id, { cross_section: select.value });
};
CHG.wallslant = (input) => {
  const piece = chosenWall();
  if (piece) setSlant(piece.el.id, { angle: input.value });
  input.blur();
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.properties({ id: 'wall-cross-section', order: 6, properties: (piece) => crossSectionRows(piece) });

export { slantOf };
