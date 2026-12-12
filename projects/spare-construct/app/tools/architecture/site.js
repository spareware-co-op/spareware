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
// make a major one). A selected tile's palette changes its site's name and settings (`site.set`),
// and each point of the tile's cell by its place (`site.point`, which also adds one, and
// `site.point.delete`); Simplify surface thins its points to an accuracy (`site.simplify`); Delete
// site removes every record of it (`site.delete`). The page works out
// nothing: the server fills each tile (`/filled/<tile>`) with its ground's outline in the cell and
// the site's contours there, each at its elevation and marked major or not, and the plan draws
// those, the site's own edge (not the cell's sides) as the ground's edge and each major contour
// thicker, with its elevation. A refusal is the server's words, beside the tool or the field that
// caused it.

const SITE_KIND = 'site';
const TILE_KIND = 'site.tile';
const POINTS_KIND = 'site.points';
const isTile = (record) => record?.kind === TILE_KIND;

// The tool's options, as typed, and the points clicked so far ({ x, y } in millimetres, and the
// elevation typed when each was clicked).
const SITE = { accuracy: '50 mm', name: 'Site', elevation: '0', cell: '50 m', thickness: '1 m', material: 'earth-average', interval: '1 m', major: '5', picks: [] };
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
  'site.point.delete': 'took a point off a site',
  'site.set': 'changed a site',
  'site.delete': 'deleted a site',
  'site.simplify': 'simplified a site',
});
Object.assign(STEP_WORDS, {
  'site.create': 'making a site',
  'site.point': 'a point of a site',
  'site.point.delete': 'taking a point off a site',
  'site.set': 'changing a site',
  'site.delete': 'deleting a site',
  'site.simplify': 'simplifying a site',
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
  // The listing is the regenerator's, which may not have reached the newest entries yet: the log
  // after the point it reached comes again, and the sites are read again then, as the grids are.
  if (listed.through < C.head && C.model?.id === model) watchSince(model, listed.through);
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
  return html + problem('site-create');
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
    // Simplify surface: the site's points thinned so the ground stays within the accuracy of every
    // point surveyed, the outline kept (the server's site.simplify).
    html += '<div class="sec"><span class="lbl">Simplify surface</span></div><table class="props" data-site-simplify>';
    html += prow('Accuracy', `<input class="inp" size="8" data-key="site-accuracy" value="${esc(SITE.accuracy)}" aria-label="Simplify surface accuracy" title="The most the ground may stray from a point taken away, up or down">`);
    html += '</table><div class="pad"><button class="btn sm" data-act="stacksitesimplify" data-key="site-simplify">Simplify surface</button></div>';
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
ACT.stacksitesimplify = () => {
  SITE.accuracy = $('#pv-side input[data-key="site-accuracy"]').value;
  sendSite('site.simplify', { accuracy: SITE.accuracy });
};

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

/** The ribbon: the Site tool on a Site tab of its own, after Architecture, so the Architecture
 * tab keeps its width and none of its panels folds in a narrow window. */
function siteRibbon(config) {
  const tabs = config.tabs || [];
  const arch = tabs.findIndex((tab) => tab.id === 'arch');
  if (arch < 0 || tabs.some((tab) => tab.id === 'topo')) return;
  tabs.splice(arch + 1, 0, { id: 'topo', label: 'Site', panels: [{ label: 'Site', items: [DT_('architecture', 'site')] }] });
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
    Object.assign(PANEL, { tile: null, id: null, points: null });
  },
});

export { isTile };
