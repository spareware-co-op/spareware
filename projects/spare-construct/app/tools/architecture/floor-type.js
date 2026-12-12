// Tool: a floor type's Type Properties box and its layers editor, Edit Assembly, as the other
// program has them (read from its 2027, 12 Dec 2026; construct-standard 04, Floor, E), and a
// ceiling type's the same way (piece A301: its family "Compound Ceiling", with no structural deck
// and no variable layer). "Edit Type" under a selected floor's or ceiling's type opens Type
// Properties; its Structure row's "Edit..." opens Edit Assembly. Nothing is written until Type
// Properties' OK or Apply, which send the type's layers and core as one `floor.type.layers` or
// `ceiling.type.layers` step (one undo).
//
// Edit Assembly works on rows as the other program shows them: the layers from the top face down,
// with the two core boundary rows among them ("Core Boundary", "Layers Above Wrap" and "Layers
// Below Wrap"), and no side words above or below the table (a wall's has its exterior and interior
// sides). Insert puts a new layer above the chosen row; Up and Down move the chosen row one place,
// a boundary row too, so the core is moved as the type's two boundaries. OK checks the rows; a
// refusal is shown in the box and nothing changes; the server checks the same again.
//
// A layer's own Wraps and Structural Material ticks (piece A300): a layer above or below the core may
// wrap and a core layer may not, so Wraps is greyed on a core row; one core layer at most gives the
// type's structural material, so Structural Material is greyed outside the core and ticking one
// clears the others. A layer moved into the core stops wrapping, one moved out of it stops giving
// the structural material. Type Properties shows the material that layer is made of. A layer may be
// a Structural Deck, which may be 0 thick (the other program's default deck floor type has its deck
// at 0 in its core).
//
// Not yet (construct-standard 04): a floor layer's own priority is not stored, so that column shows
// its function's and cannot be changed; what a floor layer's Wraps changes in the floor is not
// built (to read); the type's Function, Graphics, analytical and identity values are not kept.

import { register } from '../../core/registry.js';
import { manage, problem } from '../../core/problems.js';
import { C, api, modelUrl, openKey } from '../../core/state.js';
import { floorTypes } from './floor.js';
import { ceilingTypes } from './ceiling.js';

/** What differs between a floor type's box and a ceiling type's. */
const KINDS = {
  floor: { family: 'Floor', listing: 'floor-types', command: 'floor.type.layers', deck: true, variable: true, types: floorTypes },
  ceiling: { family: 'Compound Ceiling', listing: 'ceiling-types', command: 'ceiling.type.layers', deck: false, variable: false, types: ceilingTypes },
};

/** The seven functions, in the other program's order and words, with their stored names and priorities. */
const FUNCTIONS = [
  ['structure', 'Structure', 1],
  ['substrate', 'Substrate', 2],
  ['thermal', 'Thermal/Air Layer', 3],
  ['finish', 'Finish 1', 4],
  ['finish_2', 'Finish 2', 5],
  ['membrane', 'Membrane Layer', null],
  ['structural_deck', 'Structural Deck', 1],
];
const priorityOf = (fn) => FUNCTIONS.find(([key]) => key === fn)?.[2] ?? null;
const WHERE = 'floor-type-properties';

/** The open box: null when shut. */
let box = null;

/** A stored thickness ("12.5 mm") as millimetres. */
const mmOf = (text) => Number.parseFloat(String(text));
/** Millimetres as the other program shows them: one decimal. */
const shown = (mm) => (Number.isFinite(mm) ? mm.toFixed(1) : '');

/** A type's layers and core as rows: its layers with the two boundary rows among them. */
function rowsOf(type) {
  const rows = [];
  const { top, bottom } = type.core;
  type.layers.forEach((layer, at) => {
    if (at === top) rows.push({ core: 'top' });
    if (at === bottom) rows.push({ core: 'bottom' });
    rows.push({
      function: layer.function,
      thickness: mmOf(layer.thickness),
      material: layer.material,
      variable: Boolean(layer.variable),
      wraps: Boolean(layer.wraps),
      structural: Boolean(layer.structural),
    });
  });
  if (bottom === type.layers.length) rows.push({ core: 'bottom' });
  return rows;
}

/** Rows back to what `floor.type.layers` takes: the layers and the core. */
function layersOf(rows) {
  const layers = [];
  const core = {};
  for (const row of rows) {
    if (row.core) core[row.core] = layers.length;
    else {
      // Structural Material is sent on every layer, so none ticked means none gives it.
      const layer = { function: row.function, thickness: `${row.thickness} mm`, material: row.material, structural: Boolean(row.structural) };
      if (row.variable) layer.variable = true;
      if (row.wraps) layer.wraps = true;
      layers.push(layer);
    }
  }
  return { core, layers };
}

const boundary = (rows, side) => rows.findIndex((row) => row.core === side);
/** Whether row `at` lies in the core. */
const inCore = (rows, at) => at > boundary(rows, 'top') && at < boundary(rows, 'bottom');

/** The first broken rule of the rows, in words: the other program's where read, else construct-slabs' rule in ours. */
function refusal(rows) {
  const number = (at) => String(at + 1).padStart(3);
  for (const [at, row] of rows.entries()) {
    if (row.core) continue;
    if (!(row.thickness >= 0)) return `Error: Row ${number(at)}: the thickness must be a number of millimetres, 0 or more`;
    if (row.thickness === 0 && row.function !== 'membrane' && row.function !== 'structural_deck') {
      return `Error: Row ${number(at)}: Zero Thickness Layer must have 'Membrane Layer' Function or be deleted`;
    }
    if (row.thickness > 0 && row.function === 'membrane') {
      return `Error: Row ${number(at)}: 'Membrane Layer' Function requires zero Thickness`;
    }
    if (row.variable && row.function === 'membrane') return `Error: Row ${number(at)}: a membrane keeps its thickness, so it cannot vary`;
  }
  for (const [at, row] of rows.entries()) {
    if (row.core) continue;
    if (row.wraps && inCore(rows, at)) return `Error: Row ${number(at)}: a layer in the core cannot wrap`;
    if (row.structural && !inCore(rows, at)) return `Error: Row ${number(at)}: only a layer in the core can give the structural material`;
  }
  if (!rows.some((row) => !row.core)) return 'Error: the type needs at least one layer';
  if (boundary(rows, 'top') > boundary(rows, 'bottom')) return 'Error: the core boundary above the core must come before the one below it';
  if (!rows.some((row, at) => !row.core && inCore(rows, at) && row.thickness > 0)) return 'Error: the core needs a layer thicker than 0';
  return null;
}

/** Opens Type Properties on the floor or ceiling type `typeId` (`kind`, a KINDS entry), as the server has it now (not a view kept from before an edit). */
async function openTypeProperties(kind, typeId) {
  if (!C.model) return;
  const open = openKey();
  const view = await api(`${modelUrl(C.model.id)}/${kind.listing}`);
  if (openKey() !== open) return; // the model was left while they came
  const type = view?.types.find((one) => one.id === typeId);
  if (!type) return;
  box = { kind, view, type, rows: rowsOf(type), changed: false, editing: null };
  render();
}

const selectHtml = (chg, options, current, extra = '') =>
  `<select class="inp" data-chg="${chg}"${extra}>${options.map(([key, words]) => `<option value="${key}"${key === current ? ' selected' : ''}>${esc(words)}</option>`).join('')}</select>`;

const thicknessOf = (rows) => rows.reduce((sum, row) => sum + (row.core ? 0 : row.thickness || 0), 0);

function typePropertiesHtml() {
  const { type, rows } = box;
  const row = (name, value, faint = false) => `<tr${faint ? ' class="faint"' : ''}><th>${esc(name)}</th><td>${value}</td></tr>`;
  return `<div class="wall-tp">
<table class="props"><tr><th>Family:</th><td>System Family: ${esc(box.kind.family)}</td></tr><tr><th>Type:</th><td>${esc(type.name)}</td></tr></table>
<p class="small"><b>Type Parameters</b></p>
<table class="props wall-tp-params"><tr><th>Parameter</th><th>Value</th></tr>
<tr class="grp"><th colspan="2">Construction</th></tr>
${row('Structure', '<button class="btn sm" data-act="stackfloortpstructure">Edit...</button>')}
${row('Default Thickness', `<span data-key="floortp-thickness">${shown(thicknessOf(rows))}</span>`, true)}
<tr class="grp"><th colspan="2">Materials and Finishes</th></tr>
${row('Structural Material', `<span data-key="floortp-structural">${esc(structuralName(rows))}</span>`, true)}
</table>${problem(WHERE)}</div>`;
}

/** The name of the material the type's structural layer is made of, or '' when no layer gives it. */
function structuralName(rows) {
  const row = rows.find((one) => !one.core && one.structural);
  if (!row) return '';
  return box.view.materials.find((m) => m.id === row.material)?.name ?? row.material;
}

function editAssemblyHtml() {
  const { type } = box;
  const { rows, chosen, error } = box.editing;
  const materials = box.view.materials.map((m) => [m.id, m.name ?? m.id]);
  const functions = FUNCTIONS.filter(([key]) => box.kind.deck || key !== 'structural_deck').map(([key, words]) => [key, words]);
  const body = rows.map((row, at) => {
    const pick = ` data-act="stackfloorearow" data-a="${at}"`;
    const head = `<td class="num"${pick}>${at + 1}</td>`;
    const on = at === chosen ? ' class="on"' : '';
    if (row.core) {
      return `<tr${on} data-core="${row.core}">${head}<td${pick}><b>Core Boundary</b></td><td></td><td${pick}><b>${row.core === 'top' ? 'Layers Above Wrap' : 'Layers Below Wrap'}</b></td><td><b>0.0</b></td><td></td><td></td><td></td></tr>`;
    }
    const core = inCore(rows, at);
    const tick = (key, checked, off, label) =>
      `<input type="checkbox" data-chg="flooreaflag" data-key="${key}" data-a="${at}" aria-label="${label}"${checked ? ' checked' : ''}${off ? ' disabled' : ''}>`;
    return `<tr${on}>${head}<td>${selectHtml('flooreafunction', functions, row.function, ` data-a="${at}" aria-label="Function"`)}</td>`
      + `<td class="faint">${priorityOf(row.function) ?? ''}</td>`
      + `<td>${selectHtml('flooreamaterial', materials, row.material, ` data-a="${at}" aria-label="Material"`)}</td>`
      + `<td><input class="inp" data-chg="flooreathickness" data-a="${at}" aria-label="Thickness" value="${shown(row.thickness)}"></td>`
      + `<td>${tick('wraps', row.wraps, core, 'Wraps')}</td>`
      + `<td>${tick('structural', row.structural, !core, 'Structural Material')}</td>`
      + `<td><input type="checkbox" data-chg="flooreavariable" data-a="${at}" aria-label="Variable"${row.variable ? ' checked' : ''}${box.kind.variable ? '' : ' disabled'}></td></tr>`;
  }).join('');
  const chosenRow = rows[chosen];
  const swap = (step) => {
    const other = rows[chosen + step];
    return !chosenRow || !other || (chosenRow.core && other.core);
  };
  const dis = (off) => (off ? ' disabled' : '');
  return `<div class="wall-ea" data-floor-assembly>
${error ? `<div class="wall-ea-error" role="alertdialog" aria-label="Revit"><p>${esc(error)}</p><button class="btn sm" data-act="stackflooreaclose">Close</button></div>` : ''}
<table class="props"><tr><th>Family:</th><td>${esc(box.kind.family)}</td></tr><tr><th>Type:</th><td>${esc(type.name)}</td></tr>
<tr><th>Total thickness:</th><td data-key="floorea-total">${shown(thicknessOf(rows))} (Default)</td></tr></table>
<fieldset><legend>Layers</legend>
<table class="props wall-ea-layers"><tr><th></th><th>Function</th><th>Priority</th><th>Material</th><th>Thickness</th><th>Wraps</th><th>Structural Material</th><th>Variable</th></tr>${body}</table>
<div class="pad"><button class="btn sm" data-act="stackflooreainsert"${dis(!chosenRow)}>Insert</button> <button class="btn sm" data-act="stackflooreaduplicate"${dis(!chosenRow || chosenRow.core)}>Duplicate</button> <button class="btn sm" data-act="stackflooreadelete"${dis(!chosenRow || chosenRow.core)}>Delete</button> <button class="btn sm" data-act="stackflooreaup"${dis(swap(-1))}>Up</button> <button class="btn sm" data-act="stackflooreadown"${dis(swap(1))}>Down</button></div></fieldset></div>`;
}

function render() {
  if (!box) return;
  if (box.editing) {
    openDlg('Edit Assembly', editAssemblyHtml(), '<button class="btn" data-act="stackflooreacancel">Cancel</button><button class="btn pri" data-act="stackflooreaok">OK</button>');
  } else {
    openDlg('Type Properties', typePropertiesHtml(),
      `<button class="btn" data-act="stackfloortpcancel">Cancel</button><button class="btn" data-act="stackfloortpapply"${box.changed ? '' : ' disabled'}>Apply</button><button class="btn pri" data-act="stackfloortpok">OK</button>`);
  }
}

/** Sends what Type Properties holds as one step. */
function apply() {
  if (!box?.changed) return;
  manage(box.kind.command, { type: box.type.id, ...layersOf(box.rows) }, WHERE);
  box.changed = false;
}

ACT.stackfloortpstructure = () => {
  box.editing = { rows: structuredClone(box.rows), chosen: null, error: null };
  render();
};
ACT.stackfloortpapply = () => { apply(); render(); };
ACT.stackfloortpok = () => { apply(); box = null; closeDlg(); };
ACT.stackfloortpcancel = () => { box = null; closeDlg(); };

const editing = () => box?.editing;
const redraw = () => render();
ACT.stackfloorearow = (cell) => { editing().chosen = Number(cell.dataset.a); redraw(); };
CHG.flooreafunction = (select) => {
  const row = editing().rows[Number(select.dataset.a)];
  row.function = select.value;
  if (row.function === 'membrane') row.variable = false;
  editing().chosen = Number(select.dataset.a);
  redraw();
};
CHG.flooreamaterial = (select) => { editing().rows[Number(select.dataset.a)].material = select.value; redraw(); };
CHG.flooreathickness = (input) => {
  const typed = input.value.trim() === '' ? Number.NaN : Number(input.value);
  editing().rows[Number(input.dataset.a)].thickness = typed;
  redraw();
};
CHG.flooreaflag = (input) => {
  const { rows } = editing();
  // One layer at most gives the structural material: ticking one clears the others.
  if (input.checked && input.dataset.key === 'structural') for (const row of rows) if (!row.core) row.structural = false;
  rows[Number(input.dataset.a)][input.dataset.key] = input.checked;
  redraw();
};
CHG.flooreavariable = (input) => {
  const { rows } = editing();
  // One layer at most varies: ticking one clears the others.
  if (input.checked) for (const row of rows) if (!row.core) row.variable = false;
  rows[Number(input.dataset.a)].variable = input.checked;
  redraw();
};
ACT.stackflooreainsert = () => {
  const ea = editing();
  const at = ea.chosen;
  const beside = ea.rows[at]?.core ? ea.rows.find((row) => !row.core) : ea.rows[at];
  // As read: Structure, <the material beside it>, 0.0, nothing ticked, above the chosen row, chosen.
  ea.rows.splice(at, 0, { function: 'structure', thickness: 0, material: beside?.material ?? box.view.materials[0]?.id, variable: false, wraps: false, structural: false });
  redraw();
};
ACT.stackflooreaduplicate = () => {
  const ea = editing();
  ea.rows.splice(ea.chosen, 0, { ...ea.rows[ea.chosen], variable: false, structural: false });
  redraw();
};
ACT.stackflooreadelete = () => {
  const ea = editing();
  ea.rows.splice(ea.chosen, 1);
  ea.chosen = Math.min(ea.chosen, ea.rows.length - 1);
  redraw();
};
const move = (step) => {
  const ea = editing();
  const from = ea.chosen;
  const to = from + step;
  [ea.rows[from], ea.rows[to]] = [ea.rows[to], ea.rows[from]];
  ea.chosen = to;
  // A layer that changed zone keeps its flags true to it: into the core it stops wrapping, out of
  // it it stops giving the structural material (a boundary row moved changes the zone of the layer
  // it passed).
  ea.rows.forEach((row, at) => {
    if (row.core) return;
    if (inCore(ea.rows, at)) row.wraps = false;
    else row.structural = false;
  });
  redraw();
};
ACT.stackflooreaup = () => move(-1);
ACT.stackflooreadown = () => move(1);
ACT.stackflooreaclose = () => { editing().error = null; redraw(); };
ACT.stackflooreacancel = () => { box.editing = null; render(); };
ACT.stackflooreaok = () => {
  const ea = editing();
  const error = refusal(ea.rows);
  if (error) {
    ea.error = error;
    redraw();
    return;
  }
  box.rows = ea.rows;
  box.changed = true;
  box.editing = null;
  render();
};

// A floor type or a ceiling type: one its types' view lists (its id); asking reads them in the
// background, and the side panel is drawn again when they come.
for (const [id, kind] of [['floor-type', KINDS.floor], ['ceiling-type', KINDS.ceiling]]) {
  register.typeEditors({
    id,
    edits: (view) => Boolean(kind.types()?.types.some((type) => type.id === view.type?.id)),
    open: (typeId) => { openTypeProperties(kind, typeId); },
  });
}

export { layersOf, refusal, rowsOf };
