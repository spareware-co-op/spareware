// Manage > Inquiry: IDs of Selection and Select by ID (construct-standard 01-the-page.md section 4,
// line 9). IDs of Selection shows the chosen elements' IDs, apart by semicolons, ready to copy; it is
// greyed while nothing is chosen. Select by ID chooses the elements whose IDs are typed (apart by
// semicolons, commas or spaces), on any level: an element the page does not hold is asked of the
// server. An ID no element has is named in the dialog, and nothing is chosen.

import { openManage, renderManage } from '../../core/dialogs.js';
import { register } from '../../core/registry.js';
import { changeBy, kindNamed, selected } from '../../core/selection.js';
import { C, api, modelUrl } from '../../core/state.js';

/** The IDs typed: apart at semicolons, commas or spaces, each once, in the order typed. */
const typedIds = (text) => [...new Set(text.split(/[;,\s]+/).filter(Boolean))];

/** Whether the model holds an element of this ID: the page's own, else the server's answer. */
async function holds(model, id) {
  if (C.elements.has(id)) return true;
  try {
    await api(`${modelUrl(model)}/parameters/${encodeURIComponent(id)}`);
    return true;
  } catch {
    return false;
  }
}

ACT.stackidsofselection = () => {
  if (selected().length) openManage('ids-of-selection');
};
ACT.stackselectbyid = () => openManage('select-by-id');

const byIdOpen = () => (C.manage?.which === 'select-by-id' ? C.manage : null);

ACT.stackselectbyidok = async () => {
  const m = byIdOpen();
  if (!m) return;
  m.form.text = document.querySelector('#stack-manage [data-select-by-id]')?.value ?? '';
  const ids = typedIds(m.form.text);
  const model = C.model?.id;
  const missing = [];
  for (const id of ids) if (!(await holds(model, id))) missing.push(id);
  if (byIdOpen() !== m || C.model?.id !== model) return; // closed, or another model opened meanwhile
  m.form.error = !ids.length
    ? 'Type the IDs of the elements to choose.'
    : missing.length
      ? `No element has the ID ${missing.join('; ')}: nothing was chosen.`
      : null;
  if (m.form.error) {
    renderManage();
    document.querySelector('#stack-manage [data-select-by-id]')?.focus();
    return;
  }
  ACT.dgclose();
  changeBy('replace', new Map(ids.map((id) => [id, kindNamed(id)])), ids.at(-1));
};

register.dialogs({
  id: 'ids-of-selection',
  title: 'IDs of Selection',
  load: async () => ({ ids: selected() }),
  html: (m) =>
    `<label class="small" for="ids-of-selection">The ${m.data.ids.length === 1 ? 'ID of the element' : `IDs of the ${m.data.ids.length} elements`} chosen:</label>` +
    `<textarea id="ids-of-selection" class="mono" rows="3" readonly data-ids-of-selection>${esc(m.data.ids.join('; '))}</textarea>`,
});
register.dialogs({
  id: 'select-by-id',
  title: 'Select by ID',
  load: async () => ({}),
  html: (m) =>
    `<label class="small" for="select-by-id">IDs, apart by semicolons:</label>` +
    `<input id="select-by-id" class="mono" autocomplete="off" data-select-by-id data-enter="stackselectbyidok" value="${esc(m.form.text ?? '')}">` +
    (m.form.error ? `<p class="small warn" role="alert" data-select-by-id-error>${esc(m.form.error)}</p>` : ''),
  foot: '<button class="btn pri" data-act="stackselectbyidok">OK</button> <button class="btn" data-act="dgclose">Cancel</button>',
});
register.ribbons({
  id: 'ids',
  order: 85,
  ribbon: (config) => {
    config.tabs
      .find((tab) => tab.id === 'man')
      ?.panels.find((panel) => panel.label === 'Inquiry')
      ?.items.push(
        { label: 'IDs of Selection', icon: 'tag', act: 'stackidsofselection', disabled: !C.model || !selected().length, tip: 'Show the IDs of the elements chosen, ready to copy.' },
        { label: 'Select by ID', icon: 'select', act: 'stackselectbyid', disabled: !C.model, tip: 'Choose the elements whose IDs you type, on any level.' },
      );
  },
});
