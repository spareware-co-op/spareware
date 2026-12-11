// The Edit Selection Set mode (A234b; construct-standard 01-the-page.md section 4, line 7, read in
// the real program on 11 Dec): Edit Filters' Edit... on a saved selection closes the dialog and opens
// a tab of its own, Edit Selection Set, while the plan shows the set's members as usual and
// everything else greyed.
//
// - Select: Modify, the usual selection; a click there leaves the set as it is.
// - Edit Selection: Add to Selection, on when the mode opens, and Remove from Selection, greyed
//   while the set has no members. A click on an element adds it, or takes it out, at once; the
//   tool stays on for the next click.
// - Selection Mode: Finish Selection keeps the changes (`selection.set`, one step, undone as any
//   edit is) and Cancel Selection drops them; both come back to Edit Filters. Taking out every
//   member is allowed, and the set stays, with none.
//
// A member deleted since it was saved is left out when the changes are kept, as the real program
// drops a deleted element from its sets. Not yet: Select Multiple, which the real tab also has.

import { edit } from '../../core/channel.js';
import { openManage } from '../../core/dialogs.js';
import { entries, register } from '../../core/registry.js';
import { C } from '../../core/state.js';
import { holds, savedSelection } from './selections.js';

const TOOL = 'selection-set-edit'; // the plan's `S.tool` while Add or Remove is on
const OUT = 'sel-set-out'; // what is not a member, greyed (app/connect.css)

/** The set being edited: `{ model, set, name, members, sub }`, `sub` 'add' or 'remove'; else null. */
let editing = null;

/** The marks the plan draws that can be chosen: elements, and the tools' own (grids, levels). */
const marks = () => [{ pick: 'g.element[data-id]', key: 'id' }, ...entries('picks')];

/** Ends the mode, without keeping anything, and gives the plan back its usual look and tool. */
function leave() {
  editing = null;
  if (S.tool === TOOL) S.tool = 'select';
  refresh();
}

ACT.stackselectionsetedit = () => {
  const set = savedSelection(C.manage?.which === 'selection-edit' ? C.manage.form.pick : null);
  if (!set || !C.model || C.readOnly) return;
  ACT.dgclose();
  editing = { model: C.model.id, set: set.id, name: set.name, before: [...set.members], members: new Set(set.members), sub: 'add' };
  S.tool = TOOL;
  S.pend = null;
  refresh();
};
ACT.stackselectionsetmodify = () => {
  if (editing && S.tool === TOOL) {
    S.tool = 'select';
    refresh();
  }
};
const use = (sub) => () => {
  if (!editing || (sub === 'remove' && !editing.members.size)) return;
  editing.sub = sub;
  S.tool = TOOL;
  S.pend = null;
  refresh();
};
ACT.stackselectionsetadd = use('add');
ACT.stackselectionsetremove = use('remove');

ACT.stackselectionsetfinish = async () => {
  if (!editing) return;
  const { model, set, before } = editing;
  const kept = [];
  for (const id of [...editing.members].sort()) if (await holds(model, id)) kept.push(id);
  if (editing?.set !== set || C.model?.id !== model) return;
  leave();
  const was = [...before].sort();
  const same = kept.length === was.length && kept.every((id, i) => id === was[i]);
  if (!same) edit('selection.set', { selection: set, members: kept });
  openManage('selection-edit');
};
ACT.stackselectionsetcancel = () => {
  if (!editing) return;
  leave();
  openManage('selection-edit');
};

register.tools({
  id: TOOL,
  discipline: 'architecture',
  // A press adds the element under it, or takes it out, before anything else hears it: it neither
  // chooses the element nor drags it.
  press: (event) => {
    if (!editing) return;
    for (const { pick, key } of marks()) {
      const hit = event.target.closest?.(pick);
      if (!hit) continue;
      const id = hit.dataset[key];
      if (editing.sub === 'add') editing.members.add(id);
      else editing.members.delete(id);
      refresh();
      return;
    }
  },
});

register.hints({
  id: 'selection-set-edit',
  hint: () => {
    if (!editing || S.tool !== TOOL) return undefined;
    return editing.sub === 'add' ? `Click an element to add it to ${editing.name}.` : `Click an element to take it out of ${editing.name}.`;
  },
});

register.layers({
  id: 'selection-set-edit',
  // After each draw of the plan: what is not a member is greyed.
  after: (canvas, replaced) => {
    if (!editing || replaced) return;
    for (const { pick, key } of marks()) for (const node of canvas.querySelectorAll(pick)) node.classList.toggle(OUT, !editing.members.has(node.dataset[key]));
  },
});

register.ribbons({
  id: 'selection-set-edit',
  order: 1096, // after every other tab: the mode's tab is the only contextual one
  ribbon: (config) => {
    if (!editing) return;
    const on = S.tool === TOOL;
    config.contextual = (config.contextual ?? []).filter((tab) => tab.id !== 'tool');
    config.contextual.push({
      id: 'selset',
      key: `selset:${editing.set}`,
      label: 'Edit Selection Set',
      panels: [
        { label: 'Select', items: [{ label: 'Modify', icon: 'select', act: 'stackselectionsetmodify', pressed: !on, tip: 'Select elements as usual: a click leaves the saved selection as it is.' }] },
        {
          label: 'Edit Selection',
          items: [
            { label: 'Add to Selection', icon: 'plus', act: 'stackselectionsetadd', pressed: on && editing.sub === 'add', tip: `Click an element to add it to ${editing.name}.` },
            { label: 'Remove from Selection', icon: 'minus', act: 'stackselectionsetremove', pressed: on && editing.sub === 'remove', disabled: !editing.members.size, tip: `Click an element to take it out of ${editing.name}.` },
          ],
        },
        {
          label: 'Selection Mode',
          items: [
            { label: 'Finish Selection', icon: 'check', act: 'stackselectionsetfinish', tip: `Keep the changes to ${editing.name}.` },
            { label: 'Cancel Selection', icon: 'x', act: 'stackselectionsetcancel', tip: `Leave ${editing.name} as it was.` },
          ],
        },
      ],
    });
  },
});

register.models({ id: 'selection-set-edit', forget: () => (editing = null) });
register.logs({
  id: 'selection-set-edit',
  // The set deleted meanwhile, by anyone: the mode ends, with nothing to keep.
  entry: (entry) => {
    if (editing && entry.changes.some((change) => change.piece === editing.set && !change.after)) leave();
  },
});

