// Tool: sites (the Site tool, a site's tiles in every floor plan, and its properties). Job 14.16.

import { register } from '../../core/registry.js';
import { C, api, modelUrl, say } from '../../core/state.js';
import { fillAgain, nearestMm, steps, storedMm } from '../../core/shapes.js';
import { WORDS, watchSince } from '../../core/channel.js';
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
// make a major one), and the longest side a triangle of the ground may have when one is typed (a
// longer one is not ground, so the edge follows the survey; blank keeps every side). A selected
// tile's palette changes its site's name and settings (`site.set`, a blank longest side clearing it),
// and each point of the tile's cell by its place (`site.point`, which also adds one, and
// `site.point.delete`); Delete site removes every record of it (`site.delete`). The page works out
// nothing: the server fills each tile (`/filled/<tile>`) with its ground's outline in the cell and
// the site's contours there, each at its elevation and marked major or not, and the plan draws
// those, the site's own edge (not the cell's sides) as the ground's edge (a tile of a site with a
// longest side kept may be several pieces with holes, drawn from its rings) and each major contour
// thicker, with its elevation. A refusal is the server's words, beside the tool or the field that
// caused it. Import survey makes a site from a survey file or drawing instead of clicks (below),
// the Breakline tool keeps runs of a site's points as breaklines the ground follows (below), and
// the Sub-division tool draws paths, lawns and beds on a site's ground, each of its own material
// (below).

const SITE_KIND = 'site';
const TILE_KIND = 'site.tile';
const POINTS_KIND = 'site.points';
const SUBDIVISION_KIND = 'site.subdivision';
const isTile = (record) => record?.kind === TILE_KIND;

// The tool's options, as typed, and the points clicked so far ({ x, y } in millimetres, and the
// elevation typed when each was clicked).
const SITE = { name: 'Site', elevation: '0', cell: '50 m', thickness: '1 m', material: 'earth-average', interval: '1 m', major: '5', longest: '', picks: [] };
C.siteTool = SITE; // the browser test reads this
// Each site's own record by its ID, with its hash: { hash, record }.
const SITES = new Map();
C.sites = SITES; // the browser test reads this
// Each sub-division's own record by its ID, with its hash: { hash, record }.
const SUBS = new Map();
C.siteSubs = SUBS; // the browser test reads this
// Each pad's cut and fill over its whole site as the server last gave them (`{ version, pad }`),
// by ID; read again for a palette drawn after the sites are read again (`padVersion`).
const PADS = new Map();
C.sitePads = PADS; // the browser test reads this
const padAsking = new Map();
let padVersion = 0;
// The points of the selected tile's cell: its tile, its points record's ID, and its points as
// stored ([x, y, z] in grid steps), and the segments of breaklines its record holds
// ([[x, y, z], [x, y, z]]), null until they are in.
const PANEL = { tile: null, id: null, points: null, breaks: null };
C.sitePanel = PANEL; // the browser test reads this

DTOOLS.architecture.push(['site', 'Site', 'pin', 'Click each survey point at the elevation typed in the properties palette, then press Enter to make the ground.']);
TOOLNAME.site = 'site';
Object.assign(WORDS, {
  'site.create': 'made a site',
  'site.point': 'changed a point of a site',
  'site.points': 'added points to a site',
  'site.point.delete': 'took a point off a site',
  'site.breaklines': 'added breaklines to a site',
  'site.breaklines.delete': 'took breaklines off a site',
  'site.subdivision': 'drew a sub-division of a site',
  'site.subdivision.delete': 'took a sub-division off a site',
  'site.set': 'changed a site',
  'site.delete': 'deleted a site',
});
Object.assign(STEP_WORDS, {
  'site.create': 'making a site',
  'site.point': 'a point of a site',
  'site.points': 'adding points to a site',
  'site.point.delete': 'taking a point off a site',
  'site.breaklines': 'adding breaklines to a site',
  'site.breaklines.delete': 'taking breaklines off a site',
  'site.subdivision': 'drawing a sub-division of a site',
  'site.subdivision.delete': 'taking a sub-division off a site',
  'site.set': 'changing a site',
  'site.delete': 'deleting a site',
});

const sketching = () => S.tool === 'site' && SITE.picks.length > 0;
/** A length in grid steps as typed millimetres, exactly (a step is 1/6400 mm, so the decimal ends). */
const typedSteps = (value) => `${value / 6400} mm`;
/** A major count as sent: a whole number as a number, anything else as typed, for the server to refuse. */
const count = (text) => (/^\d+$/.test(text.trim()) ? Number(text.trim()) : text);
/** The longest side kept as sent: left out when blank, so every side is kept. */
const longestArg = () => (SITE.longest.trim() ? { longest: SITE.longest.trim() } : {});
/** The site of the selected tile, if a tile is selected. */
const selectedSite = () => (S.sel ? tileOf(S.sel)?.site : undefined);
/** A site's cell size in grid steps, once its record is in. */
const cellSteps = (site) => {
  const record = SITES.get(site)?.record;
  return record ? steps(record.recipe.args.cell) : undefined;
};

/** The records of `kind` listed, each `{ hash, record }` by ID, those `known` holds at the same hash kept. */
async function listedRecords(model, kind, known) {
  const listed = await api(`${modelUrl(model)}/kind/${kind}`);
  // The listing is the regenerator's, which may not have reached the newest entries yet: the log
  // after the point it reached comes again, and the records are read again then, as the grids are.
  if (listed.through < C.head && C.model?.id === model) watchSince(model, listed.through);
  return Promise.all(
    Object.entries(listed.pieces).map(async ([id, hash]) => {
      const held = known.get(id);
      return [id, held?.hash === hash ? held : { hash, record: await api(`${modelUrl(model)}/record/${hash}`) }];
    }),
  );
}

/** Every site's own record and every sub-division's, listed by their kinds; only the newest ask's answer is kept. */
let sitesAsked = 0;
async function loadSites() {
  if (!C.model) return;
  const model = C.model.id;
  sitesAsked += 1;
  const asked = sitesAsked;
  const still = () => asked === sitesAsked && C.model?.id === model;
  let records;
  let subs;
  try {
    [records, subs] = await Promise.all([listedRecords(model, SITE_KIND, SITES), listedRecords(model, SUBDIVISION_KIND, SUBS)]);
  } catch {
    return;
  }
  if (!still()) return;
  SITES.clear();
  for (const [id, held] of records) SITES.set(id, held);
  SUBS.clear();
  for (const [id, held] of subs) SUBS.set(id, held);
  padVersion += 1;
  queueDraw();
  refreshSide();
}

/** The selected tile's cell's points and breaklines: the record `hash` names (none: the cell holds neither). */
async function loadPanelPoints(hash) {
  const { tile, id } = PANEL;
  let [points, breaks] = [[], []];
  if (hash) {
    const record = await api(`${modelUrl(C.model.id)}/record/${hash}`);
    points = record.recipe.args.points;
    breaks = record.recipe.args.breaks ?? [];
  }
  if (PANEL.tile !== tile || PANEL.id !== id) return;
  Object.assign(PANEL, { points, breaks });
  refreshSide();
  queueDraw();
}

/** The points of `tile`'s cell, asked for once it is selected. */
function panelFor(tile) {
  if (PANEL.tile === tile) return;
  const at = tileOf(tile);
  Object.assign(PANEL, { tile, id: pointsIdOf(at.site, at.i, at.j), points: null, breaks: null });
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
  if (!/^site\./.test(entry.cmd) && !UNDOING.has(entry.cmd) && ![...changed].some((id) => SITES.has(id) || SUBS.has(id))) return;
  loadSites();
  BREAK.listed = null;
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
    ...longestArg(),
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
// server placed them through the survey point, drawn small, with the edge the ground would have at
// the longest side kept typed beside them (the server works it out), to tighten or loosen it before
// the site is made. Each change asks again, so what is
// shown is always the server's. With no survey point set and nothing in reach, it offers to put
// the survey point at the survey's middle (`spot.survey`). The kept groups' breaklines are placed
// with their points, drawn over them, and those the server left out listed with why. Make site
// sends the kept points as `site.create` (the first 50,000, with the tool's settings) and a
// `site.points` for each 50,000 more, then the breaklines as a `site.breaklines` for each 50,000
// segments, one after another, each one undo step; a refusal stops it, in the server's words beside
// the tool. The page works out nothing.

const IMPORT = { file: null, choices: {}, keep: new Set(), fresh: true, reading: null, error: null, asked: 0, asking: false, sending: null };
C.siteImport = IMPORT; // the browser test reads this
/** The largest file the server reads (server/src/survey.rs). */
const LARGEST_FILE = 256 * 1024 * 1024;
/** The most points one `site.create` or `site.points` sends, and segments one `site.breaklines` sends (construct-api's MOST_SENT). */
const MOST_SENT = 50000;
const UNITS = ['mm', 'cm', 'm', 'km', 'in', 'ft', 'usft', 'mi'];
const UNIT_WORDS = { mm: 'millimetres', cm: 'centimetres', m: 'metres', km: 'kilometres', in: 'inches', ft: 'feet', usft: 'US survey feet', mi: 'miles' };
const DELIMITERS = ['comma', 'tab', 'semicolon', 'spaces'];
const megabytes = (bytes) => `${(bytes / 1048576).toFixed(1)} MB`;
const importOpen = () => IMPORT.file !== null && !$('#dlg').hidden && $('#dlg-b [data-import]') !== null;

/** Create from Import, on the ribbon: picks a survey file as the palette's Import survey does. */
ACT.stacksiteimport = () => {
  if (!C.model || !canEdit()) return;
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = '.csv,.txt,.xyz,.pts,.xml,.dxf,.dwg';
  input.hidden = true;
  input.setAttribute('aria-label', 'Survey file');
  input.addEventListener('change', () => {
    CHG.stacksitefile(input);
    input.remove();
  });
  document.body.append(input);
  input.click();
};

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
  if (SITE.longest.trim()) query.set('longest', SITE.longest.trim());
  // The site's cell size, so the server says before anything is sent when a cell would hold more
  // points than a cell keeps.
  if (SITE.cell.trim()) query.set('cell', SITE.cell.trim());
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
    html += `<table class="props">${field('Longest side kept', 'import-longest', 'stacksiteimportlongest', SITE.longest, 'Longest side a triangle of the ground may have; blank keeps every side')}</table>`;
    const breaks = placed.breaks.length;
    if (breaks) html += `<p class="small" data-import-breaks="${breaks}">${breaks} breakline segment${breaks === 1 ? '' : 's'} placed with them, drawn over them.</p>`;
    if (placed.lines_skipped) html += linesSkippedHtml(placed.lines_skipped, placed.first_lines_skipped);
    const edge = r.edge;
    if (edge) {
      const words = edge.sides.length || !edge.count ? `The ground’s edge has ${edge.count} side${edge.count === 1 ? '' : 's'}.` : `The ground’s edge has ${edge.count} sides: too many to draw here.`;
      html += `<p class="small" data-import-edge="${edge.count}">${words}</p>`;
    }
    html += '<canvas class="site-preview" width="440" height="260" data-import-preview aria-label="The kept points on the plan"></canvas>';
    if (placed.skipped) html += skippedHtml(placed.skipped, placed.first_skipped, r.numbering, 'data-import-left', 'were left out');
  }
  if (r?.unplaced) html += `<div class="note small" data-import-unplaced>${esc(r.unplaced)}</div>`;
  if (r?.dense) html += `<div class="note small" data-import-dense>${esc(r.dense)} Change the cell size in the Site palette, then import again.</div>`;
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

/** How many times a kept breakline was left out, in part or whole, and the first of them with why. */
function linesSkippedHtml(count, first) {
  const items = first.map((s) => `<li>${esc(s.group)}, breakline ${s.breakline}: ${esc(s.why)}</li>`).join('');
  const more = count > first.length ? `<li class="faint">and ${count - first.length} more</li>` : '';
  return `<details class="small" data-import-lines-left="${count}"><summary>${count} time${count === 1 ? '' : 's'} a breakline was left out, in part or whole</summary><ul>${items}${more}</ul></details>`;
}

/** The kept points drawn small, north up, each a dot, darker as it is higher, the kept breaklines dashed over them. */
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
  g.strokeStyle = g.fillStyle;
  g.lineWidth = 1;
  const breaks = IMPORT.reading.placed.breaks ?? [];
  if (breaks.length) {
    g.setLineDash([3, 2]);
    g.beginPath();
    for (const [[ax, ay], [bx, by]] of breaks) {
      g.moveTo(pad + (ax - x0) * fit, canvas.height - pad - (ay - y0) * fit);
      g.lineTo(pad + (bx - x0) * fit, canvas.height - pad - (by - y0) * fit);
    }
    g.stroke();
    g.setLineDash([]);
  }
  const sides = IMPORT.reading.edge?.sides ?? [];
  if (!sides.length) return;
  g.beginPath();
  for (const [[ax, ay], [bx, by]] of sides) {
    g.moveTo(pad + (ax - x0) * fit, canvas.height - pad - (ay - y0) * fit);
    g.lineTo(pad + (bx - x0) * fit, canvas.height - pad - (by - y0) * fit);
  }
  g.stroke();
}

/** The dialog's buttons: Make site once the server has placed three points or more. */
function importFoot() {
  const placed = IMPORT.reading?.placed?.points.length ?? 0;
  const parts = Math.ceil(placed / MOST_SENT) + Math.ceil((IMPORT.reading?.placed?.breaks.length ?? 0) / MOST_SENT);
  // A cell too full to keep its points would refuse a part partway: nothing is sent.
  const make = placed >= 3 && canEdit() && !IMPORT.asking && !IMPORT.reading?.dense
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
/** The longest side kept typed in the dialog: the tool's, so Make site sends it; asked again. */
CHG.stacksiteimportlongest = (input) => {
  SITE.longest = input.value;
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

/**
 * Make site: the kept points as one `site.create` and a `site.points` for each 50,000 more, then
 * the kept breaklines, each segment a line of its two corners, as a `site.breaklines` for each
 * 50,000 segments.
 */
ACT.stacksiteimportmake = () => {
  const points = IMPORT.reading?.placed?.points;
  if (!points || points.length < 3 || !canEdit()) return;
  const typed = ([x, y, z]) => ({ x: typedSteps(x), y: typedSteps(y), elevation: typedSteps(z) });
  const parts = [];
  for (let k = 0; k < points.length; k += MOST_SENT) parts.push(points.slice(k, k + MOST_SENT).map(typed));
  const corner = ([x, y]) => ({ x: typedSteps(x), y: typedSteps(y) });
  const breaks = IMPORT.reading.placed.breaks ?? [];
  const lines = [];
  for (let k = 0; k < breaks.length; k += MOST_SENT) lines.push(breaks.slice(k, k + MOST_SENT).map(([p, q]) => [corner(p), corner(q)]));
  const site = newId('S');
  const sending = { site, sent: 0, parts: parts.length + lines.length };
  IMPORT.sending = sending;
  closeDlg();
  // Closing the dialog hands the focus back to what had it when it opened, a field of this palette
  // (the file was picked after typing the site's name). The palette is not drawn again while one of
  // its fields has the focus (refreshSide), so it lets go, and the send is shown part by part.
  if ($('#pv-side')?.contains(document.activeElement)) document.activeElement.blur();
  const next = () => {
    sending.sent += 1;
    if (sending.sent < parts.length) manage('site.points', { element: site, points: parts[sending.sent] }, 'site-import', next);
    else if (sending.sent < sending.parts) manage('site.breaklines', { element: site, lines: lines[sending.sent - parts.length] }, 'site-import', next);
    refreshSide();
  };
  manage('site.create', { element: site, name: SITE.name, points: parts[0], cell: SITE.cell, thickness: SITE.thickness, material: SITE.material, interval: SITE.interval, major: count(SITE.major), ...longestArg() }, 'site-import', next);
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
  html += field('Longest side kept', 'site-tool-longest', 'stacksitetool', SITE.longest, 'Longest side a triangle of the ground may have; blank keeps every side');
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
  'site-tool-longest': 'longest',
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
  html += field('Longest side kept', 'site-longest', 'stacksiteset', args.longest ? `${storedMm(args.longest)} mm` : '', 'Longest side a triangle of the ground may have; blank keeps every side', off);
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
  html += subdivisionsHtml(filled, off);
  html += '<div class="sec"><span class="lbl">Breaklines in this cell</span></div>';
  if (!PANEL.breaks.length) html += '<p class="pad small muted" data-site-breaks="0">None.</p>';
  else {
    html += `<table class="props" data-site-breaks="${PANEL.breaks.length}">`;
    for (const [k, [[ax, ay], [bx, by]]] of PANEL.breaks.entries()) {
      const remove = canEdit() ? ` <button class="btn sm" data-act="stacksitebreakdelete" data-a="${k}" data-key="site-break-delete:${k}">Delete</button>` : '';
      html += prow(String(k + 1), `<span data-site-break="${k}">from x ${nearestMm(ax)}, y ${nearestMm(ay)} to x ${nearestMm(bx)}, y ${nearestMm(by)}</span>${remove}`);
    }
    html += '</table>';
  }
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
  'site-longest': 'longest',
};
CHG.stacksiteset = (input) => {
  const key = SET_KEYS[input.dataset.key];
  sendSite('site.set', { [key]: key === 'major' ? count(input.value) : key === 'longest' ? input.value.trim() : input.value });
  input.blur(); // the palette is not drawn again while one of its fields has the focus (refreshSide)
};
/** A point's row changed: the point is sent from where it stood, with its three values as the row shows them. */
CHG.stacksitepoint = (input) => {
  const [, k] = input.dataset.key.split(':');
  const [x, y] = PANEL.points[Number(k)];
  const typed = (axis) => $(`#pv-side input[data-key="site-point:${k}:${axis}"]`).value;
  sendSite('site.point', { x: typed('x'), y: typed('y'), elevation: typed('elevation'), from_x: typedSteps(x), from_y: typedSteps(y) });
  input.blur();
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
/** A pad's cut and fill as words, as the server last gave them. */
function padWords(id) {
  const pad = PADS.get(id)?.pad;
  return pad ? `Cut ${pad.cut_m3} m³, fill ${pad.fill_m3} m³` : 'Working out…';
}

/** A pad's cut and fill over its whole site asked of the server (its filled view's `pad`), unless read since the sites were; each row showing them is given them. */
function askPad(id) {
  if (!C.model || PADS.get(id)?.version === padVersion || padAsking.get(id) === padVersion) return;
  const version = padVersion;
  padAsking.set(id, version);
  api(`${modelUrl(C.model.id)}/filled/${encodeURIComponent(id)}`).then(
    (view) => {
      if (padAsking.get(id) !== version) return;
      padAsking.delete(id);
      PADS.set(id, { version, pad: view?.pad ?? null });
      for (const span of document.querySelectorAll(`[data-site-pad="${CSS.escape(id)}"]`)) span.textContent = padWords(id);
    },
    () => padAsking.delete(id),
  );
}

/** The sub-divisions in a tile's cell (its filled `grounds`), each with its name, material and a pad's elevation to change and Delete; a pad's cut and fill over its whole site below it. */
function subdivisionsHtml(filled, off) {
  const grounds = filled?.grounds ?? [];
  let html = '<div class="sec"><span class="lbl">Sub-divisions in this cell</span></div>';
  if (!grounds.length) return `${html}<p class="pad small muted" data-site-subs="0">None.</p>`;
  html += `<table class="props" data-site-subs="${grounds.length}">`;
  for (const [k, ground] of grounds.entries()) {
    const name = SUBS.get(ground.id)?.record.name ?? ground.id;
    const typed = (part, value, words) =>
      `<input class="inp" size="10" data-chg="stacksitesub" data-key="site-sub:${k}:${part}" data-a="${esc(ground.id)}" value="${esc(value)}" aria-label="${words}"${off}>`;
    const remove = canEdit() ? ` <button class="btn sm" data-act="stacksitesubdelete" data-a="${esc(ground.id)}" data-key="site-sub-delete:${k}">Delete</button>` : '';
    const level = ground.elevation === undefined ? '' : `${ground.elevation / 6400} mm`;
    html += prow(String(k + 1), `<span data-site-sub="${esc(ground.id)}">${typed('name', name, `Sub-division ${k + 1} name`)} ${typed('material', ground.material, `Sub-division ${k + 1} material`)} ${typed('elevation', level, `Sub-division ${k + 1} pad elevation, empty for none`)}</span>${remove}`);
    if (ground.elevation !== undefined) {
      html += prow('Cut and fill', `<span data-site-pad="${esc(ground.id)}">${padWords(ground.id)}</span>`);
      askPad(ground.id);
    }
  }
  return `${html}</table>`;
}

/** A sub-division's name, material or pad elevation changed in a tile's palette (an empty elevation makes it plain ground). */
CHG.stacksitesub = (input) => {
  const [, , part] = input.dataset.key.split(':');
  sendSite('site.subdivision', { subdivision: input.dataset.a, [part]: input.value });
  input.blur();
};
ACT.stacksitesubdelete = (button) => sendSite('site.subdivision.delete', { subdivision: button.dataset.a });

/** A segment of the cell's breaklines taken away, sent by its two corners. */
ACT.stacksitebreakdelete = (button) => {
  const [p, q] = PANEL.breaks[Number(button.dataset.a)];
  sendSite('site.breaklines.delete', { lines: [[p, q].map(([x, y]) => ({ x: typedSteps(x), y: typedSteps(y) }))] });
};

// --- Breaklines: runs of a site's points the ground's triangles follow ---
// The Breakline tool takes a click on each of a site's points in turn (the nearest point of the
// site within 1 m of the click, read from the records of the cells round it, the run's site the
// first click's) and Enter keeps the run as a breakline (`site.breaklines`): the server keeps each
// segment as an edge of the ground's triangles, and refuses in its words a segment that crosses
// another or passes over a point. Esc starts again. Each tile is filled with the parts of the
// breaklines in its cell (`breaks`), drawn dashed over its ground; a picked tile lists the
// segments its cell's record holds, each to take away (`site.breaklines.delete`).

const BREAK = { site: null, corners: [], busy: Promise.resolve(), listed: null, records: new Map() };
C.siteBreak = BREAK; // the browser test reads this
/** How far from a site's point a click picks it, in millimetres. */
const PICK_MM = 1000;

DTOOLS.architecture.push(['sitebreak', 'Breakline', 'detail', 'Click a site’s points one after another, then press Enter to keep them as a breakline the ground follows.']);
TOOLNAME.sitebreak = 'breakline';

/** The cell under `at` (millimetres) of the run's site, or of the first site with a tile there. */
function siteAt(at) {
  const cellOf = (site) => {
    const size = cellSteps(site);
    return size === undefined ? null : { site, i: Math.floor((at.x * 6400) / size), j: Math.floor((at.y * 6400) / size) };
  };
  const held = S.tool === 'sitesub' ? SUB.site : BREAK.site;
  if (held) return cellOf(held);
  for (const site of [...SITES.keys()].sort()) {
    const cell = cellOf(site);
    if (cell && C.elements.has(`${site}.t.${cell.i}_${cell.j}`)) return cell;
  }
  return null;
}

/** The points of cell `i`, `j` of `site` as stored ([x, y, z] in grid steps); none for a cell with no record. */
async function cellPoints(site, i, j) {
  if (!BREAK.listed) BREAK.listed = (await api(`${modelUrl(C.model.id)}/kind/${POINTS_KIND}`)).pieces;
  const hash = BREAK.listed[pointsIdOf(site, i, j)];
  if (!hash) return [];
  if (!BREAK.records.has(hash)) BREAK.records.set(hash, (await api(`${modelUrl(C.model.id)}/record/${hash}`)).recipe.args.points);
  return BREAK.records.get(hash);
}

/** A click with the Breakline tool, taken after the clicks before it. */
function pickCorner(at) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  BREAK.busy = BREAK.busy.then(() => nextCorner(at)).catch(() => {});
}

/** The site's point nearest `at`, within PICK_MM, is the run's next corner. */
async function nextCorner(at) {
  const found = siteAt(at);
  if (!found) {
    say('Click on one of a site’s points.');
    return;
  }
  const model = C.model?.id;
  const near = [];
  for (let di = -1; di <= 1; di += 1) {
    for (let dj = -1; dj <= 1; dj += 1) near.push(...(await cellPoints(found.site, found.i + di, found.j + dj)));
  }
  if (C.model?.id !== model || S.tool !== 'sitebreak') return;
  let best = null;
  for (const [x, y] of near) {
    const d = Math.hypot(x / 6400 - at.x, y / 6400 - at.y);
    if (d <= PICK_MM && (best === null || d < best.d)) best = { x, y, d };
  }
  if (best === null) {
    say('Click on one of the site’s points: none is within 1 m of the click.');
    return;
  }
  BREAK.site = found.site;
  BREAK.corners.push([best.x, best.y]);
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The run started again. */
function clearBreak() {
  Object.assign(BREAK, { site: null, corners: [] });
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The corners clicked are sent as one breakline of their site. */
function keepBreakline() {
  if (BREAK.corners.length < 2) {
    say('A breakline needs two points or more.');
    return;
  }
  const lines = [BREAK.corners.map(([x, y]) => ({ x: typedSteps(x), y: typedSteps(y) }))];
  manage('site.breaklines', { element: BREAK.site, lines }, 'site-break', () => clearBreak());
}

function breakHint() {
  const n = BREAK.corners.length;
  return n < 2
    ? `<b>Breakline:</b> click ${n ? 'the next point of the site' : 'a point of a site'}. Esc to stop.`
    : `<b>Breakline:</b> ${n} points. Click another, or press Enter to keep the breakline. Esc to start again.`;
}

/** The options while the Breakline tool is in hand: the run's site and how many corners it has. */
function breakToolHtml() {
  let html = typeSel('detail', 'Breakline', '<b>New breakline</b>');
  const name = BREAK.site ? (SITES.get(BREAK.site)?.record.name ?? BREAK.site) : 'The first point’s';
  html += `<table class="props" data-site-break-tool>${prow('Site', esc(name))}${prow('Points', `<span data-site-break-corners>${BREAK.corners.length || 'None yet'}</span>`)}</table>`;
  html += '<p class="pad small muted">Click each point of the site the ground should follow, a kerb or the top of a bank, in turn. Enter keeps the breakline.</p>';
  return html + problem('site-break');
}

/** The corners clicked so far, joined. */
function breakSketch(scale) {
  if (S.tool !== 'sitebreak') {
    if (BREAK.site || BREAK.corners.length) Object.assign(BREAK, { site: null, corners: [] });
    return '';
  }
  const at = BREAK.corners.map(([x, y]) => [nearestMm(x), nearestMm(y)]);
  let svg = at.length > 1 ? `<polyline class="apf site-sketch site-break-sketch" points="${at.map((p) => p.join(',')).join(' ')}"/>` : '';
  for (const [k, [x, y]] of at.entries()) svg += `<circle class="apf site-sketch" data-site-corner="${k}" cx="${x}" cy="${y}" r="${n0(60 * scale)}"/>`;
  return svg;
}

document.addEventListener('keydown', (event) => {
  if (S.tool !== 'sitebreak' || !BREAK.corners.length || event.target.closest?.('input,textarea,select,button')) return;
  if (event.key === 'Escape') clearBreak();
  else if (event.key === 'Enter') {
    event.preventDefault();
    BREAK.busy = BREAK.busy.then(() => keepBreakline());
  }
});

// --- Sub-divisions: paths, lawns and beds on a site's ground, each of its own material ---
// The Sub-division tool takes a click at each corner of an outline on a site (the site the first
// click's tile belongs to), and Enter keeps it as a sub-division of that site (`site.subdivision`)
// with the name and the material typed in its palette: the server builds the ground inside it of
// that material, and refuses in its words an outline that crosses itself or overlaps another
// sub-division of the site. Esc starts again. Each tile is filled with which of its triangles are
// a sub-division's (`regions`, each naming one of `grounds`, the sub-division's ID and material),
// drawn shaded over its ground; a picked tile lists the sub-divisions in its cell.

const SUB = { site: null, corners: [], name: 'Path', material: 'concrete-regular', elevation: '' };
C.siteSub = SUB; // the browser test reads this

DTOOLS.architecture.push(['sitesub', 'Sub-division', 'shape', 'Click the corners of a path, a lawn, a bed or a building pad on a site, then press Enter to give that ground the material typed (and a pad its elevation).']);
TOOLNAME.sitesub = 'sub-division';

/** A click with the Sub-division tool: the outline's next corner, on the first click's site. */
function placeSubCorner(at) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!SUB.site) {
    const found = siteAt(at);
    if (!found) {
      say('Click on a site’s ground.');
      return;
    }
    SUB.site = found.site;
  }
  SUB.corners.push([snap(at.x), snap(at.y)]);
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The outline started again. */
function clearSub() {
  Object.assign(SUB, { site: null, corners: [] });
  $('#hint').innerHTML = hint();
  refreshSide();
  queueDraw();
}

/** The corners clicked are sent as one sub-division of their site. */
function keepSub() {
  if (SUB.corners.length < 3) {
    say('A sub-division needs three corners or more.');
    return;
  }
  const rings = [SUB.corners.map(([x, y]) => ({ x: `${x} mm`, y: `${y} mm` }))];
  const args = { element: SUB.site, subdivision: newId('D'), name: SUB.name, material: SUB.material, rings };
  if (SUB.elevation.trim()) args.elevation = SUB.elevation;
  manage('site.subdivision', args, 'site-sub', () => clearSub());
}

function subHint() {
  const n = SUB.corners.length;
  return n < 3
    ? `<b>Sub-division:</b> click ${n ? 'the next corner' : 'the first corner, on a site'}${n ? ` (${n} clicked)` : ''}. Esc to stop.`
    : `<b>Sub-division:</b> ${n} corners. Click another, or press Enter to keep it. Esc to start again.`;
}

/** The options while the Sub-division tool is in hand: its name and material, its site and corners. */
function subToolHtml() {
  let html = typeSel('shape', 'Sub-division', '<b>New sub-division</b>');
  const site = SUB.site ? (SITES.get(SUB.site)?.record.name ?? SUB.site) : 'The first corner’s';
  html += '<table class="props" data-site-sub-tool>';
  html += field('Name', 'site-sub-name', 'stacksitesubtool', SUB.name, 'Name of the sub-division');
  html += field('Material', 'site-sub-material', 'stacksitesubtool', SUB.material, 'Material of the sub-division’s ground');
  html += field('Pad elevation', 'site-sub-elevation', 'stacksitesubtool', SUB.elevation, 'Elevation of a building pad, from the project’s zero; empty for none');
  html += prow('Site', esc(site));
  html += prow('Corners', `<span data-site-sub-corners>${SUB.corners.length || 'None yet'}</span>`);
  html += '</table>';
  html += '<p class="pad small muted">Click each corner of the path, lawn, bed or pad on the site. Enter keeps it. A pad’s ground is built flat at its elevation, cut and filled.</p>';
  return html + problem('site-sub');
}

CHG.stacksitesubtool = (input) => {
  SUB[input.dataset.key.slice('site-sub-'.length)] = input.value;
};

/** The corners clicked so far, joined and closed. */
function subSketch(scale) {
  if (S.tool !== 'sitesub') {
    if (SUB.site || SUB.corners.length) Object.assign(SUB, { site: null, corners: [] });
    return '';
  }
  const at = SUB.corners.map(([x, y]) => [n0(x), n0(y)]);
  let svg = at.length > 1 ? `<polygon class="apf site-sketch site-sub-sketch" points="${at.map((p) => p.join(',')).join(' ')}"/>` : '';
  for (const [k, [x, y]] of at.entries()) svg += `<circle class="apf site-sketch" data-site-sub-corner="${k}" cx="${x}" cy="${y}" r="${n0(60 * scale)}"/>`;
  return svg;
}

document.addEventListener('keydown', (event) => {
  if (S.tool !== 'sitesub' || !SUB.corners.length || event.target.closest?.('input,textarea,select,button')) return;
  if (event.key === 'Escape') clearSub();
  else if (event.key === 'Enter') {
    event.preventDefault();
    keepSub();
  }
});

/** The palette's site part: the tool's options, or a selected tile; '' for anything else. */
function sitePalette(piece) {
  if (S.tool === 'site' && canEdit()) return siteToolHtml();
  if (S.tool === 'sitebreak' && canEdit()) return breakToolHtml();
  if (S.tool === 'sitesub' && canEdit()) return subToolHtml();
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
  const rings = filled?.outline ? [filled.outline] : filled?.rings;
  if (rings) {
    if (filled.outline) group += `<polygon class="site-hit${sel}" points="${pointsOf(filled.outline)}"/>`;
    else if (rings.length) {
      // Pieces and holes in one shape, a hole left out by the even-odd rule.
      const d = rings.map((ring) => `M${ring.map(([x, y]) => `${nearestMm(x)} ${nearestMm(y)}`).join('L')}Z`).join('');
      group += `<path class="site-hit${sel}" fill-rule="evenodd" d="${d}"/>`;
    }
    // The cell's square in grid steps, once the site's record is in: an edge along one of its
    // sides is the tile beside it's too.
    const square = size === undefined || !at ? null : [at.i * size, at.j * size, (at.i + 1) * size, (at.j + 1) * size];
    const along = (p, q) =>
      square !== null && ((p[0] === q[0] && (p[0] === square[0] || p[0] === square[2])) || (p[1] === q[1] && (p[1] === square[1] || p[1] === square[3])));
    let edge = '';
    for (const ring of rings) {
      for (const [k, p] of ring.entries()) {
        const q = ring[(k + 1) % ring.length];
        if (!along(p, q)) edge += `M${nearestMm(p[0])} ${nearestMm(p[1])}L${nearestMm(q[0])} ${nearestMm(q[1])}`;
      }
    }
    // Each sub-division's ground in the cell, one shaded shape of its triangles.
    const grounds = filled.grounds ?? [];
    if (grounds.length) {
      const shapes = grounds.map(() => '');
      for (const [k, face] of filled.faces.entries()) {
        const r = filled.regions[k];
        if (r !== null && r !== undefined) shapes[r] += `M${face.map(([x, y]) => `${nearestMm(x)} ${nearestMm(y)}`).join('L')}Z`;
      }
      for (const [r, ground] of grounds.entries()) {
        const pad = ground.elevation === undefined ? '' : ` data-pad="${ground.elevation}"`;
        if (shapes[r]) group += `<path class="site-ground${sel}" data-ground="${esc(ground.id)}" data-material="${esc(ground.material)}"${pad} d="${shapes[r]}"/>`;
      }
    }
    if (edge) group += `<path class="site-outline${sel}" d="${edge}"/>`;
    const breaks = filled.breaks ?? [];
    if (breaks.length) {
      const d = breaks.map(([[ax, ay], [bx, by]]) => `M${nearestMm(ax)} ${nearestMm(ay)}L${nearestMm(bx)} ${nearestMm(by)}`).join('');
      group += `<path class="site-break${sel}" data-site-breaks="${breaks.length}" d="${d}"/>`;
    }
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
  if (claim && claim.person !== C.me.person.id && rings?.[0]) {
    const [x, y] = rings[0][0];
    group += TX(nearestMm(x), nearestMm(y) - 500, scale, `${claim.name} editing`, 'claimt', 260);
  }
  return `<g ${data} data-site="${esc(site)}" data-tile="${esc(e.id)}">${group}</g>`;
}

/** The ribbon: the Site tools on a Site tab of its own, after Architecture, so the Architecture
 * tab keeps its width and none of its panels folds in a narrow window. Its Model Site panel holds
 * the ground as the other program's does (construct-standard 01-the-page.md, "Model Site"): one
 * split button whose top makes ground by clicking points and whose menu offers that and making it
 * from a survey file or drawing, and the breakline tool. */
function siteRibbon(config) {
  const tabs = config.tabs || [];
  const arch = tabs.findIndex((tab) => tab.id === 'arch');
  if (arch < 0 || tabs.some((tab) => tab.id === 'topo')) return;
  tabs.splice(arch + 1, 0, {
    id: 'topo',
    label: 'Site',
    panels: [
      {
        label: 'Model Site',
        items: [
          {
            ...DT_('architecture', 'site'),
            label: 'Toposolid',
            split: true,
            menu: [
              { ...DT_('architecture', 'site'), label: 'Create from Sketch' },
              {
                label: 'Create from Import',
                act: 'stacksiteimport',
                tip: 'Make ground from a survey file (points in columns, LandXML) or a drawing (DXF, DWG).',
                disabled: !C.model || !canEdit(),
              },
            ],
          },
          DT_('architecture', 'sitebreak'),
          DT_('architecture', 'sitesub'),
        ],
      },
    ],
  });
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'site', discipline: 'architecture', order: 45, place: (at) => placePoint(at) });
register.tools({ id: 'sitebreak', discipline: 'architecture', order: 46, place: (at) => pickCorner(at) });
register.tools({ id: 'sitesub', discipline: 'architecture', order: 47, place: (at) => placeSubCorner(at) });
register.ribbons({ id: 'site', order: 12, ribbon: siteRibbon });
register.hints({
  id: 'site',
  order: 55,
  hint: () => (S.tool === 'site' ? siteHint() : S.tool === 'sitebreak' ? breakHint() : S.tool === 'sitesub' ? subHint() : undefined),
});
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
register.layers({ id: 'site-sketch', order: 52, over: (scale) => siteSketch(scale) + breakSketch(scale) + subSketch(scale) });
register.logs({ id: 'site', order: 30, entry: (entry) => siteEntry(entry) });
// The points clicked and the sites held belong to the model they were in: leaving it forgets them.
register.models({
  id: 'site-sketch',
  order: 32,
  open: () => loadSites(),
  forget: () => {
    SITE.picks = [];
    SITES.clear();
    SUBS.clear();
    Object.assign(SUB, { site: null, corners: [] });
    Object.assign(BREAK, { site: null, corners: [], busy: Promise.resolve(), listed: null, records: new Map() });
    IMPORT.asked += 1;
    Object.assign(IMPORT, { file: null, choices: {}, keep: new Set(), fresh: true, reading: null, error: null, asking: false, sending: null });
    Object.assign(PANEL, { tile: null, id: null, points: null, breaks: null });
  },
});

export { isTile };
