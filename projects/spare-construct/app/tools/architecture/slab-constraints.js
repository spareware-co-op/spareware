// Tool: a chosen floor's or ceiling's Constraints in its properties (piece A250), as the other
// program's palette has them (read in its 2027, 12 Dec 2026; construct-standard 04): Level (the
// level it is tied to), Height Offset From Level (typed) and, for a floor, Related to Mass (No,
// greyed: no masses yet). Changing the Level keeps the offset, so the floor moves with its new
// level, as read. Each change is one `level.tie` edit, one undo step; the server's refusal is
// shown under the rows. The floor and ceiling palettes draw these rows (`late.slabConstraintsHtml`).

import { provide } from '../../core/late.js';
import { C, levelIdOf } from '../../core/state.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { storedMm } from '../../core/shapes.js';
import { modelLevels } from '../project/levels.js';

/** An element's offset from its level as the palette shows it. */
const offsetOf = (e) => `${e.props?.['@level.offset'] === undefined ? 0 : storedMm(e.props['@level.offset'])} mm`;

/** The Constraints rows of the floor or ceiling `piece`; `mass` adds Related to Mass, a floor's. */
function constraintRows(piece, { mass = false } = {}) {
  const e = piece.el;
  const key = esc(e.id);
  const level = levelIdOf(e);
  const off = canEdit() ? '' : ' disabled';
  const options = (modelLevels() || [])
    .map((one) => `<option value="${esc(one.id)}"${one.id === level ? ' selected' : ''}>${esc(one.name)}</option>`)
    .join('');
  let html = `<span class="lbl">Constraints</span><table class="props" data-slab-constraints="${key}">`;
  html += prow('Level', `<select class="inp" data-chg="slabconlevel" data-a="${key}" data-key="slabcon-level:${key}" aria-label="Level"${off}>${options}</select>`);
  html += prow('Height Offset From Level', `<input class="inp" data-chg="slabconoffset" data-a="${key}" data-key="slabcon-offset:${key}" value="${esc(offsetOf(e))}" aria-label="Height Offset From Level"${off}>`);
  if (mass) html += prow('Related to Mass', '<span class="faint" data-key="slabcon-mass">No</span>');
  return `${html}</table>${problem(`slabcon:${e.id}`)}`;
}

/** Ties element `id` to `level` at `offset`, its refusal shown under its Constraints. */
const tie = (id, level, offset) => manage('level.tie', { element: id, level, offset }, `slabcon:${id}`);

CHG.slabconlevel = (select) => {
  const e = C.elements.get(select.dataset.a)?.el;
  if (e && canEdit()) tie(e.id, select.value, offsetOf(e));
};
CHG.slabconoffset = (input) => {
  const e = C.elements.get(input.dataset.a)?.el;
  if (e && canEdit()) tie(e.id, levelIdOf(e), input.value);
  input.blur();
};

provide({ slabConstraintsHtml: constraintRows });
