// Tool: Room Bounding, yes or no, on every element that can enclose space (job 6.3b).

import { register } from '../../core/registry.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { paramsFor } from '../../core/parameters.js';
import { canEdit, manage, problem } from '../../core/problems.js';

// --- Room Bounding in the properties palette ---
// Whether an element bounds rooms is the server's to say (`/parameters/<element>` gives `bounding`:
// whether it bounds, where that comes from, its type's own setting and its category's default, which
// the tool that makes it declares on the server). This page shows it and sends the change: a tick
// for the element itself (`element.bounding`), a choice for every element of its type
// (`type.bounding`), and a button to take the element's own setting back so it reads its type's
// again. Rooms are found again by the server; the plan's rooms are filled again when the entry comes.
// A palette of its own kind calls boundingRows(piece) where its rows go; the plain palette (walls,
// placed families) has it through register.properties.

const FROM = { element: 'Set on this element', type: 'From its type', category: 'Default for its category' };

Object.assign(WORDS, {
  'element.bounding': 'changed the Room Bounding of',
  'type.bounding': 'changed the Room Bounding of a type',
});
Object.assign(STEP_WORDS, {
  'element.bounding': 'a Room Bounding',
  'type.bounding': 'a type’s Room Bounding',
});

/** The Room Bounding rows of a selected element, or '' for one that cannot bound rooms. */
function boundingRows(piece) {
  if (!piece) return '';
  const view = paramsFor(piece);
  const b = view?.bounding;
  if (!b) return '';
  const off = canEdit() ? '' : ' disabled';
  const id = esc(piece.el.id);
  let html = '<span class="lbl">Room bounding</span><table class="props">';
  const tick = `<label class="chk"><input type="checkbox" data-chg="roombounding" data-a="${id}" data-key="room-bounding"${b.bounds ? ' checked' : ''}${off} aria-label="Room Bounding"> Bounds rooms</label>`;
  const back = b.from === 'element' && canEdit() ? ` <button class="btn sm" data-act="roomboundingclear" data-a="${id}" data-key="room-bounding-clear">Use its type’s</button>` : '';
  html += prow('Room Bounding', `${tick}${back}${problem('room-bounding')}`, FROM[b.from] || '');
  if (b.type_id) {
    const value = b.type_bounds === true ? 'yes' : b.type_bounds === false ? 'no' : '';
    const fallback = b.default ? 'Yes' : 'No';
    const options = [['', `Category default (${fallback})`], ['yes', 'Yes'], ['no', 'No']]
      .map(([v, words]) => `<option value="${v}"${v === value ? ' selected' : ''}>${words}</option>`)
      .join('');
    html += prow(
      'Its type',
      `<select class="inp" data-chg="roomboundingtype" data-a="${esc(b.type_id)}" data-key="room-bounding-type"${off} aria-label="Room Bounding of its type">${options}</select>${problem('room-bounding-type')}`,
      'Every element of the type',
    );
  }
  return `${html}</table>`;
}

// Each lets go of its control once sent, as the parameters' fields do, so the palette is drawn
// again with the server's answer (it is not redrawn under a control that has the focus).
CHG.roombounding = (input) => {
  manage('element.bounding', { element: input.dataset.a, bounds: input.checked }, 'room-bounding');
  input.blur();
};
ACT.roomboundingclear = (button) => {
  manage('element.bounding', { element: button.dataset.a, bounds: null }, 'room-bounding');
  button.blur();
};
CHG.roomboundingtype = (select) => {
  const bounds = select.value === 'yes' ? true : select.value === 'no' ? false : null;
  manage('type.bounding', { type: select.dataset.a, bounds }, 'room-bounding-type');
  select.blur();
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md): its
// rows under the plain palette's own, for any element the server says can bound rooms.
register.properties({ id: 'room-bounding', order: 90, properties: (piece) => boundingRows(piece) || undefined });

export { boundingRows };
