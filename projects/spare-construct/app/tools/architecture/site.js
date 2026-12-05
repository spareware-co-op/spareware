// Tool: sites (the Site tool, a site in every floor plan, and its properties). Job 14.16.

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { nearestMm, storedMm } from '../../core/shapes.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { paramsFor, refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw, snap } from '../../core/plan.js';
import { readOnlyTable } from './floor.js';

// --- Sites: the ground from its survey points, and its contours ---
// A site is the ground as a solid, made by the server from survey points: each an ID, a place in
// plan and an elevation from the project's zero, so a site stands on no level and every floor plan
// holds it (register.elements, `everyPlan`: the page lists sites by their kind with each level). The Site tool takes a click for each point, at the
// elevation typed in the properties palette, and Enter, or Make site, sends one `site.create` with
// the points, the thickness under the lowest point, the material and the contour rule (an interval,
// and how many contours make a major one). A selected site's palette changes its name
// (`element.set`), its thickness, material and contour rule (`site.set`), and each point (`site.point`,
// which also adds one, and `site.point.delete`); Delete removes it (`element.delete`). The page works
// out nothing: the server fills the site's recipe (`/filled/<element>`) with its outline and its
// contours, each at its elevation and marked major or not, and the plan draws those, the outline as
// the ground's edge and each major contour thicker, with its elevation. A refusal is the server's
// words, beside the tool or the field that caused it.

const isSite = (record) => record?.kind === 'site';

// The tool's options, as typed, and the points clicked so far ({ x, y } in millimetres, and the
// elevation typed when each was clicked).
const SITE = { name: 'Site', elevation: '0', thickness: '1 m', material: 'earth-average', interval: '1 m', major: '5', picks: [] };
C.siteTool = SITE; // the browser test reads this

DTOOLS.architecture.push(['site', 'Site', 'pin', 'Click each survey point at the elevation typed in the properties palette, then press Enter to make the ground.']);
TOOLNAME.site = 'site';
Object.assign(WORDS, {
  'site.create': 'made a site',
  'site.point': 'changed a point of a site',
  'site.point.delete': 'took a point off a site',
  'site.set': 'changed a site',
});
Object.assign(STEP_WORDS, {
  'site.create': 'making a site',
  'site.point': 'a point of a site',
  'site.point.delete': 'taking a point off a site',
  'site.set': 'changing a site',
});

const sketching = () => S.tool === 'site' && SITE.picks.length > 0;
/** A length in grid steps as typed millimetres, exactly (a step is 1/6400 mm, so the decimal ends). */
const typedSteps = (steps) => `${steps / 6400} mm`;
/** A major count as sent: a whole number as a number, anything else as typed, for the server to refuse. */
const count = (text) => (/^\d+$/.test(text.trim()) ? Number(text.trim()) : text);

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
    points: SITE.picks.map((p, i) => ({ id: `p${i + 1}`, x: `${p.x} mm`, y: `${p.y} mm`, elevation: p.elevation })),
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

/** The points clicked so far, each with its elevation. */
function siteSketch(scale) {
  if (S.tool !== 'site') {
    SITE.picks = [];
    return '';
  }
  let svg = '';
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
  'site-tool-thickness': 'thickness',
  'site-tool-material': 'material',
  'site-tool-interval': 'interval',
  'site-tool-major': 'major',
};
CHG.stacksitetool = (input) => {
  SITE[TOOL_KEYS[input.dataset.key]] = input.value;
};
ACT.stacksitemake = () => makeSite();

/** A point's ID not yet on the site: p and the next number. */
function nextPointId(points) {
  const taken = new Set(points.map((p) => p.id));
  let n = points.length + 1;
  while (taken.has(`p${n}`)) n += 1;
  return `p${n}`;
}

/**
 * What the properties palette shows of a selected site: its name, thickness, material and contour
 * rule to change, each point to move, change or take off, a row to add one, what the server makes
 * of it read-only, and Delete.
 */
function siteProperties(piece) {
  const { el: e } = piece;
  const args = e.recipe.args;
  const claim = heldClaim(e.id);
  const off = canEdit() ? '' : ' disabled';
  const filled = piece.fill?.recipe?.args;
  let html = typeSel('pin', 'Site', `<b>${esc(e.name)}</b>`);
  html += `<table class="props" data-site-element="${esc(e.id)}">`;
  html += field('Name', 'site-name', 'stacksitename', e.name, 'Name of the site', off);
  html += field('Thickness', 'site-thickness', 'stacksiteset', `${storedMm(args.thickness)} mm`, 'Thickness under the lowest point', off);
  html += field('Material', 'site-material', 'stacksiteset', args.material, 'Material of the site', off);
  html += field('Contour interval', 'site-interval', 'stacksiteset', `${storedMm(args.contours.interval)} mm`, 'Contour interval', off);
  html += field('Major every', 'site-major', 'stacksiteset', String(args.contours.major), 'How many contours make a major contour', off);
  html += prow('Claimed by', claim ? esc(claim.name) : 'Nobody');
  html += '</table>';
  if (filled) {
    html += '<table class="props" data-site-made>';
    html += prow('Triangles', `<span data-site-triangles>${filled.faces.length}</span>`);
    html += prow('Contours', `<span data-site-contours>${filled.contours.length}</span>`);
    html += '</table>';
  } else if (piece.fill?.failed) {
    html += `<div class="note small" data-site-words>${esc(piece.fill.failed.message)}</div>`;
  }
  const view = paramsFor(piece);
  if (view) html += readOnlyTable(view);
  html += '<div class="sec"><span class="lbl">Points</span></div><table class="props" data-site-points>';
  const input = (id, axis, value, words) =>
    `<input class="inp" size="8" data-chg="stacksitepoint" data-key="site-point:${esc(id)}:${axis}" value="${esc(value)}" aria-label="${words}"${off}>`;
  for (const p of args.points) {
    const cells = `x ${input(p.id, 'x', typedSteps(p.at[0]), `Point ${p.id} x`)} y ${input(p.id, 'y', typedSteps(p.at[1]), `Point ${p.id} y`)} z ${input(p.id, 'elevation', `${storedMm(p.elevation)} mm`, `Point ${p.id} elevation`)}`;
    const remove = canEdit() ? ` <button class="btn sm" data-act="stacksitepointdelete" data-a="${esc(p.id)}" data-key="site-point-delete:${esc(p.id)}">Delete</button>` : '';
    html += prow(esc(p.id), cells + remove);
  }
  html += '</table>';
  if (canEdit()) {
    const fresh = (axis, value, words) => `<input class="inp" size="8" data-key="site-new:${axis}" value="${esc(value)}" aria-label="${words}">`;
    html += '<table class="props" data-site-add>';
    html += prow('New point', `${fresh('id', nextPointId(args.points), 'ID of the new point')} x ${fresh('x', '', 'New point x')} y ${fresh('y', '', 'New point y')} z ${fresh('elevation', '', 'New point elevation')}`);
    html += '</table><div class="pad"><button class="btn sm" data-act="stacksitepointadd" data-key="site-point-add">Add point</button> ';
    html += '<button class="btn sm" data-act="stackdelete" data-key="site-delete">Delete</button></div>';
  }
  return html + problem(`site:${e.id}`);
}

const sendSite = (cmd, args) => {
  if (S.sel && canEdit()) manage(cmd, { element: S.sel, ...args }, `site:${S.sel}`);
};
const SET_KEYS = { 'site-thickness': 'thickness', 'site-material': 'material', 'site-interval': 'interval', 'site-major': 'major' };
CHG.stacksitename = (input) => sendSite('element.set', { name: input.value });
CHG.stacksiteset = (input) => {
  const key = SET_KEYS[input.dataset.key];
  sendSite('site.set', { [key]: key === 'major' ? count(input.value) : input.value });
};
/** A point's row changed: the point is sent with all three of its values as the row shows them. */
CHG.stacksitepoint = (input) => {
  const [, id] = input.dataset.key.split(':');
  const typed = (axis) => $(`#pv-side input[data-key="site-point:${CSS.escape(id)}:${axis}"]`).value;
  sendSite('site.point', { point: id, x: typed('x'), y: typed('y'), elevation: typed('elevation') });
};
ACT.stacksitepointdelete = (button) => sendSite('site.point.delete', { point: button.dataset.a });
ACT.stacksitepointadd = () => {
  const typed = (axis) => $(`#pv-side input[data-key="site-new:${axis}"]`).value;
  sendSite('site.point', { point: typed('id'), x: typed('x'), y: typed('y'), elevation: typed('elevation') });
};

/** The palette's site part: the tool's options, or a selected site; '' for anything else. */
function sitePalette(piece) {
  if (S.tool === 'site' && canEdit()) return siteToolHtml();
  if (piece && isSite(piece.el) && S.tool === 'select') return siteProperties(piece);
  return '';
}

const ringOf = (corners) => corners.map(([x, y]) => [nearestMm(x), nearestMm(y)]);

/**
 * A site in the plan, from its recipe as the server filled it: the outline as the ground's edge
 * (picked along it), each contour at its elevation, a major one thicker and labelled. Selected, its
 * points with their elevations too. Not filled (refused, or still on its way): its points, and the
 * server's words.
 */
function siteInPlan(piece, data, scale) {
  const { el: e } = piece;
  const chosen = S.sel === e.id;
  const sel = chosen ? ' sel' : '';
  const filled = piece.fill?.recipe?.args;
  let group = '';
  if (filled?.outline) {
    const outline = ringOf(filled.outline);
    group += PL(outline, `site-hit${sel}`, true);
    group += PL(outline, `site-outline${sel}`, true);
    for (const contour of filled.contours) {
      const line = ringOf(contour.points);
      const tag = contour.closed ? 'polygon' : 'polyline';
      const points = line.map(([x, y]) => `${x},${y}`).join(' ');
      group += `<${tag} class="site-contour${contour.major ? ' major' : ''}" data-elevation="${contour.elevation}" points="${points}"/>`;
      if (contour.major) {
        const [x, y] = line[0];
        group += TX(x, y - 120, scale, esc(String(nearestMm(contour.elevation))), 'site-contour-label', 200);
      }
    }
  }
  if (chosen || !filled) {
    for (const p of e.recipe.args.points) {
      const [x, y] = [nearestMm(p.at[0]), nearestMm(p.at[1])];
      group += `<circle class="site-point${sel}" data-site-point="${esc(p.id)}" cx="${x}" cy="${y}" r="${n0(60 * scale)}"/>`;
      group += TX(x, y - 160, scale, esc(String(storedMm(p.elevation))), 'site-point-elevation', 180);
    }
  }
  if (!filled && piece.fill?.failed) {
    const [x, y] = [nearestMm(e.recipe.args.points[0].at[0]), nearestMm(e.recipe.args.points[0].at[1])];
    group += TX(x, y + 400, scale, esc(piece.fill.failed.message), 'site-words', 220);
  }
  const claim = heldClaim(e.id);
  if (claim && claim.person !== C.me.person.id && filled?.outline) {
    const [x, y] = ringOf(filled.outline)[0];
    group += TX(x, y - 500, scale, `${claim.name} editing`, 'claimt', 260);
  }
  return `<g ${data} data-site="${esc(e.id)}">${group}</g>`;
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
register.elements({ id: 'site', order: 12, owns: isSite, inPlan: (piece, data, scale) => siteInPlan(piece, data, scale), unbuilt: true, pickOnly: true, everyPlan: 'site' });
register.drawOrders({ id: 'site', order: 15, drawOrder: (el) => (isSite(el) ? -2 : undefined) });
register.layers({ id: 'site-sketch', order: 52, over: (scale) => siteSketch(scale) });
// The points clicked belong to the model they were clicked in: leaving it forgets them.
register.models({
  id: 'site-sketch',
  order: 32,
  forget: () => {
    SITE.picks = [];
  },
});

export { isSite };
