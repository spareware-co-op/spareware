// Tool: a wall type's Type Properties box and its layers editor, Edit Assembly, as the other
// program has them (read from it, 2027, 11 Dec 2026; construct-standard 02-walls "The layers
// editor"). "Edit Type" under a selected wall's type opens Type Properties; its Structure row's
// "Edit..." opens Edit Assembly. Nothing is written until Type Properties' OK or Apply, which send
// the type's layers, core and wrapping as one `wall.type.layers` step (one undo).
//
// Edit Assembly works on a list of rows as the other program shows them: the layers from the
// exterior side down, with the two core boundary rows among them ("Core Boundary", "Layers Above
// Wrap" and "Layers Below Wrap"). Insert puts a new layer above the chosen row; Up and Down move
// the chosen row one place, a boundary row too, so a layer moved past a boundary changes zone: one
// moved out of the core into a shell wraps (read), one moved into the core cannot wrap and gives up
// the structural material. OK checks the rows; a refusal is shown in the box and nothing changes.
// Priority is the layer's own (1 to 5, none for a membrane): its function's to start, kept when its
// function changes, except to or from a membrane (read from the other program's layers, 2027).

import { register } from '../../core/registry.js';
import { manage, problem } from '../../core/problems.js';
import { C, api, modelUrl, openKey } from '../../core/state.js';
import { wallTypes } from './wall.js';

/** The six functions, in the other program's order and words, with their stored names. */
const FUNCTIONS = [
  ['structure', 'Structure', 1],
  ['substrate', 'Substrate', 2],
  ['thermal', 'Thermal/Air Layer', 3],
  ['finish', 'Finish 1', 4],
  ['finish_2', 'Finish 2', 5],
  ['membrane', 'Membrane Layer', null],
];
const priorityOf = (fn) => FUNCTIONS.find(([key]) => key === fn)?.[2] ?? null;
const AT_INSERTS = [['none', 'Do not wrap'], ['exterior', 'Exterior'], ['interior', 'Interior'], ['both', 'Both']];
const AT_ENDS = [['none', 'None'], ['exterior', 'Exterior'], ['interior', 'Interior']];
const WHERE = 'wall-type-properties';

/** The open box: null when shut. */
let box = null;

/** A stored thickness ("12.5 mm") as millimetres. */
const mmOf = (text) => Number.parseFloat(String(text));
/** Millimetres as the other program shows them: one decimal. */
const shown = (mm) => (Number.isFinite(mm) ? mm.toFixed(1) : '');

/** A type's assembly as rows: its layers with the two boundary rows among them. */
function rowsOf(assembly) {
  const rows = [];
  const { exterior, interior } = assembly.core;
  assembly.layers.forEach((layer, at) => {
    if (at === exterior) rows.push({ core: 'exterior' });
    if (at === interior) rows.push({ core: 'interior' });
    rows.push({
      function: layer.function,
      thickness: mmOf(layer.thickness),
      material: layer.material,
      priority: layer.priority === undefined ? priorityOf(layer.function) : layer.priority,
      wraps: Boolean(layer.wraps),
      structural: Boolean(layer.structural),
      variable: Boolean(layer.variable),
    });
  });
  if (exterior === assembly.layers.length) rows.push({ core: 'exterior' });
  if (interior === assembly.layers.length) rows.push({ core: 'interior' });
  return rows;
}

/** Rows back to the assembly `wall.type.layers` takes, with the wrapping. */
function assemblyOf(rows, wrap) {
  const layers = [];
  const core = {};
  for (const row of rows) {
    if (row.core) core[row.core] = layers.length;
    else {
      const layer = { function: row.function, thickness: `${row.thickness} mm`, material: row.material, wraps: row.wraps };
      if (row.priority !== priorityOf(row.function)) layer.priority = row.priority;
      if (row.structural) layer.structural = true;
      if (row.variable) layer.variable = true;
      layers.push(layer);
    }
  }
  return { core, layers, wrap: { ...wrap } };
}

/** Where a row lies: 'exterior' shell, 'core' or 'interior' shell. */
function zoneAt(rows, at) {
  const ext = rows.findIndex((row) => row.core === 'exterior');
  const int = rows.findIndex((row) => row.core === 'interior');
  if (at < ext) return 'exterior';
  if (at > int) return 'interior';
  return 'core';
}

/** Keeps each row's flags true to its zone after a move: a shell layer wraps (read), a core one cannot, nor give the structural material from a shell. */
function settle(rows, at, before) {
  const row = rows[at];
  if (!row || row.core) return;
  const now = zoneAt(rows, at);
  if (now === before) return;
  if (now === 'core') row.wraps = false;
  else {
    row.wraps = true;
    row.structural = false;
  }
}

/** The first broken rule of the rows, in words: the other program's where read, else construct-walls' rule in ours. */
function refusal(rows) {
  const number = (at) => String(at + 1).padStart(3);
  for (const [at, row] of rows.entries()) {
    if (row.core) continue;
    if (!(row.thickness >= 0)) return `Error: Row ${number(at)}: the thickness must be a number of millimetres, 0 or more`;
    if (row.thickness === 0 && row.function !== 'membrane') {
      return `Error: Row ${number(at)}: Zero Thickness Layer must have 'Membrane Layer' Function or be deleted`;
    }
    // Its words for a membrane with a thickness, read from its 2027's own text (12 Dec 2026).
    if (row.thickness > 0 && row.function === 'membrane') {
      return `Error: Row ${number(at)}: 'Membrane Layer' Function requires zero Thickness`;
    }
  }
  const layers = rows.filter((row) => !row.core);
  if (!layers.length) return 'Error: the type needs at least one layer';
  const ext = rows.findIndex((row) => row.core === 'exterior');
  const int = rows.findIndex((row) => row.core === 'interior');
  if (!rows.slice(ext + 1, int).some((row) => row.thickness > 0)) return 'Error: the core needs a layer thicker than 0';
  for (const [at, row] of rows.entries()) {
    if (!row.core && row.function !== 'membrane' && !(Number.isInteger(row.priority) && row.priority >= 1 && row.priority <= 5)) {
      return `Error: Row ${number(at)}: the priority must be a whole number from 1 to 5`;
    }
  }
  // Going out from the core the layers' own priority numbers must not fall; membranes are passed over.
  for (const out of [[...rows.keys()].slice(0, ext).reverse(), [...rows.keys()].slice(int + 1)]) {
    let highest = null;
    for (const at of out) {
      const { priority } = rows[at];
      if (priority === null || priority === undefined) continue;
      if (highest && priority < highest.priority) {
        const words = (row) => FUNCTIONS.find(([key]) => key === row.function)[1];
        return `Error: Row ${number(at)}: a ${words(rows[at])} layer cannot be outside the ${words(rows[highest.at])} layer of row ${highest.at + 1}: going out from the core, a layer's priority number must not be lower than one inside it`;
      }
      if (!highest || priority > highest.priority) highest = { priority, at };
    }
  }
  for (const [at, row] of rows.entries()) {
    if (!row.core && row.variable && row.thickness === 0) return `Error: Row ${number(at)}: a layer that varies in thickness cannot be 0 thick`;
  }
  return null;
}

/** Opens Type Properties on the wall type `typeId`, as the server has it now (not a view kept from before an edit). */
async function openTypeProperties(typeId) {
  if (!C.model) return;
  const open = openKey();
  const view = await api(`${modelUrl(C.model.id)}/wall-types`);
  if (openKey() !== open) return; // the model was left while they came
  const type = view?.types.find((one) => one.id === typeId);
  if (!type) return;
  const wrap = { ends: type.assembly.wrap?.ends ?? 'none', inserts: type.assembly.wrap?.inserts ?? 'none' };
  box = { view, type, rows: rowsOf(type.assembly), wrap, changed: false, editing: null };
  render();
}

const selectHtml = (chg, options, current, extra = '') =>
  `<select class="inp" data-chg="${chg}"${extra}>${options.map(([key, words]) => `<option value="${key}"${key === current ? ' selected' : ''}>${esc(words)}</option>`).join('')}</select>`;

const widthOf = (rows) => rows.reduce((sum, row) => sum + (row.core ? 0 : row.thickness || 0), 0);

function typePropertiesHtml() {
  const { type, rows, wrap } = box;
  const row = (name, value, faint = false) => `<tr${faint ? ' class="faint"' : ''}><th>${esc(name)}</th><td>${value}</td></tr>`;
  return `<div class="wall-tp">
<table class="props"><tr><th>Family:</th><td>System Family: Basic Wall</td></tr><tr><th>Type:</th><td>${esc(type.name)}</td></tr></table>
<p class="small"><b>Type Parameters</b></p>
<table class="props wall-tp-params"><tr><th>Parameter</th><th>Value</th></tr>
<tr class="grp"><th colspan="2">Construction</th></tr>
${row('Structure', '<button class="btn sm" data-act="stackwalltpstructure">Edit...</button>')}
${row('Wrapping at Inserts', selectHtml('walltpinserts', AT_INSERTS, wrap.inserts, ' aria-label="Wrapping at Inserts"'))}
${row('Wrapping at Ends', selectHtml('walltpends', AT_ENDS, wrap.ends, ' aria-label="Wrapping at Ends"'))}
${row('Width', shown(widthOf(rows)), true)}
</table>${problem(WHERE)}</div>`;
}

function editAssemblyHtml() {
  const { type } = box;
  const { rows, chosen, wrap, error } = box.editing;
  const materials = box.view.materials.map((m) => [m.id, m.name]);
  const body = rows.map((row, at) => {
    const pick = ` data-act="stackwallearow" data-a="${at}"`;
    const head = `<td class="num"${pick}>${at + 1}</td>`;
    const on = at === chosen ? ' class="on"' : '';
    if (row.core) {
      return `<tr${on} data-core="${row.core}">${head}<td${pick}><b>Core Boundary</b></td><td></td><td${pick}><b>${row.core === 'exterior' ? 'Layers Above Wrap' : 'Layers Below Wrap'}</b></td><td><b>0.0</b></td><td></td><td></td><td></td></tr>`;
    }
    const zone = zoneAt(rows, at);
    const box3 = (key, checked, disabled, label) =>
      `<input type="checkbox" data-chg="walleaflag" data-a="${at}" data-key="${key}" aria-label="${label}"${checked ? ' checked' : ''}${disabled ? ' disabled' : ''}>`;
    return `<tr${on}>${head}<td>${selectHtml('walleafunction', FUNCTIONS.map(([key, words]) => [key, words]), row.function, ` data-a="${at}" aria-label="Function"`)}</td>`
      + `<td>${row.function === 'membrane' ? '' : `<input class="inp num" data-chg="walleapriority" data-a="${at}" aria-label="Priority" value="${row.priority ?? ''}">`}</td>`
      + `<td>${selectHtml('walleamaterial', materials, row.material, ` data-a="${at}" aria-label="Material"`)}</td>`
      + `<td><input class="inp" data-chg="walleathickness" data-a="${at}" aria-label="Thickness" value="${shown(row.thickness)}"></td>`
      + `<td>${box3('wraps', row.wraps, zone === 'core', 'Wraps')}</td>`
      + `<td>${box3('structural', row.structural, zone !== 'core', 'Structural Material')}</td>`
      + `<td>${box3('variable', row.variable, false, 'Variable')}</td></tr>`;
  }).join('');
  const chosenRow = rows[chosen];
  const swap = (step) => {
    const other = rows[chosen + step];
    return !chosenRow || !other || (chosenRow.core && other.core);
  };
  const dis = (off) => (off ? ' disabled' : '');
  const greyed = ['Modify', 'Merge Regions', 'Sweeps', 'Assign Layers', 'Split Region', 'Reveals']
    .map((words) => `<button class="btn sm" disabled>${words}</button>`).join(' ');
  return `<div class="wall-ea">
${error ? `<div class="wall-ea-error" role="alertdialog" aria-label="Revit"><p>${esc(error)}</p><button class="btn sm" data-act="stackwalleaclose">Close</button></div>` : ''}
<table class="props"><tr><th>Family:</th><td>Basic Wall</td></tr><tr><th>Type:</th><td>${esc(type.name)}</td></tr>
<tr><th>Total thickness:</th><td data-key="wallea-total">${shown(widthOf(rows))} (Default)</td></tr></table>
<fieldset><legend>Layers</legend><p class="small center">EXTERIOR SIDE</p>
<table class="props wall-ea-layers"><tr><th></th><th>Function</th><th>Priority</th><th>Material</th><th>Thickness</th><th>Wraps</th><th>Structural Material</th><th>Variable</th></tr>${body}</table>
<p class="small center">INTERIOR SIDE</p>
<div class="pad"><button class="btn sm" data-act="stackwalleainsert"${dis(!chosenRow)}>Insert</button> <button class="btn sm" data-act="stackwalleaduplicate"${dis(!chosenRow || chosenRow.core)}>Duplicate</button> <button class="btn sm" data-act="stackwalleadelete"${dis(!chosenRow || chosenRow.core)}>Delete</button> <button class="btn sm" data-act="stackwalleaup"${dis(swap(-1))}>Up</button> <button class="btn sm" data-act="stackwalleadown"${dis(swap(1))}>Down</button></div></fieldset>
<fieldset><legend>Default Wrapping</legend><label>At Inserts: ${selectHtml('walleainserts', AT_INSERTS, wrap.inserts, ' aria-label="At Inserts"')}</label> <label>At Ends: ${selectHtml('walleaends', AT_ENDS, wrap.ends, ' aria-label="At Ends"')}</label></fieldset>
<fieldset><legend>Modify Vertical Structure (Section Preview only)</legend>${greyed}</fieldset></div>`;
}

function render() {
  if (!box) return;
  if (box.editing) {
    openDlg('Edit Assembly', editAssemblyHtml(), '<button class="btn" data-act="stackwalleacancel">Cancel</button><button class="btn pri" data-act="stackwalleaok">OK</button>');
  } else {
    openDlg('Type Properties', typePropertiesHtml(),
      `<button class="btn" data-act="stackwalltpcancel">Cancel</button><button class="btn" data-act="stackwalltpapply"${box.changed ? '' : ' disabled'}>Apply</button><button class="btn pri" data-act="stackwalltpok">OK</button>`);
  }
}

/** Sends what Type Properties holds as one step. */
function apply() {
  if (!box?.changed) return;
  manage('wall.type.layers', { type: box.type.id, assembly: assemblyOf(box.rows, box.wrap) }, WHERE);
  box.changed = false;
}

ACT.stackwalltpstructure = () => {
  box.editing = { rows: structuredClone(box.rows), wrap: { ...box.wrap }, chosen: null, error: null };
  render();
};
CHG.walltpinserts = (select) => { box.wrap.inserts = select.value; box.changed = true; render(); };
CHG.walltpends = (select) => { box.wrap.ends = select.value; box.changed = true; render(); };
ACT.stackwalltpapply = () => { apply(); render(); };
ACT.stackwalltpok = () => { apply(); box = null; closeDlg(); };
ACT.stackwalltpcancel = () => { box = null; closeDlg(); };

const editing = () => box?.editing;
const redraw = () => render();
ACT.stackwallearow = (cell) => { editing().chosen = Number(cell.dataset.a); redraw(); };
CHG.walleafunction = (select) => {
  const row = editing().rows[Number(select.dataset.a)];
  // The priority is kept, but a membrane has none and a layer that was one takes its new function's.
  if (select.value === 'membrane' || row.function === 'membrane') row.priority = priorityOf(select.value);
  row.function = select.value;
  editing().chosen = Number(select.dataset.a);
  redraw();
};
CHG.walleapriority = (input) => {
  const typed = input.value.trim() === '' ? Number.NaN : Number(input.value);
  editing().rows[Number(input.dataset.a)].priority = typed;
  redraw();
};
CHG.walleamaterial = (select) => { editing().rows[Number(select.dataset.a)].material = select.value; redraw(); };
CHG.walleathickness = (input) => {
  const typed = input.value.trim() === '' ? Number.NaN : Number(input.value);
  editing().rows[Number(input.dataset.a)].thickness = typed;
  redraw();
};
CHG.walleaflag = (input) => {
  const { rows } = editing();
  const key = input.dataset.key;
  // One layer at most gives the structural material, and one at most varies: ticking one clears the other.
  if (input.checked && key !== 'wraps') for (const row of rows) if (!row.core) row[key] = false;
  rows[Number(input.dataset.a)][key] = input.checked;
  redraw();
};
ACT.stackwalleainsert = () => {
  const ea = editing();
  const at = ea.chosen;
  const beside = ea.rows[at]?.core ? ea.rows.find((row) => !row.core) : ea.rows[at];
  // A row inserted above a boundary row lies in the zone above it.
  const zone = ea.rows[at]?.core === 'exterior' ? 'exterior' : ea.rows[at]?.core === 'interior' ? 'core' : zoneAt(ea.rows, at);
  ea.rows.splice(at, 0, { function: 'structure', thickness: 0, material: beside?.material ?? box.view.materials[0]?.id, priority: 1, wraps: zone !== 'core', structural: false, variable: false });
  redraw();
};
ACT.stackwalleaduplicate = () => {
  const ea = editing();
  // The copy goes above the original and is chosen; it does not give the structural material (read).
  const copy = { ...ea.rows[ea.chosen], structural: false, variable: false };
  ea.rows.splice(ea.chosen, 0, copy);
  redraw();
};
ACT.stackwalleadelete = () => {
  const ea = editing();
  ea.rows.splice(ea.chosen, 1);
  ea.chosen = Math.min(ea.chosen, ea.rows.length - 1);
  redraw();
};
const move = (step) => {
  const ea = editing();
  const from = ea.chosen;
  const to = from + step;
  const zones = ea.rows.map((_, at) => zoneAt(ea.rows, at));
  [ea.rows[from], ea.rows[to]] = [ea.rows[to], ea.rows[from]];
  settle(ea.rows, to, zones[from]);
  settle(ea.rows, from, zones[to]);
  ea.chosen = to;
  redraw();
};
ACT.stackwalleaup = () => move(-1);
ACT.stackwalleadown = () => move(1);
CHG.walleainserts = (select) => { editing().wrap.inserts = select.value; redraw(); };
CHG.walleaends = (select) => { editing().wrap.ends = select.value; redraw(); };
ACT.stackwalleaclose = () => { editing().error = null; redraw(); };
ACT.stackwalleacancel = () => { box.editing = null; render(); };
ACT.stackwalleaok = () => {
  const ea = editing();
  const error = refusal(ea.rows);
  if (error) {
    ea.error = error;
    redraw();
    return;
  }
  box.rows = ea.rows;
  box.wrap = ea.wrap;
  box.changed = true;
  box.editing = null;
  render();
};

register.typeEditors({
  id: 'wall-type',
  // A wall type: one the wall types' view lists (its id); asking reads them in the background, and
  // the side panel is drawn again when they come.
  edits: (view) => Boolean(wallTypes()?.types.some((type) => type.id === view.type?.id)),
  open: (typeId) => { openTypeProperties(typeId); },
});

export { assemblyOf, refusal, rowsOf };
