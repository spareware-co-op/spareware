// Tool: sites (the Site tool, a site's tiles in every floor plan, and its properties). Job 14.16.

import { register } from '../../core/registry.js';
import { C, api, modelUrl, say } from '../../core/state.js';
import { fillAgain, nearestMm, steps, storedMm } from '../../core/shapes.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS, UNDOING } from '../../core/undo.js';
import { paramsFor, refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw, snap } from '../../core/plan.js';
import { readOnlyTable } from './floor.js';
import { inBox, pointsIdOf, tileOf } from './site-cells.js';

// --- Sites: the ground from its survey points, kept a cell at a time ---
// A site is the ground as a solid, made by the server from survey points: each a place in plan and
// an elevation from the project's zero, so a site stands on no level and every floor plan holds it.
// The server keeps it as records (construct-site's FORMAT.md): the site's own (its settings and its
// outline), one per cell of its grid holding that cell's points, and one tile per cell its ground
// reaches into. Only a tile has a shape, so the plan's elements are the tiles (register.elements,
// `everyPlan`: the page lists them by their kind with each level), and the page loads only the
// tiles of the cells in its view (`near`): a site of thousands of cells costs the page the few it
// shows. The page keeps each site's own record beside them (`SITES`, listed by kind as the model
// opens and again after an entry that may change one), for its settings and its cell size.
//
// The Site tool takes a click for each point, at the elevation typed in the properties palette,
// and Enter, or Make site, sends one `site.create` with the points, the cell size, the thickness
// under the lowest point, the material and the contour rule (an interval, and how many contours
// make a major one). A selected tile's palette changes its site's name and settings (`site.set`),
// and each point of the tile's cell by its place (`site.point`, which also adds one, and
// `site.point.delete`); Delete site removes every record of it (`site.delete`). The page works out
// nothing: the server fills each tile (`/filled/<tile>`) with its ground's outline in the cell and
// the site's contours there, each at its elevation and marked major or not, and the plan draws
// those, the site's own edge (not the cell's sides) as the ground's edge and each major contour
// thicker, with its elevation. A refusal is the server's words, beside the tool or the field that
// caused it. Import survey makes a site from a survey file or drawing instead of clicks (below).

const SITE_KIND = 'site';
const TILE_KIND = 'site.tile';
const POINTS_KIND = 'site.points';
const isTile = (record) => record?.kind === TILE_KIND;

// The tool's options, as typed, and the points clicked so far ({ x, y } in millimetres, and the
// elevation typed when each was clicked).
const SITE = { name: 'Site', elevation: '0', cell: '50 m', thickness: '1 m', material: 'earth-average', interval: '1 m', major: '5', picks: [] };
C.siteTool = SITE; // the browser test reads this
// Each site's own record by its ID, with its hash: { hash, record }.
const SITES = new Map();
C.sites = SITES; // the browser test reads this
// The points of the selected tile's cell: its tile, its points record's ID, and its points as
// stored ([x, y, z] in grid steps), null until they are in.
const PANEL = { tile: null, id: null, points: null };
C.sitePanel = PANEL; // the browser test reads this

DTOOLS.architecture.push(['site', 'Site', 'pin', 'Click each survey point at the elevation typed in the properties palette, then press Enter to make the ground.']);
TOOLNAME.site = 'site';
Object.assign(WORDS, {
  'site.create': 'made a site',
  'site.point': 'changed a point of a site',
  'site.points': 'added points to a site',
  'site.point.delete': 'took a point off a site',
  'site.set': 'changed a site',
  'site.delete': 'deleted a site',
});
Object.assign(STEP_WORDS, {
  'site.create': 'making a site',
  'site.point': 'a point of a site',
  'site.points': 'adding points to a site',
  'site.point.delete': 'taking a point off a site',
  'site.set': 'changing a site',
  'site.delete': 'deleting a site',
});

const sketching = () => S.tool === 'site' && SITE.picks.length > 0;
/** A length in grid steps as typed millimetres, exactly (a step is 1/6400 mm, so the decimal ends). */
const typedSteps = (value) => `${value / 6400} mm`;
/** A major count as sent: a whole number as a number, anything else as typed, for the server to refuse. */
const count = (text) => (/^\d+$/.test(text.trim()) ? Number(text.trim()) : text);
/** The site of the selected tile, if a tile is selected. */
const selectedSite = () => (S.sel ? tileOf(S.sel)?.site : undefined);
/** A site's cell size in grid steps, once its record is in. */
const cellSteps = (site) => {
  const record = SITES.get(site)?.record;
  return record ? steps(record.recipe.args.cell) : undefined;
};

/** Every site's own record, listed by its kind; only the newest ask's answer is kept. */
let sitesAsked = 0;
async function loadSites() {
  if (!C.model) return;
  const model = C.model.id;
  sitesAsked += 1;
  const asked = sitesAsked;
  const still = () => asked === sitesAsked && C.model?.id === model;
  let listed;
  try {
    listed = await api(`${modelUrl(model)}/kind/${SITE_KIND}`);
  } catch {
    return;
  }
  const records = await Promise.all(
    Object.entries(listed.pieces).map(async ([id, hash]) => {
      const known = SITES.get(id);
      return [id, known?.hash === hash ? known : { hash, record: await api(`${modelUrl(model)}/record/${hash}`) }];
    }),
  );
  if (!still()) return;
  SITES.clear();
  for (const [id, held] of records) SITES.set(id, held);
  queueDraw();
  refreshSide();
}

/** The selected tile's cell's points: the record `hash` names (none: the cell holds no point). */
async function loadPanelPoints(hash) {
  const { tile, id } = PANEL;
  let points = [];
  if (hash) {
    const record = await api(`${modelUrl(C.model.id)}/record/${hash}`);
    points = record.recipe.args.points;
  }
  if (PANEL.tile !== tile || PANEL.id !== id) return;
  PANEL.points = points;
  refreshSide();
  queueDraw();
}

/** The points of `tile`'s cell, asked for once it is selected. */
function panelFor(tile) {
  if (PANEL.tile === tile) return;
  const at = tileOf(tile);
  Object.assign(PANEL, { tile, id: pointsIdOf(at.site, at.i, at.j), points: null });
  const { id } = PANEL;
  api(`${modelUrl(C.model.id)}/kind/${POINTS_KIND}`)
    .then((listed) => (PANEL.id === id ? loadPanelPoints(listed.pieces[id]) : undefined))
    .catch(() => {});
}

/**
 * Whether the tile `id` may be in the view's box `[x0, y0, x1, y1]` (millimetres): its cell's
 * square meets it, at its site's cell size, or at any size a site may have before the site's record
 * is in (site-cells.js). Not a tile: nothing to say.
 */
function near(id, box) {
  const size = cellSteps(tileOf(id)?.site);
  return inBox(id, box, size === undefined ? undefined : size / 6400);
}

/** After an entry that may change a site (a site command, an undo, a redo, a site's own record). */
function siteEntry(entry) {
  const changed = new Set(entry.changes.map((change) => String(change.piece)));
  if (!/^site\./.test(entry.cmd) && !UNDOING.has(entry.cmd) && ![...changed].some((id) => SITES.has(id))) return;
  loadSites();
  const points = entry.changes.find((change) => String(change.piece) === PANEL.id);
  if (points) {
    PANEL.points = null;
    loadPanelPoints(points.after);
  }
  // A tile's record names only its site and its cell: what it is filled with changes when its
  // site's record or the points it read do, or the points of a cell round it.
  fillAgain(entry.target, C.elements, entry.seq, (el) => isTile(el) && readsChanged(el, changed));
}

/** Whether `changed` holds what the tile `el` reads. */
function readsChanged(el, changed) {
  const tile = tileOf(el.id);
  if (!tile || changed.has(tile.site)) return Boolean(tile);
  for (let di = -1; di <= 1; di += 1) {
    for (let dj = -1; dj <= 1; dj += 1) if (changed.has(pointsIdOf(tile.site, tile.i + di, tile.j + dj))) return true;
  }
  return (C.elements.get(el.id)?.fill?.recipe?.args?.reads ?? []).some((id) => changed.has(id));
}

function siteHint() {
  const n = SITE.picks.length;
  return n < 3
    ? `<b>Site:</b> click ${n ? 'the next point' : 'the first point'}${n ? ` (${n} clicked)` : ''}, at the elevation typed in the properties palette. Esc to stop.`
    : `<b>Site:</b> ${n} points. Click another, or press Enter to make the site. Esc to start again.`;
}

/** The points clicked are sent as one site. */
function makeSite() {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (SITE.picks.length < 3) {
    say('A site needs at least three points.');
    return;
  }
  const args = {
    element: newId('S'),
    name: SITE.name,
    points: SITE.picks.map((p) => ({ x: `${p.x} mm`, y: `${p.y} mm`, elevation: p.elevation })),
    cell: SITE.cell,
    thickness: SITE.thickness,
    material: SITE.material,
    interval: SITE.interval,
    major: count(SITE.major),
  };
  manage('site.create', args, 'site-create', () => {
    SITE.picks = [];
    $('#hint').innerHTML = hint();
    refreshSide();
    queueDraw();
  });
}

/** A click in the plan with the tool: the next point, at the elevation typed. */
function placePoint(at) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  SITE.picks.push({ x: snap(at.x), y: snap(at.y), elevation: SITE.elevation });
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The points clicked so far, each with its elevation; selected, the points of the tile's cell. */
function siteSketch(scale) {
  let svg = '';
  if (S.tool !== 'site') {
    SITE.picks = [];
    const site = selectedSite();
    if (site && PANEL.tile === S.sel) {
      for (const [x, y, z] of PANEL.points ?? []) {
        const [px, py] = [nearestMm(x), nearestMm(y)];
        svg += `<circle class="site-point sel" data-site-point="${px},${py}" cx="${px}" cy="${py}" r="${n0(60 * scale)}"/>`;
        svg += TX(px, py - 160, scale, esc(String(z / 6400)), 'site-point-elevation', 180);
      }
    }
    return svg;
  }
  for (const [i, p] of SITE.picks.entries()) {
    svg += `<circle class="apf site-sketch" data-site-pick="${i}" cx="${n0(p.x)}" cy="${n0(p.y)}" r="${n0(60 * scale)}"/>`;
    svg += TX(p.x, p.y - 200, scale, esc(p.elevation), 'site-sketch site-pick-elevation', 200);
  }
  return svg;
}

document.addEventListener('keydown', (event) => {
  if (!sketching() || event.target.closest?.('input,textarea,select,button')) return;
  if (event.key === 'Escape') {
    SITE.picks = [];
    $('#hint').innerHTML = hint();
    refreshSide();
    queueDraw();
  } else if (event.key === 'Enter') {
    event.preventDefault();
    makeSite();
  }
});

// --- Importing a survey: a file read by the server, the groups kept, the site made in parts ---
// The person picks a survey file (columns of text, LandXML, or a DXF or DWG drawing); the page
// posts it to the server's survey read (`/survey`, server/src/survey.rs) with the choices made so
// far, and shows the answer: a text file's first rows to pick the east, north, elevation and code
// columns from, the unit, every group (a code, a surface, a drawing's layer) with its points and
// lines to keep or leave, the lines not read and why, and the kept points on the plan as the
// server placed them through the survey point, drawn small. Each change asks again, so what is
// shown is always the server's. With no survey point set and nothing in reach, it offers to put
// the survey point at the survey's middle (`spot.survey`). Make site sends the kept points as
// `site.create` (the first 50,000, with the tool's settings) and a `site.points` for each 50,000
// more, one after another, each one undo step; a refusal stops it, in the server's words beside
// the tool. The page works out nothing.

const IMPORT = { file: null, choices: {}, keep: new Set(), fresh: true, reading: null, error: null, asked: 0, asking: false, sending: null };
C.siteImport = IMPORT; // the browser test reads this
/** The largest file the server reads (server/src/survey.rs). */
const LARGEST_FILE = 256 * 1024 * 1024;
/** The most points one `site.create` or `site.points` sends (construct-api's MOST_SENT). */
const MOST_SENT = 50000;
const UNITS = ['mm', 'cm', 'm', 'km', 'in', 'ft', 'usft'];
const UNIT_WORDS = { mm: 'millimetres', cm: 'centimetres', m: 'metres', km: 'kilometres', in: 'inches', ft: 'feet', usft: 'US survey feet' };
const DELIMITERS = ['comma', 'tab', 'semicolon', 'spaces'];
const megabytes = (bytes) => `${(bytes / 1048576).toFixed(1)} MB`;
const importOpen = () => IMPORT.file !== null && !$('#dlg').hidden && $('#dlg-b [data-import]') !== null;

/** A file picked: read by the server with no choices yet. */
CHG.stacksitefile = (input) => {
  const [file] = input.files;
  input.value = '';
  if (!file) return;
  Object.assign(IMPORT, { file, choices: {}, keep: new Set(), fresh: true, reading: null, error: null, asking: false });
  if (file.size > LARGEST_FILE) IMPORT.error = `The file is ${megabytes(file.size)}, and the most the server reads is ${megabytes(LARGEST_FILE)}.`;
  openDlg('Import survey', importBody(), importFoot());
  drawPreview();
  if (!IMPORT.error) askSurvey();
};

/** The server's read of the file with the choices made and the groups kept; only the newest ask's answer is kept. */
async function askSurvey() {
  if (!C.model || !IMPORT.file) return;
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(IMPORT.choices)) if (value) query.set(key, value);
  if (IMPORT.keep.size) query.set('keep', [...IMPORT.keep].sort((a, b) => a - b).join(','));
  IMPORT.asked += 1;
  const asked = IMPORT.asked;
  Object.assign(IMPORT, { asking: true, error: null });
  drawImport();
  let reading = null;
  let error = null;
  try {
    reading = await api(`${modelUrl(C.model.id)}/survey?${query}`, { method: 'POST', body: IMPORT.file });
  } catch (failed) {
    error = failed.message;
  }
  if (asked !== IMPORT.asked) return;
  // The first listing of a file, or of new choices, with one group keeps it; after that the
  // person says what is kept.
  if (reading?.groups.length && IMPORT.fresh) {
    IMPORT.fresh = false;
    if (reading.groups.length === 1 && !IMPORT.keep.size) {
      IMPORT.keep.add(0);
      IMPORT.reading = reading;
      askSurvey();
      return;
    }
  }
  Object.assign(IMPORT, { asking: false, error, reading: reading ?? IMPORT.reading });
  drawImport();
}

/** The dialog drawn again from the person's choices and the server's last answer. */
function drawImport() {
  if (!importOpen()) return;
  $('#dlg-b').innerHTML = importBody();
  $('#dlg-f').innerHTML = importFoot();
  drawPreview();
}

/** A pick list of `options` ([value, words]) for the choice `key`. */
function choiceSelect(key, options, words) {
  const now = IMPORT.choices[key] ?? '';
  const list = options.map(([value, label]) => `<option value="${esc(value)}"${value === now ? ' selected' : ''}>${esc(label)}</option>`).join('');
  return `<select class="inp" data-chg="stacksiteimportchoice" data-key="import:${key}" aria-label="${words}">${list}</select>`;
}

/** What the server says the file holds, and the choices left to make. */
function importBody() {
  const r = IMPORT.reading;
  let html = `<div data-import><p class="small" data-import-file><b>${esc(IMPORT.file.name)}</b>, ${megabytes(IMPORT.file.size)}</p>`;
  if (IMPORT.error) html += `<div class="note bad small" role="alert" data-import-words>${esc(IMPORT.error)}</div>`;
  if (IMPORT.asking) html += '<p class="small faint" data-import-loading>Reading the file…</p>';
  if (r?.kind === 'landxml') html += '<p class="small" data-import-kind="landxml">A LandXML file: its units are its own.</p>';
  else {
    const said = r?.kind === 'drawing' ? (r.drawn_in ? `As the drawing says (${r.drawn_in})` : 'Choose: the drawing does not say') : 'Choose';
    html += '<table class="props">';
    html += prow('Unit', choiceSelect('unit', [['', said], ...UNITS.map((u) => [u, UNIT_WORDS[u]])], 'Unit of the file’s lengths'));
    if (r?.kind !== 'columns') html += prow('Levels written as text', choiceSelect('levels', UNITS.map((u) => [u, UNIT_WORDS[u]]).sort(([a], [b]) => (a === 'm' ? -1 : b === 'm' ? 1 : 0)), 'Unit of levels written as text'));
    html += '</table>';
  }
  if (r?.kind === 'columns') html += columnsHtml(r);
  if (r?.groups.length) html += groupsHtml(r);
  if (r?.skipped) html += skippedHtml(r.skipped, r.first_skipped, r.numbering, 'data-import-skipped', 'were not read');
  if (r?.placed) {
    const placed = r.placed;
    html += `<div class="sec"><span class="lbl">On the plan</span></div><p class="small" data-import-placed="${placed.points.length}">${placed.points.length} points placed through the survey point${r.survey_set ? '' : ' (not set: the model’s origin, north and east zero)'}.</p>`;
    html += '<canvas class="site-preview" width="440" height="260" data-import-preview aria-label="The kept points on the plan"></canvas>';
    if (placed.skipped) html += skippedHtml(placed.skipped, placed.first_skipped, r.numbering, 'data-import-left', 'were left out');
  }
  if (r?.unplaced) html += `<div class="note small" data-import-unplaced>${esc(r.unplaced)}</div>`;
  if (r?.middle && !r.survey_set && (r.unplaced || !r.placed)) {
    html += `<div class="pad"><button class="btn sm" data-act="stacksiteimportsurvey" data-key="import-survey">Put the survey point at the survey’s middle: north ${r.middle.north} m, east ${r.middle.east} m</button></div>`;
    html += problem('import-survey');
  } else if (r?.unplaced && r.middle) {
    html += `<p class="small faint" data-import-move>The survey’s middle is north ${r.middle.north} m, east ${r.middle.east} m: move the survey point near it with a spot coordinate’s palette.</p>`;
  }
  return `${html}</div>`;
}

/** A text file's first rows, and the columns to read them by. */
function columnsHtml(r) {
  const rows = r.peek.rows;
  const wide = Math.max(...rows.map((row) => row.length));
  const numbers = Array.from({ length: wide }, (_, k) => [String(k + 1), `Column ${k + 1}`]);
  let html = '<div class="sec"><span class="lbl">Columns</span></div><table class="props">';
  html += prow('Separated by', choiceSelect('delimiter', DELIMITERS.map((d) => [d, d === r.peek.delimiter ? `${d} (found)` : d]).map(([d, w]) => [d === r.peek.delimiter ? '' : d, w]), 'What separates the columns'));
  html += prow('East', choiceSelect('east', [['', 'Choose'], ...numbers], 'East column'));
  html += prow('North', choiceSelect('north', [['', 'Choose'], ...numbers], 'North column'));
  html += prow('Elevation', choiceSelect('elevation', [['', 'Choose'], ...numbers], 'Elevation column'));
  html += prow('Code', choiceSelect('code', [['', 'None'], ...numbers], 'Code column'));
  html += '</table><div class="site-peek"><table class="tbl small" data-import-peek>';
  html += `<tr>${numbers.map(([n]) => `<th>${n}</th>`).join('')}</tr>`;
  for (const row of rows) html += `<tr>${Array.from({ length: wide }, (_, k) => `<td>${esc(row[k] ?? '')}</td>`).join('')}</tr>`;
  return `${html}</table></div>`;
}

/** Every group to keep or leave out, with its points and lines. */
function groupsHtml(r) {
  let html = `<div class="sec"><span class="lbl">Groups</span><span class="grow"></span><button class="btn sm" data-act="stacksiteimportall" data-key="import-all">All</button> <button class="btn sm" data-act="stacksiteimportnone" data-key="import-none">None</button></div><div data-import-groups>`;
  for (const [k, group] of r.groups.entries()) {
    const lines = group.lines ? `, ${group.lines} line${group.lines === 1 ? '' : 's'}` : '';
    html += `<label class="chk"><input type="checkbox" data-chg="stacksiteimportkeep" data-a="${k}"${IMPORT.keep.has(k) ? ' checked' : ''}><span>${esc(group.name)} <span class="small faint">${group.points} point${group.points === 1 ? '' : 's'}${lines}</span></span></label>`;
  }
  return `${html}</div>`;
}

/** How many lines (or entities) `count` were skipped, and the first of them with why. */
function skippedHtml(count, first, numbering, mark, what) {
  const word = numbering === 'entity' ? 'entit' : 'line';
  const plural = (n) => (numbering === 'entity' ? `${word}${n === 1 ? 'y' : 'ies'}` : `${word}${n === 1 ? '' : 's'}`);
  const items = first.map((s) => `<li>${esc(numbering ?? 'line')} ${s.line}: ${esc(s.why)}</li>`).join('');
  const more = count > first.length ? `<li class="faint">and ${count - first.length} more</li>` : '';
  return `<details class="small" ${mark}="${count}"><summary>${count} ${plural(count)} ${what}</summary><ul>${items}${more}</ul></details>`;
}

/** The kept points drawn small, north up, each a dot, darker as it is higher. */
function drawPreview() {
  const canvas = $('#dlg-b canvas[data-import-preview]');
  const points = IMPORT.reading?.placed?.points;
  if (!canvas || !points?.length) return;
  let [x0, y0, z0, x1, y1, z1] = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
  for (const [x, y, z] of points) {
    [x0, y0, z0] = [Math.min(x0, x), Math.min(y0, y), Math.min(z0, z)];
    [x1, y1, z1] = [Math.max(x1, x), Math.max(y1, y), Math.max(z1, z)];
  }
  const g = canvas.getContext('2d');
  const pad = 6;
  const fit = Math.min((canvas.width - 2 * pad) / (x1 - x0 || 1), (canvas.height - 2 * pad) / (y1 - y0 || 1));
  g.clearRect(0, 0, canvas.width, canvas.height);
  g.fillStyle = getComputedStyle(canvas).color;
  for (const [x, y, z] of points) {
    g.globalAlpha = 0.35 + (0.65 * (z - z0)) / (z1 - z0 || 1);
    g.fillRect(pad + (x - x0) * fit, canvas.height - pad - (y - y0) * fit, 1.5, 1.5);
  }
  g.globalAlpha = 1;
}

/** The dialog's buttons: Make site once the server has placed three points or more. */
function importFoot() {
  const placed = IMPORT.reading?.placed?.points.length ?? 0;
  const parts = Math.ceil(placed / MOST_SENT);
  const make = placed >= 3 && canEdit() && !IMPORT.asking
    ? `<button class="btn pri" data-act="stacksiteimportmake" data-key="import-make">Make site${parts > 1 ? ` (${parts} parts)` : ''}</button>`
    : '';
  return `<button class="btn" data-act="dgclose">Cancel</button>${make}`;
}

/** A choice changed: the groups are kept by their place, so another choice leaves them all out. */
CHG.stacksiteimportchoice = (select) => {
  const key = select.dataset.key.split(':')[1];
  IMPORT.choices[key] = select.value;
  IMPORT.keep.clear();
  IMPORT.fresh = true;
  const c = IMPORT.choices;
  // Columns are read once east, north and elevation are all picked.
  if (IMPORT.reading?.kind === 'columns' && ['east', 'north', 'elevation'].some((k) => c[k]) && !['east', 'north', 'elevation'].every((k) => c[k])) {
    IMPORT.reading = { ...IMPORT.reading, groups: [], skipped: 0, first_skipped: [], placed: null, unplaced: null, middle: null };
    drawImport();
    return;
  }
  askSurvey();
};
CHG.stacksiteimportkeep = (box) => {
  const k = Number(box.dataset.a);
  if (box.checked) IMPORT.keep.add(k);
  else IMPORT.keep.delete(k);
  askSurvey();
};
ACT.stacksiteimportall = () => {
  IMPORT.keep = new Set((IMPORT.reading?.groups ?? []).map((_, k) => k));
  askSurvey();
};
ACT.stacksiteimportnone = () => {
  IMPORT.keep.clear();
  askSurvey();
};
ACT.stacksiteimportsurvey = () => {
  const middle = IMPORT.reading?.middle;
  if (!middle || !canEdit()) return;
  manage('spot.survey', { at: { x: '0', y: '0' }, north: `${middle.north} m`, east: `${middle.east} m`, angle: '0' }, 'import-survey', () => askSurvey());
  drawImport();
};

/** Make site: the kept points as one `site.create` and a `site.points` for each 50,000 more. */
ACT.stacksiteimportmake = () => {
  const points = IMPORT.reading?.placed?.points;
  if (!points || points.length < 3 || !canEdit()) return;
  const typed = ([x, y, z]) => ({ x: typedSteps(x), y: typedSteps(y), elevation: typedSteps(z) });
  const parts = [];
  for (let k = 0; k < points.length; k += MOST_SENT) parts.push(points.slice(k, k + MOST_SENT).map(typed));
  const site = newId('S');
  const sending = { site, sent: 0, parts: parts.length };
  IMPORT.sending = sending;
  closeDlg();
  const next = () => {
    sending.sent += 1;
    if (sending.sent < parts.length) manage('site.points', { element: site, points: parts[sending.sent] }, 'site-import', next);
    refreshSide();
  };
  manage('site.create', { element: site, name: SITE.name, points: parts[0], cell: SITE.cell, thickness: SITE.thickness, material: SITE.material, interval: SITE.interval, major: count(SITE.major) }, 'site-import', next);
  refreshSide();
};

/** The palette's line on a survey being sent, part by part. */
function sendingHtml() {
  const sending = IMPORT.sending;
  if (!sending) return problem('site-import') + problem('import-survey');
  const stopped = C.problems.has('site-import');
  const words = stopped
    ? `Stopped after ${sending.sent} of ${sending.parts} part${sending.parts === 1 ? '' : 's'}:`
    : sending.sent === sending.parts
      ? `Made from the survey, in ${sending.parts} part${sending.parts === 1 ? '' : 's'}.`
      : `Sending part ${sending.sent + 1} of ${sending.parts}…`;
  return `<p class="pad small" data-site-import-sent="${sending.sent}" data-site-import-parts="${sending.parts}">${words}</p>${problem('site-import')}${problem('import-survey')}`;
}

/** One row of the palette: a typed field of the tool's or a site's. */
const field = (label, key, change, value, words, off = '') =>
  prow(label, `<input class="inp" data-chg="${change}" data-key="${key}" value="${esc(value)}" aria-label="${words}"${off}>`);

/** The options while the tool is in hand, and the points clicked so far. */
function siteToolHtml() {
  let html = typeSel('pin', 'Site', '<b>New site</b>');
  html += '<table class="props" data-site-tool>';
  html += field('Name', 'site-tool-name', 'stacksitetool', SITE.name, 'Name of the site');
  html += field('Elevation', 'site-tool-elevation', 'stacksitetool', SITE.elevation, 'Elevation of the next point, from the project’s zero');
  html += field('Cell size', 'site-tool-cell', 'stacksitetool', SITE.cell, 'Size of the cells the site is kept in');
  html += field('Thickness', 'site-tool-thickness', 'stacksitetool', SITE.thickness, 'Thickness under the lowest point');
  html += field('Material', 'site-tool-material', 'stacksitetool', SITE.material, 'Material of the site');
  html += field('Contour interval', 'site-tool-interval', 'stacksitetool', SITE.interval, 'Contour interval');
  html += field('Major every', 'site-tool-major', 'stacksitetool', SITE.major, 'How many contours make a major contour');
  html += prow('Points', `<span data-site-picks>${SITE.picks.length || 'None yet'}</span>`);
  html += '</table>';
  html += '<p class="pad small muted">Type the elevation, then click each point. Enter makes the site.</p>';
  if (SITE.picks.length >= 3) html += '<div class="pad"><button class="btn sm" data-act="stacksitemake" data-key="site-make">Make site</button></div>';
  html += '<p class="pad small muted">Or make it from a survey: a text file of columns, a LandXML file, or a DXF or DWG drawing.</p>';
  html += '<div class="pad"><label class="btn sm">Import survey<input type="file" hidden accept=".csv,.txt,.xyz,.pts,.xml,.dxf,.dwg" data-chg="stacksitefile" data-key="site-file" aria-label="Survey file"></label></div>';
  return html + sendingHtml() + problem('site-create');
}

const TOOL_KEYS = {
  'site-tool-name': 'name',
  'site-tool-elevation': 'elevation',
  'site-tool-cell': 'cell',
  'site-tool-thickness': 'thickness',
  'site-tool-material': 'material',
  'site-tool-interval': 'interval',
  'site-tool-major': 'major',
};
CHG.stacksitetool = (input) => {
  SITE[TOOL_KEYS[input.dataset.key]] = input.value;
};
ACT.stacksitemake = () => makeSite();

/**
 * What the properties palette shows of a selected tile: its site's name and settings to change,
 * what the server made of the tile read-only, each point of its cell to move, change or take off, a
 * row to add one, and Delete site.
 */
function tileProperties(piece) {
  const { el: e } = piece;
  const site = e.recipe.args.site;
  const at = tileOf(e.id);
  panelFor(e.id);
  const held = SITES.get(site)?.record;
  let html = typeSel('pin', 'Site', `<b>${esc(held?.name ?? site)}</b>`);
  if (!held) return `${html}<p class="pad small muted" data-site-loading>Loading the site…</p>`;
  const args = held.recipe.args;
  const claim = heldClaim(site);
  const off = canEdit() ? '' : ' disabled';
  const filled = piece.fill?.recipe?.args;
  html += `<table class="props" data-site-element="${esc(site)}" data-site-tile="${esc(e.id)}">`;
  html += field('Name', 'site-name', 'stacksiteset', held.name, 'Name of the site', off);
  html += field('Cell size', 'site-cell', 'stacksiteset', `${storedMm(args.cell)} mm`, 'Size of the cells the site is kept in', off);
  html += field('Thickness', 'site-thickness', 'stacksiteset', `${storedMm(args.thickness)} mm`, 'Thickness under the lowest point', off);
  html += field('Material', 'site-material', 'stacksiteset', args.material, 'Material of the site', off);
  html += field('Contour interval', 'site-interval', 'stacksiteset', `${storedMm(args.contours.interval)} mm`, 'Contour interval', off);
  html += field('Major every', 'site-major', 'stacksiteset', String(args.contours.major), 'How many contours make a major contour', off);
  html += prow('Claimed by', claim ? esc(claim.name) : 'Nobody');
  html += '</table>';
  html += `<table class="props" data-site-made>${prow('Cell', `<span data-site-cell>${at.i}, ${at.j}</span>`)}`;
  if (filled) {
    html += prow('Triangles', `<span data-site-triangles>${filled.faces.length}</span>`);
    html += prow('Contours', `<span data-site-contours>${filled.contours.length}</span>`);
  }
  html += '</table>';
  if (!filled && piece.fill?.failed) html += `<div class="note small" data-site-words>${esc(piece.fill.failed.message)}</div>`;
  const view = paramsFor(piece);
  if (view) html += readOnlyTable(view);
  html += '<div class="sec"><span class="lbl">Points in this cell</span></div>';
  if (PANEL.points === null) return `${html}<p class="pad small muted" data-site-points-loading>Loading its points…</p>${problem(`site:${site}`)}`;
  html += '<table class="props" data-site-points>';
  const input = (k, axis, value, words) =>
    `<input class="inp" size="8" data-chg="stacksitepoint" data-key="site-point:${k}:${axis}" value="${esc(value)}" aria-label="${words}"${off}>`;
  for (const [k, [x, y, z]] of PANEL.points.entries()) {
    const n = k + 1;
    const cells = `x ${input(k, 'x', typedSteps(x), `Point ${n} x`)} y ${input(k, 'y', typedSteps(y), `Point ${n} y`)} z ${input(k, 'elevation', typedSteps(z), `Point ${n} elevation`)}`;
    const remove = canEdit() ? ` <button class="btn sm" data-act="stacksitepointdelete" data-a="${k}" data-key="site-point-delete:${k}">Delete</button>` : '';
    html += prow(String(n), cells + remove);
  }
  html += '</table>';
  if (canEdit()) {
    const fresh = (axis, words) => `<input class="inp" size="8" data-key="site-new:${axis}" value="" aria-label="${words}">`;
    html += '<table class="props" data-site-add>';
    html += prow('New point', `x ${fresh('x', 'New point x')} y ${fresh('y', 'New point y')} z ${fresh('elevation', 'New point elevation')}`);
    html += '</table><div class="pad"><button class="btn sm" data-act="stacksitepointadd" data-key="site-point-add">Add point</button> ';
    html += '<button class="btn sm" data-act="stacksitedelete" data-key="site-delete">Delete site</button></div>';
  }
  return html + problem(`site:${site}`);
}

/** Sends `cmd` for the selected tile's site. */
const sendSite = (cmd, args) => {
  const site = selectedSite();
  if (site && canEdit()) manage(cmd, { element: site, ...args }, `site:${site}`);
};
const SET_KEYS = {
  'site-name': 'name',
  'site-cell': 'cell',
  'site-thickness': 'thickness',
  'site-material': 'material',
  'site-interval': 'interval',
  'site-major': 'major',
};
CHG.stacksiteset = (input) => {
  const key = SET_KEYS[input.dataset.key];
  sendSite('site.set', { [key]: key === 'major' ? count(input.value) : input.value });
};
/** A point's row changed: the point is sent from where it stood, with its three values as the row shows them. */
CHG.stacksitepoint = (input) => {
  const [, k] = input.dataset.key.split(':');
  const [x, y] = PANEL.points[Number(k)];
  const typed = (axis) => $(`#pv-side input[data-key="site-point:${k}:${axis}"]`).value;
  sendSite('site.point', { x: typed('x'), y: typed('y'), elevation: typed('elevation'), from_x: typedSteps(x), from_y: typedSteps(y) });
};
ACT.stacksitepointdelete = (button) => {
  const [x, y] = PANEL.points[Number(button.dataset.a)];
  sendSite('site.point.delete', { x: typedSteps(x), y: typedSteps(y) });
};
ACT.stacksitepointadd = () => {
  const typed = (axis) => $(`#pv-side input[data-key="site-new:${axis}"]`).value;
  sendSite('site.point', { x: typed('x'), y: typed('y'), elevation: typed('elevation') });
};
ACT.stacksitedelete = () => sendSite('site.delete', {});

/** The palette's site part: the tool's options, or a selected tile; '' for anything else. */
function sitePalette(piece) {
  if (S.tool === 'site' && canEdit()) return siteToolHtml();
  if (piece && isTile(piece.el) && S.tool === 'select') return tileProperties(piece);
  return '';
}

const pointsOf = (ring) => ring.map(([x, y]) => `${nearestMm(x)},${nearestMm(y)}`).join(' ');

/**
 * A tile in the plan, from its recipe as the server filled it: its ground (picked anywhere on it),
 * the site's own edge where it runs through the cell (not the cell's sides, which the tiles beside
 * it share), each contour at its elevation, a major one thicker and labelled. Its site's tiles are
 * drawn selected while one of them is. Not filled (refused, or still on its way): the server's
 * words in its cell.
 */
function tileInPlan(piece, data, scale) {
  const { el: e } = piece;
  const site = e.recipe.args.site;
  const at = tileOf(e.id);
  const sel = selectedSite() === site ? ' sel' : '';
  const filled = piece.fill?.recipe?.args;
  const size = cellSteps(site);
  let group = '';
  if (filled?.outline) {
    const ring = filled.outline;
    group += `<polygon class="site-hit${sel}" points="${pointsOf(ring)}"/>`;
    // The cell's square in grid steps, once the site's record is in: an edge along one of its
    // sides is the tile beside it's too.
    const square = size === undefined || !at ? null : [at.i * size, at.j * size, (at.i + 1) * size, (at.j + 1) * size];
    const along = (p, q) =>
      square !== null && ((p[0] === q[0] && (p[0] === square[0] || p[0] === square[2])) || (p[1] === q[1] && (p[1] === square[1] || p[1] === square[3])));
    let edge = '';
    for (const [k, p] of ring.entries()) {
      const q = ring[(k + 1) % ring.length];
      if (!along(p, q)) edge += `M${nearestMm(p[0])} ${nearestMm(p[1])}L${nearestMm(q[0])} ${nearestMm(q[1])}`;
    }
    if (edge) group += `<path class="site-outline${sel}" d="${edge}"/>`;
    for (const contour of filled.contours) {
      const tag = contour.closed ? 'polygon' : 'polyline';
      group += `<${tag} class="site-contour${contour.major ? ' major' : ''}" data-elevation="${contour.elevation}" points="${pointsOf(contour.points)}"/>`;
      if (contour.major) {
        const [x, y] = contour.points[0];
        group += TX(nearestMm(x), nearestMm(y) - 120, scale, esc(String(nearestMm(contour.elevation))), 'site-contour-label', 200);
      }
    }
  } else if (piece.fill?.failed && size !== undefined && at) {
    const middle = (k) => nearestMm(k * size + size / 2);
    group += TX(middle(at.i), middle(at.j), scale, esc(piece.fill.failed.message), 'site-words', 220);
  }
  const claim = heldClaim(site);
  if (claim && claim.person !== C.me.person.id && filled?.outline) {
    const [x, y] = filled.outline[0];
    group += TX(nearestMm(x), nearestMm(y) - 500, scale, `${claim.name} editing`, 'claimt', 260);
  }
  return `<g ${data} data-site="${esc(site)}" data-tile="${esc(e.id)}">${group}</g>`;
}

/** The ribbon: the Site tool in a Site panel of the Architecture tab, after Room and area. */
function siteRibbon(config) {
  const arch = config.tabs?.find((tab) => tab.id === 'arch');
  if (!arch || arch.panels.some((panel) => panel.label === 'Site')) return;
  const rooms = arch.panels.findIndex((panel) => panel.label === 'Room and area');
  arch.panels.splice(rooms + 1, 0, { label: 'Site', items: [DT_('architecture', 'site')] });
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'site', discipline: 'architecture', order: 45, place: (at) => placePoint(at) });
register.ribbons({ id: 'site', order: 12, ribbon: siteRibbon });
register.hints({ id: 'site', order: 55, hint: () => (S.tool === 'site' ? siteHint() : undefined) });
register.palettes({ id: 'site', order: 55, always: true, palette: (piece) => sitePalette(piece) || undefined });
register.elements({
  id: 'site',
  order: 12,
  owns: isTile,
  inPlan: (piece, data, scale) => tileInPlan(piece, data, scale),
  unbuilt: true,
  pickOnly: true,
  everyPlan: TILE_KIND,
  near: (id, box) => near(id, box),
});
register.drawOrders({ id: 'site', order: 15, drawOrder: (el) => (isTile(el) ? -2 : undefined) });
register.layers({ id: 'site-sketch', order: 52, over: (scale) => siteSketch(scale) });
register.logs({ id: 'site', order: 30, entry: (entry) => siteEntry(entry) });
// The points clicked and the sites held belong to the model they were in: leaving it forgets them.
register.models({
  id: 'site-sketch',
  order: 32,
  open: () => loadSites(),
  forget: () => {
    SITE.picks = [];
    SITES.clear();
    IMPORT.asked += 1;
    Object.assign(IMPORT, { file: null, choices: {}, keep: new Set(), fresh: true, reading: null, error: null, asking: false, sending: null });
    Object.assign(PANEL, { tile: null, id: null, points: null });
  },
});

export { isTile };
