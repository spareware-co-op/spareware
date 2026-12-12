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
//
// "<< Preview" opens the preview beside the rows (read 12 Dec 2026): View "Floor Plan: Modify type
// attributes" draws a length of the layers, "Section: Modify type attributes" the wall up its Sample
// Height, exterior on the left, the chosen row's layer outlined; the wheel zooms it about the
// pointer. In the section, Modify Vertical Structure's Modify (a toggle; while it is on no row is
// chosen and Insert, Duplicate, Delete, Up and Down are greyed) lets a layer's top or bottom edge be
// picked: a padlock shows there, closed, and a click opens it, so the layer runs past its wall's top
// or base by the wall's Top or Base Extension Distance (its `extends`, job 28.35), or closes it again.
// A membrane has no edge to pick. Split Region, Merge Regions and Assign Layers cut the section into
// regions so a layer changes up the wall's height (job 28.35, ./wall-type-regions.js); with regions,
// Modify picks a region's top or bottom edge. Sweeps and Reveals are not built yet, so they stay
// greyed. The Sample Height is kept with the type, as the other program keeps it (read 12 Dec
// 2026), and with it the cut-off height its boundaries are sorted by.

import { register } from '../../core/registry.js';
import { manage, problem } from '../../core/problems.js';
import { C, api, modelUrl, openKey } from '../../core/state.js';
import { wallTypes } from './wall.js';
import { assign, fromSent, merge, nearestEdge, plainRegions, regionAt, split, svgOf, toSent, withSample } from './wall-type-regions.js';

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
const VIEWS = [['plan', 'Floor Plan: Modify type attributes'], ['section', 'Section: Modify type attributes']];
/** The preview's size on the page, in pixels. */
const [PREVIEW_W, PREVIEW_H] = [300, 420];
/** Whether the preview is open, and which view it shows: kept from one opening of the box to the next. */
const PREVIEW = { open: false, view: 'plan' };
/** A layer's `extends` as the edges it runs past, and back. */
const EDGES = { none: [], top: ['top'], bottom: ['bottom'], both: ['top', 'bottom'] };
const extendsOf = (top, bottom) => (top && bottom ? 'both' : top ? 'top' : bottom ? 'bottom' : 'none');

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
      extends: layer.extends ?? 'none',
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
      if (row.extends && row.extends !== 'none') layer.extends = row.extends;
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
  box = { view, type, rows: rowsOf(type.assembly), wrap, vertical: fromSent(type.assembly.vertical), changed: false, editing: null };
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

/** Each layer row's place across the wall from its exterior face, in millimetres: `{at, row, from, to}`. */
function across(rows) {
  let at = 0;
  const out = [];
  rows.forEach((row, index) => {
    if (row.core) return;
    const thick = Number.isFinite(row.thickness) ? Math.max(row.thickness, 0) : 0;
    out.push({ at: index, row, from: at, to: at + thick });
    at += thick;
  });
  return out;
}

/** The preview's drawing of the rows: its view box fits them unless the wheel has zoomed it. */
function previewSvg(ea) {
  const layers = across(ea.rows);
  const total = layers.at(-1)?.to ?? 0;
  const section = PREVIEW.view === 'section';
  const [w, h] = section ? [total, ea.vertical.sample] : [Math.max(2 * total, 1), total];
  const pad = Math.max(w, h) * 0.05 || 1;
  const vb = ea.vb ?? { x: -pad, y: -pad, w: w + 2 * pad, h: h + 2 * pad };
  const per = Math.max(vb.w / PREVIEW_W, vb.h / PREVIEW_H);
  const cut = (material) => box.view.materials.find((m) => m.id === material)?.cut ?? '#000000';
  let g = '';
  const regions = section ? ea.vertical.regions : null;
  if (regions) g += svgOf(ea.vertical, (layer) => esc(cut(layers[layer]?.row.material)), layerOfRow(ea.rows, ea.chosen), per);
  for (const { at, row, from, to } of regions ? [] : layers) {
    if (to === from) continue;
    const chosen = at === ea.chosen ? ' class="wall-ea-chosen"' : '';
    const [x, y, rw, rh] = section ? [from, 0, to - from, h] : [0, from, w, to - from];
    g += `<rect${chosen} data-layer="${at}" x="${x}" y="${y}" width="${rw}" height="${rh}" fill="${esc(cut(row.material))}" stroke="${at === ea.chosen ? '#2a5bd7' : 'none'}" stroke-width="${2 * per}"/>`;
  }
  // The core's two boundaries, as the other program draws them in the plan.
  if (!section) {
    for (const side of ['exterior', 'interior']) {
      const index = ea.rows.findIndex((row) => row.core === side);
      const y = layers.filter((layer) => layer.at < index).at(-1)?.to ?? 0;
      g += `<line x1="0" y1="${y}" x2="${w}" y2="${y}" stroke="#00b050" stroke-width="${per}"/>`;
    }
  }
  if (section && ea.modify && regions) g += regionEdgesSvg(ea, per);
  if (section && ea.modify && !regions) {
    for (const { at, from, to } of layers) {
      if (to === from) continue;
      for (const [edge, y] of [['top', 0], ['bottom', h]]) {
        const on = ea.edge?.at === at && ea.edge.edge === edge;
        g += `<line class="wall-ea-edge${on ? ' on' : ''}" data-act="stackwalleaedge" data-a="${at}" data-edge="${edge}" role="button" aria-label="The ${edge} edge of row ${at + 1}" x1="${from}" y1="${y}" x2="${to}" y2="${y}" stroke="${on ? '#2a5bd7' : 'transparent'}" stroke-width="${(on ? 3 : 10) * per}"/>`;
      }
    }
    if (ea.edge && layers.some((layer) => layer.at === ea.edge.at && layer.to > layer.from)) g += padlockSvg(ea, layers, h, per);
  }
  return `<svg viewBox="${vb.x} ${vb.y} ${vb.w} ${vb.h}" data-preview="${PREVIEW.view}" data-tool="${ea.tool ?? ''}" role="img" aria-label="Preview">${g}</svg>`;
}

/** The index among the layers (from the exterior face) of the layer row `at`; null for a core
 *  boundary row or none. */
function layerOfRow(rows, at) {
  if (at === null || at === undefined || !rows[at] || rows[at].core) return null;
  return rows.slice(0, at).filter((row) => !row.core).length;
}

/** With regions, Modify's edges: each region's top or bottom where it touches the wall's, and the
 *  padlock on the picked one (a region extends past the top or base, one at a time). */
function regionEdgesSvg(ea, per) {
  const { sample, regions } = ea.vertical;
  let g = '';
  regions.forEach((region, k) => {
    const [x0, x1] = region.across;
    for (const [edge, touches, y] of [['top', region.up[1].top === 0, 0], ['bottom', region.up[0].base === 0, sample]]) {
      if (!touches) continue;
      const on = ea.edge?.region === k && ea.edge.edge === edge;
      g += `<line class="wall-ea-edge${on ? ' on' : ''}" data-act="stackwalleaedge" data-region="${k}" data-edge="${edge}" role="button" aria-label="The ${edge} edge of region ${k + 1}" x1="${x0}" y1="${y}" x2="${x1}" y2="${y}" stroke="${on ? '#2a5bd7' : 'transparent'}" stroke-width="${(on ? 3 : 10) * per}"/>`;
    }
  });
  if (ea.edge && Number.isInteger(ea.edge.region) && regions[ea.edge.region]) {
    const region = regions[ea.edge.region];
    const layers = [{ at: ea.edge.region, from: region.across[0], to: region.across[1] }];
    g += padlockSvg({ edge: { at: ea.edge.region, edge: ea.edge.edge }, rows: { [ea.edge.region]: { extends: region.extends } } }, layers, sample, per);
  }
  return g;
}

/** The padlock on the picked edge: closed while the layer is locked there, open once it is not. */
function padlockSvg(ea, layers, h, per) {
  const { at, edge } = ea.edge;
  const layer = layers.find((one) => one.at === at);
  const open = EDGES[ea.rows[at].extends ?? 'none'].includes(edge);
  const size = 14 * per;
  const cx = (layer.from + layer.to) / 2;
  // Just inside the strip at the picked edge: the view box leaves 5% of the sample height above
  // and below it (about 19 pixels unzoomed), too little for a padlock drawn outside, and zooming
  // about the edge keeps the edge where it was, so one drawn outside would never come into view.
  const top = edge === 'top' ? 0.4 * size : h - 1.6 * size;
  const body = `<rect x="${cx - size / 2}" y="${top + size * 0.45}" width="${size}" height="${size * 0.7}" rx="${size * 0.1}" fill="#f2c200" stroke="#000" stroke-width="${per}"/>`;
  const lift = open ? size * 0.35 : 0;
  const shackle = `<path d="M ${cx - size * 0.3} ${top + size * 0.45 - lift} V ${top + size * 0.2 - lift} A ${size * 0.3} ${size * 0.3} 0 0 1 ${cx + size * 0.3} ${top + size * 0.2 - lift} V ${top + size * 0.45 - (open ? lift : 0)}" fill="none" stroke="#000" stroke-width="${1.5 * per}"/>`;
  return `<g class="wall-ea-padlock" data-act="stackwalleapadlock" data-open="${open}" role="button" aria-label="${open ? 'Lock' : 'Unlock'} the ${edge} of row ${at + 1}">${body}${shackle}<rect x="${cx - size}" y="${top - size * 0.2}" width="${2 * size}" height="${1.6 * size}" fill="transparent"/></g>`;
}

function previewHtml(ea) {
  return `${previewSvg(ea)}<label class="small">View: ${selectHtml('walleaview', VIEWS, PREVIEW.view, ' aria-label="View"')}</label>`;
}

function editAssemblyHtml() {
  const { type } = box;
  const ea = box.editing;
  const { rows, chosen, wrap, error } = ea;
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
  const dis = (off) => (off || ea.modify ? ' disabled' : '');
  // Modify and the region tools only while the preview shows the section; Sweeps and Reveals are not
  // built yet.
  const inSection = PREVIEW.open && PREVIEW.view === 'section';
  const modify = `<button class="btn sm${ea.modify ? ' on' : ''}" data-act="stackwalleamodify" aria-pressed="${ea.modify}"${inSection ? '' : ' disabled'}>Modify</button>`;
  const tool = (key, words) =>
    `<button class="btn sm${ea.tool === key ? ' on' : ''}" data-act="stackwalleatool" data-a="${key}" aria-pressed="${ea.tool === key}"${inSection ? '' : ' disabled'}>${words}</button>`;
  const greyed = [tool('merge', 'Merge Regions'), '<button class="btn sm" disabled>Sweeps</button>', tool('assign', 'Assign Layers'), tool('split', 'Split Region'), '<button class="btn sm" disabled>Reveals</button>'].join(' ');
  const html = `<div class="wall-ea">
${error ? `<div class="wall-ea-error" role="alertdialog" aria-label="Revit"><p>${esc(error)}</p><button class="btn sm" data-act="stackwalleaclose">Close</button></div>` : ''}
<table class="props"><tr><th>Family:</th><td>Basic Wall</td></tr><tr><th>Type:</th><td>${esc(type.name)}</td></tr>
<tr><th>Total thickness:</th><td data-key="wallea-total">${shown(widthOf(rows))} (Default)</td></tr>
<tr><th>Sample Height:</th><td><input class="inp num" data-chg="walleasample" aria-label="Sample Height" value="${shown(ea.vertical.sample)}"></td></tr></table>
<fieldset><legend>Layers</legend><p class="small center">EXTERIOR SIDE</p>
<table class="props wall-ea-layers"><tr><th></th><th>Function</th><th>Priority</th><th>Material</th><th>Thickness</th><th>Wraps</th><th>Structural Material</th><th>Variable</th></tr>${body}</table>
<p class="small center">INTERIOR SIDE</p>
<div class="pad"><button class="btn sm" data-act="stackwalleainsert"${dis(!chosenRow)}>Insert</button> <button class="btn sm" data-act="stackwalleaduplicate"${dis(!chosenRow || chosenRow.core)}>Duplicate</button> <button class="btn sm" data-act="stackwalleadelete"${dis(!chosenRow || chosenRow.core)}>Delete</button> <button class="btn sm" data-act="stackwalleaup"${dis(swap(-1))}>Up</button> <button class="btn sm" data-act="stackwalleadown"${dis(swap(1))}>Down</button></div></fieldset>
<fieldset><legend>Default Wrapping</legend><label>At Inserts: ${selectHtml('walleainserts', AT_INSERTS, wrap.inserts, ' aria-label="At Inserts"')}</label> <label>At Ends: ${selectHtml('walleaends', AT_ENDS, wrap.ends, ' aria-label="At Ends"')}</label></fieldset>
<fieldset><legend>Modify Vertical Structure (Section Preview only)</legend>${modify} ${greyed}</fieldset></div>`;
  return PREVIEW.open ? `<div class="wall-ea-split"><div class="wall-ea-preview">${previewHtml(ea)}</div>${html}</div>` : html;
}

/** Draws the preview again alone, so the wheel and the edges do not move the focus. */
function redrawPreview() {
  const pane = document.querySelector('#dlg-b .wall-ea-preview');
  if (pane && box?.editing) pane.innerHTML = previewHtml(box.editing);
}

function render() {
  if (!box) return;
  if (box.editing) {
    const preview = `<button class="btn" data-act="stackwalleapreview">${PREVIEW.open ? 'Preview &gt;&gt;' : '&lt;&lt; Preview'}</button>`;
    openDlg('Edit Assembly', editAssemblyHtml(), `${preview}<button class="btn" data-act="stackwalleacancel">Cancel</button><button class="btn pri" data-act="stackwalleaok">OK</button>`);
  } else {
    openDlg('Type Properties', typePropertiesHtml(),
      `<button class="btn" data-act="stackwalltpcancel">Cancel</button><button class="btn" data-act="stackwalltpapply"${box.changed ? '' : ' disabled'}>Apply</button><button class="btn pri" data-act="stackwalltpok">OK</button>`);
  }
}

/** Sends what Type Properties holds as one step. */
function apply() {
  if (!box?.changed) return;
  manage('wall.type.layers', { type: box.type.id, assembly: { ...assemblyOf(box.rows, box.wrap), vertical: toSent(box.vertical) } }, WHERE);
  box.changed = false;
}

ACT.stackwalltpstructure = () => {
  box.editing = { rows: structuredClone(box.rows), wrap: { ...box.wrap }, vertical: structuredClone(box.vertical), chosen: null, error: null, modify: false, tool: null, edge: null, vb: null };
  render();
};
CHG.walltpinserts = (select) => { box.wrap.inserts = select.value; box.changed = true; render(); };
CHG.walltpends = (select) => { box.wrap.ends = select.value; box.changed = true; render(); };
ACT.stackwalltpapply = () => { apply(); render(); };
ACT.stackwalltpok = () => { apply(); box = null; closeDlg(); };
ACT.stackwalltpcancel = () => { box = null; closeDlg(); };

const editing = () => box?.editing;
const redraw = () => render();
ACT.stackwallearow = (cell) => {
  if (editing().modify || (editing().tool && editing().tool !== 'assign')) return; // no row is chosen while Modify, Split or Merge is on
  editing().chosen = Number(cell.dataset.a);
  redraw();
};
CHG.walleafunction = (select) => {
  const row = editing().rows[Number(select.dataset.a)];
  // The priority is kept, but a membrane has none and a layer that was one takes its new function's.
  if (select.value === 'membrane' || row.function === 'membrane') row.priority = priorityOf(select.value);
  // A membrane has no region, so nothing of it runs past the wall's top or base.
  if (select.value === 'membrane') row.extends = 'none';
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
  ea.rows.splice(at, 0, { function: 'structure', thickness: 0, material: beside?.material ?? box.view.materials[0]?.id, priority: 1, wraps: zone !== 'core', structural: false, variable: false, extends: 'none' });
  redraw();
};
ACT.stackwalleaduplicate = () => {
  const ea = editing();
  // The copy goes above the original and is chosen; it does not give the structural material (read).
  // A copy is a layer of its own, locked at its top and bottom until it is unlocked (not read).
  const copy = { ...ea.rows[ea.chosen], structural: false, variable: false, extends: 'none' };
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
ACT.stackwalleapreview = () => {
  PREVIEW.open = !PREVIEW.open;
  // Modify is the section preview's: closing the preview ends it.
  if (!PREVIEW.open) Object.assign(editing(), { modify: false, edge: null });
  redraw();
};
CHG.walleaview = (select) => {
  PREVIEW.view = select.value;
  Object.assign(editing(), { vb: null, edge: null, modify: select.value === 'section' && editing().modify });
  redraw();
};
CHG.walleasample = (input) => {
  const ea = editing();
  const changed = withSample(ea.vertical, Number(input.value));
  if (changed.error) ea.error = `Error: ${changed.error}`;
  else Object.assign(ea, { vertical: changed.vertical, vb: null });
  redraw();
};
ACT.stackwalleamodify = () => {
  const ea = editing();
  Object.assign(ea, { modify: !ea.modify, tool: null, edge: null, chosen: null });
  redraw();
};
// Split Region, Merge Regions and Assign Layers: one at a time, and not with Modify; a second press
// ends it. Assign Layers gives regions the chosen row's layer, so a row may be chosen while it is on.
ACT.stackwalleatool = (button) => {
  const ea = editing();
  const key = button.dataset.a;
  Object.assign(ea, { tool: ea.tool === key ? null : key, modify: false, edge: null });
  if (key !== 'assign') ea.chosen = null;
  redraw();
};
ACT.stackwalleaedge = (line) => {
  editing().edge = line.dataset.region === undefined
    ? { at: Number(line.dataset.a), edge: line.dataset.edge }
    : { region: Number(line.dataset.region), edge: line.dataset.edge };
  redrawPreview();
};
ACT.stackwalleapadlock = () => {
  const ea = editing();
  if (Number.isInteger(ea.edge.region)) {
    const region = ea.vertical.regions[ea.edge.region];
    const edges = new Set(EDGES[region.extends ?? 'none']);
    if (edges.has(ea.edge.edge)) edges.delete(ea.edge.edge);
    else edges.add(ea.edge.edge);
    region.extends = extendsOf(edges.has('top'), edges.has('bottom'));
    redrawPreview();
    return;
  }
  const row = ea.rows[ea.edge.at];
  const edges = new Set(EDGES[row.extends ?? 'none']);
  if (edges.has(ea.edge.edge)) edges.delete(ea.edge.edge);
  else edges.add(ea.edge.edge);
  row.extends = extendsOf(edges.has('top'), edges.has('bottom'));
  redrawPreview();
};
// The wheel over the preview zooms it about the pointer.
document.addEventListener(
  'wheel',
  (event) => {
    const svg = event.target.closest?.('#dlg-b .wall-ea-preview svg');
    const ea = box?.editing;
    if (!svg || !ea) return;
    event.preventDefault();
    const [x, y, w, h] = svg.getAttribute('viewBox').split(' ').map(Number);
    const rect = svg.getBoundingClientRect();
    const per = Math.max(w / rect.width, h / rect.height);
    const mx = x - (rect.width * per - w) / 2 + (event.clientX - rect.left) * per;
    const my = y - (rect.height * per - h) / 2 + (event.clientY - rect.top) * per;
    const f = event.deltaY < 0 ? 0.8 : 1.25;
    ea.vb = { x: mx - (mx - x) * f, y: my - (my - y) * f, w: w * f, h: h * f };
    redrawPreview();
  },
  { passive: false },
);
// A press in the section with Split Region, Merge Regions or Assign Layers on: the region under the
// pointer, worked out from the picture's view box as the wheel works it out.
document.addEventListener('click', (event) => {
  const svg = event.target.closest?.('#dlg-b .wall-ea-preview svg[data-preview="section"]');
  const ea = box?.editing;
  if (!svg || !ea?.tool) return;
  const [x, y, w, h] = svg.getAttribute('viewBox').split(' ').map(Number);
  const rect = svg.getBoundingClientRect();
  const per = Math.max(w / rect.width, h / rect.height);
  const mx = x - (rect.width * per - w) / 2 + (event.clientX - rect.left) * per;
  const my = y - (rect.height * per - h) / 2 + (event.clientY - rect.top) * per;
  const { sample } = ea.vertical;
  const up = sample - my;
  // The plain type's regions are its layers, each from base to top; once there are regions, the
  // layers' own extension is its region's.
  if (!ea.vertical.regions) {
    const layers = across(ea.rows).map(({ row, from, to }) => ({ from, to, extends: row.extends }));
    ea.vertical.regions = plainRegions(layers);
    for (const row of ea.rows) if (!row.core) row.extends = 'none';
  }
  const { regions } = ea.vertical;
  const k = regionAt(regions, sample, mx, up);
  if (k < 0) return;
  const near = nearestEdge(regions[k], sample, mx, up, per, per);
  let changed = null;
  if (ea.tool === 'split') changed = split(ea.vertical, k, near.way, mx, up);
  else if (ea.tool === 'merge') changed = merge(regions, sample, k, near.edge);
  else if (ea.tool === 'assign') {
    const layer = layerOfRow(ea.rows, ea.chosen);
    if (layer !== null) changed = assign(regions, k, layer);
  }
  if (changed) ea.vertical.regions = changed;
  redrawPreview();
});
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
  box.vertical = ea.vertical;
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
