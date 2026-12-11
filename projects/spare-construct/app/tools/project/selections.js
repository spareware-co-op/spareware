// Saved selections (A234; construct-standard 01-the-page.md section 4, line 7, read in the real
// program on 11 Dec): Manage > Selection and the Multi-Select tab's Selection panel, Save, Load and
// Edit. A saved selection is a record of the model (crates/construct-selections), so everyone in the
// model sees the same ones, and each change goes through the log and is undone as any edit is.
//
// - Save ("Save Selection"): one field, "Name:", OK greyed until a name is typed. A name a saved
//   selection has asks "Selection Filter Already Exists": Yes replaces its members with what is
//   chosen (the same record, `selection.set`); No goes back with the name kept and highlighted.
//   Greyed while nothing is chosen.
// - Load ("Retrieve Filters"): the saved selections by name, none picked at first; OK adds the
//   picked one's members that are still in the model, on any level, to what is chosen (read 11 Dec:
//   with one wall chosen, loading a saved selection of the other chose both), and with none picked
//   closes and changes nothing. Greyed while there are none.
// - Edit ("Edit Filters"): the saved selections under "Selection Filters"; Edit... opens the Edit
//   Selection Set mode (selection-edit.js); Rename... ("Rename": Previous and New) and Delete
//   ("Delete Filter": "Are you sure you want to delete the filter <name>?") apply at once, as
//   there, and come back to Edit Filters.
//
// Not yet (STATUS.md, A234): New...; the rule-based filters' group, which needs named view
// filters; the dialogs' Help buttons.

import { edit } from '../../core/channel.js';
import { openManage, renderManage } from '../../core/dialogs.js';
import { register } from '../../core/registry.js';
import { changeBy, kindNamed, selected } from '../../core/selection.js';
import { C, api, modelUrl } from '../../core/state.js';

const KIND = 'selection-set'; // construct-selections' SET_KIND
const MEMBERS = '@members'; // its MEMBERS_KEY: the members' IDs joined by ';'

let sets = []; // the open model's saved selections, in name order: { id, name, members }
const known = new Set(); // every saved selection's ID seen in the open model, deleted ones too
let reading = 0; // the newest read of the list; an older one that comes after it is dropped

/** Names in the real program's order: "Type 9" before "Type 10". */
const byName = (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }) || (a.id < b.id ? -1 : 1);

/** Reads the open model's saved selections from the server, then draws what shows them again. */
async function refresh(model = C.model?.id) {
  if (!model) return;
  reading += 1;
  const mine = reading;
  try {
    const listed = await api(`${modelUrl(model)}/kind/${encodeURIComponent(KIND)}`);
    const records = await Promise.all(Object.values(listed.pieces).map((hash) => api(`${modelUrl(model)}/record/${hash}`)));
    if (mine !== reading || C.model?.id !== model) return;
    sets = records.map((r) => ({ id: r.id, name: r.name, members: (r.props[MEMBERS] ?? '').split(';').filter(Boolean) })).sort(byName);
    for (const set of sets) known.add(set.id);
  } catch (error) {
    console.warn(`The saved selections couldn't be read: ${error.message}`);
    return;
  }
  renderRibbon();
  if (C.manage && DIALOGS.has(C.manage.which)) renderManage();
}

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

const setOf = (id) => sets.find((set) => set.id === id);
const open = (which) => (C.manage?.which === which ? C.manage : null);
const field = (name) => document.querySelector(`#stack-manage [${name}]`);
/** After the dialog is drawn (its html is put in before this runs): focus a field, its text picked or not. */
const focusAfter = (name, pick) =>
  queueMicrotask(() => {
    const input = field(name);
    input?.focus();
    if (pick) input?.select();
  });

// --- Save Selection, and the question when the name is a saved selection's ---

ACT.stackselectionsave = () => {
  if (C.model && selected().length) openManage('selection-save');
};

/** Its OK, greyed while the name is empty, as the real one's. */
function saveOk() {
  const ok = document.querySelector('#dlg [data-act="stackselectionsaveok"]');
  if (ok) ok.disabled = !(field('data-selection-save-name')?.value.trim() ?? '');
}
document.addEventListener('input', (event) => {
  if (event.target.matches?.('[data-selection-save-name]')) saveOk();
});

ACT.stackselectionsaveok = () => {
  const m = open('selection-save');
  if (!m) return;
  const name = (field('data-selection-save-name')?.value ?? '').trim();
  const members = selected();
  if (!name || !members.length) return;
  const same = sets.find((set) => set.name === name);
  if (same) {
    openManage('selection-replace', { form: { id: same.id, name, members } });
    return;
  }
  ACT.dgclose();
  edit('selection.save', { selection: `SEL-${crypto.randomUUID().slice(0, 8)}`, name, members });
};
ACT.stackselectionreplaceyes = () => {
  const m = open('selection-replace');
  if (!m) return;
  ACT.dgclose();
  edit('selection.set', { selection: m.form.id, members: m.form.members });
};
ACT.stackselectionreplaceno = () => {
  const m = open('selection-replace');
  if (m) openManage('selection-save', { form: { name: m.form.name, pick: true } });
};

// --- Retrieve Filters ---

ACT.stackselectionload = () => {
  if (C.model && sets.length) openManage('selection-load');
};
ACT.stackselectionloadpick = (button) => {
  const m = open('selection-load');
  if (!m) return;
  m.form.pick = button.dataset.a;
  renderManage();
};
ACT.stackselectionloadok = async () => {
  const m = open('selection-load');
  if (!m) return;
  const set = setOf(m.form.pick);
  const model = C.model?.id;
  ACT.dgclose();
  if (!set || !model) return;
  const here = [];
  for (const id of set.members) if (await holds(model, id)) here.push(id);
  // One with no members left (or none still in the model) changes nothing, as the real one (11 Dec).
  if (C.model?.id !== model || !here.length) return;
  changeBy('add', new Map(here.map((id) => [id, kindNamed(id)])), here.at(-1));
};

// --- Edit Filters, with Rename and Delete ---

ACT.stackselectionedit = () => {
  if (C.model) openManage('selection-edit');
};
ACT.stackselectioneditpick = (button) => {
  const m = open('selection-edit');
  if (!m) return;
  m.form.pick = button.dataset.a;
  renderManage();
};
ACT.stackselectionrename = () => {
  const set = setOf(open('selection-edit')?.form.pick);
  if (set) openManage('selection-rename', { form: { id: set.id, previous: set.name } });
};
ACT.stackselectionrenameok = () => {
  const m = open('selection-rename');
  if (!m) return;
  const name = (field('data-selection-rename-new')?.value ?? '').trim();
  if (name && name !== m.form.previous) edit('selection.rename', { selection: m.form.id, name });
  openManage('selection-edit');
};
ACT.stackselectiondelete = () => {
  const set = setOf(open('selection-edit')?.form.pick);
  if (set) openManage('selection-delete', { form: { id: set.id, name: set.name } });
};
ACT.stackselectiondeleteyes = () => {
  const m = open('selection-delete');
  if (!m) return;
  edit('selection.delete', { selection: m.form.id });
  openManage('selection-edit');
};
ACT.stackselectionbacktoedit = () => openManage('selection-edit');

/** A list of the saved selections to pick one from, as the real dialogs' lists: none picked at first. */
function pickList(m, act, label) {
  if (!sets.length) return '<p class="small faint" data-selection-none>There are no saved selections in this model.</p>';
  const rows = sets
    .map((set) => {
      const on = set.id === m.form.pick;
      return `<button type="button" class="pick-row${on ? ' on' : ''}" role="option" aria-selected="${on}" data-act="${act}" data-a="${esc(set.id)}" data-selection-name="${esc(set.name)}">${esc(set.name)}</button>`;
    })
    .join('');
  return `<div class="pick-list" role="listbox" aria-label="${label}">${rows}</div>`;
}

register.dialogs({
  id: 'selection-save',
  title: 'Save Selection',
  load: async () => {
    await refresh();
    return {};
  },
  html: (m) => {
    focusAfter('data-selection-save-name', m.form.pick);
    queueMicrotask(saveOk);
    return `<label class="fld"><span>Name:</span><input id="selection-save-name" class="inp" autocomplete="off" data-selection-save-name data-enter="stackselectionsaveok" value="${esc(m.form.name ?? '')}"></label>`;
  },
  foot: '<button class="btn pri" data-act="stackselectionsaveok" disabled>OK</button> <button class="btn" data-act="dgclose">Cancel</button>',
});
register.dialogs({
  id: 'selection-replace',
  title: 'Selection Filter Already Exists',
  load: async () => ({}),
  html: () => '<p data-selection-replace>A selection filter with this name already exists. Do you want to replace it with this selection?</p>',
  foot: '<button class="btn pri" data-act="stackselectionreplaceyes">Yes</button> <button class="btn" data-act="stackselectionreplaceno">No</button>',
});
register.dialogs({
  id: 'selection-load',
  title: 'Retrieve Filters',
  load: async () => {
    await refresh();
    return {};
  },
  html: (m) => pickList(m, 'stackselectionloadpick', 'Saved selections'),
  foot: '<button class="btn pri" data-act="stackselectionloadok">OK</button> <button class="btn" data-act="dgclose">Cancel</button>',
});
register.dialogs({
  id: 'selection-edit',
  title: 'Edit Filters',
  load: async () => {
    await refresh();
    return {};
  },
  html: (m) => {
    if (m.form.pick && !setOf(m.form.pick)) m.form.pick = null; // deleted meanwhile
    const off = m.form.pick ? '' : ' disabled';
    return (
      '<div class="pick-split" data-selection-edit>' +
      `<div class="pick-tree" role="tree" aria-label="Filters"><div class="pick-group" role="treeitem" aria-expanded="true">Selection Filters</div>${pickList(m, 'stackselectioneditpick', 'Selection Filters')}</div>` +
      `<div class="pick-buttons"><button class="btn" data-act="stackselectionsetedit"${off}>Edit...</button><button class="btn" data-act="stackselectionrename"${off}>Rename...</button><button class="btn" data-act="stackselectiondelete"${off}>Delete</button></div>` +
      '</div>'
    );
  },
  foot: '<button class="btn pri" data-act="dgclose">OK</button> <button class="btn" data-act="dgclose">Cancel</button>',
});
register.dialogs({
  id: 'selection-rename',
  title: 'Rename',
  load: async () => ({}),
  html: (m) => {
    focusAfter('data-selection-rename-new', true);
    return (
      `<label class="fld"><span>Previous:</span><input class="inp" disabled data-selection-rename-previous value="${esc(m.form.previous)}"></label>` +
      `<label class="fld"><span>New:</span><input class="inp" autocomplete="off" data-selection-rename-new data-enter="stackselectionrenameok" value="${esc(m.form.previous)}"></label>`
    );
  },
  foot: '<button class="btn pri" data-act="stackselectionrenameok">OK</button> <button class="btn" data-act="stackselectionbacktoedit">Cancel</button>',
});
register.dialogs({
  id: 'selection-delete',
  title: 'Delete Filter',
  load: async () => ({}),
  html: (m) => `<p data-selection-delete>Are you sure you want to delete the filter ${esc(m.form.name)}?</p>`,
  foot: '<button class="btn pri" data-act="stackselectiondeleteyes">Yes</button> <button class="btn" data-act="stackselectionbacktoedit">No</button>',
});
const DIALOGS = new Set(['selection-save', 'selection-load', 'selection-edit']);

export { holds, setOf as savedSelection };

/** Save, Load and Edit, as a panel's items. */
const buttons = () => [
  { label: 'Save', icon: 'down', act: 'stackselectionsave', disabled: !C.model || C.readOnly || !selected().length, tip: 'Save Selection: keep what is chosen under a name, to choose it again later.' },
  { label: 'Load', icon: 'up', act: 'stackselectionload', disabled: !C.model || !sets.length, tip: 'Load Selection: choose a saved selection again.' },
  { label: 'Edit', icon: 'tag', act: 'stackselectionedit', disabled: !C.model || C.readOnly, tip: 'Edit Selection: rename or delete the saved selections.' },
];

register.ribbons({
  id: 'saved-selections',
  order: 1095, // after the Multi-Select tab is made (core/selection.js, 1090)
  ribbon: (config) => {
    const manage = config.tabs?.find((tab) => tab.id === 'man');
    if (manage) {
      // The real Manage tab has Selection just before Inquiry.
      const at = manage.panels.findIndex((panel) => panel.label === 'Inquiry');
      manage.panels.splice(at < 0 ? manage.panels.length : at, 0, { label: 'Selection', items: buttons() });
    }
    const multi = config.contextual?.find((tab) => tab.id === 'sel' && tab.label === 'Multi-Select');
    const panel = multi?.panels.find((one) => one.label === 'Selection');
    if (panel) {
      // After Filter, as on the real tab: Filter, Save, Load, Edit.
      const filter = panel.items.findIndex((item) => item.act === 'stackselectionfilterdialog');
      panel.items.splice(filter + 1, 0, ...buttons());
    }
  },
});
register.models({
  id: 'saved-selections',
  open: (model) => refresh(model),
  forget: () => {
    sets = [];
    known.clear();
    reading += 1;
  },
});
register.logs({
  id: 'saved-selections',
  entry: (entry) => {
    if (entry.cmd.startsWith('selection.') || entry.changes.some((change) => known.has(change.piece))) refresh();
  },
});
